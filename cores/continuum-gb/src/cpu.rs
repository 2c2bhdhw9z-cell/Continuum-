//! The SM83 CPU: every opcode and every CB opcode, with each memory access and internal delay
//! costing one M-cycle on the bus, interrupts (five M-cycles to dispatch), EI's one-instruction
//! delay, HALT and the HALT bug.

use serde::{Deserialize, Serialize};

use crate::bus::{Bus, INT_JOYPAD};

const Z: u8 = 0x80;
const N: u8 = 0x40;
const H: u8 = 0x20;
const C: u8 = 0x10;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Cpu {
    pub a: u8,
    pub f: u8,
    pub b: u8,
    pub c: u8,
    pub d: u8,
    pub e: u8,
    pub h: u8,
    pub l: u8,
    pub sp: u16,
    pub pc: u16,
    pub ime: bool,
    /// EI takes effect after the instruction that follows it.
    ei_pending: bool,
    pub halted: bool,
    halt_bug: bool,
    #[serde(default)]
    ei_now: bool,
    /// An illegal opcode locks the CPU, as on hardware.
    pub locked: bool,
    /// Low-power STOP: the CPU waits for a button press (a joypad interrupt
    /// request). Not saved: a loaded state resumes the CPU.
    #[serde(skip)]
    pub stopped: bool,
    /// M-cycles left in a CGB speed-switch halt (0 when not switching). Not saved:
    /// a loaded state resumes the CPU at its saved speed.
    #[serde(skip)]
    pub speed_halt: u16,
    /// What the CPU is part-way through that a save state's own layout has no room for (it is
    /// carried after it; gb.rs).
    #[serde(skip)]
    pub(crate) pause: Pause,
    /// The opcode read before the CPU went to sleep, because an HBlank copy was already due. Not
    /// saved: a loaded state reads it again.
    #[serde(skip)]
    held_op: Option<u8>,
    /// Set when `LD B,B` runs (Mooneye's "test finished" breakpoint).
    #[serde(skip)]
    pub ld_b_b: bool,
}

/// Between two instructions. The M-cycle an opcode is read at the end of has normally still to
/// run; after HALT and a few others it already has.
#[derive(Clone, Copy, Default, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Pause {
    /// The next opcode's M-cycle has already run.
    pub ran: bool,
    /// HALT has only just begun.
    fresh: bool,
    /// The CPU went to sleep outside HBlank, so an HBlank copy may start as it wakes.
    outside_hblank: bool,
}

impl Cpu {
    /// Everything that decides what the CPU does next (for spotting a loop that repeats itself
    /// exactly, gb::WaitLoop).
    pub fn same_state(&self, o: &Cpu) -> bool {
        (self.a, self.f, self.b, self.c, self.d, self.e, self.h, self.l, self.sp, self.pc)
            == (o.a, o.f, o.b, o.c, o.d, o.e, o.h, o.l, o.sp, o.pc)
            && (self.ime, self.ei_pending, self.halted, self.halt_bug, self.ei_now, self.locked)
                == (o.ime, o.ei_pending, o.halted, o.halt_bug, o.ei_now, o.locked)
            && self.pause == o.pause
    }

    /// Not waiting on anything: running instructions one after another.
    pub fn plain(&self) -> bool {
        !self.pause.ran && !self.halted && !self.locked && !self.ei_pending && !self.halt_bug && !self.ld_b_b
    }
}

/// M-cycles a speed switch lasts.
pub const SPEED_SWITCH: u16 = 0x8002;

impl Default for Cpu {
    /// The DMG's registers as its boot ROM leaves them.
    fn default() -> Self {
        Cpu {
            a: 0x01,
            f: 0xB0,
            b: 0x00,
            c: 0x13,
            d: 0x00,
            e: 0xD8,
            h: 0x01,
            l: 0x4D,
            sp: 0xFFFE,
            pc: 0x0100,
            ime: false,
            ei_pending: false,
            halted: false,
            halt_bug: false,
            ei_now: false,
            locked: false,
            stopped: false,
            speed_halt: 0,
            pause: Pause::default(),
            held_op: None,
            ld_b_b: false,
        }
    }
}

impl Cpu {
    /// The CGB's registers as its boot ROM leaves them for a colour cartridge.
    pub fn cgb() -> Cpu {
        Cpu { a: 0x11, f: 0x80, b: 0, c: 0, d: 0xFF, e: 0x56, h: 0, l: 0x0D, ..Cpu::default() }
    }

    pub fn bc(&self) -> u16 { u16::from(self.b) << 8 | u16::from(self.c) }
    pub fn de(&self) -> u16 { u16::from(self.d) << 8 | u16::from(self.e) }
    pub fn hl(&self) -> u16 { u16::from(self.h) << 8 | u16::from(self.l) }
    fn set_bc(&mut self, v: u16) { self.b = (v >> 8) as u8; self.c = v as u8; }
    fn set_de(&mut self, v: u16) { self.d = (v >> 8) as u8; self.e = v as u8; }
    fn set_hl(&mut self, v: u16) { self.h = (v >> 8) as u8; self.l = v as u8; }
    fn flag(&self, f: u8) -> bool { self.f & f != 0 }
    fn set_flags(&mut self, z: bool, n: bool, h: bool, c: bool) {
        self.f = (if z { Z } else { 0 }) | (if n { N } else { 0 }) | (if h { H } else { 0 })
            | (if c { C } else { 0 });
    }

    fn fetch(&mut self, bus: &mut Bus) -> u8 {
        // Executing code from OAM corrupts it twice on a DMG: once for the read, once for PC
        // increasing inside OAM (Pan Docs, "OAM Corruption Bug"). The read is noted by
        // `Bus::read`; the PC increase is noted here, before the fetch's tick.
        bus.note_oam(self.pc, true);
        let v = bus.read(self.pc);
        if self.halt_bug {
            self.halt_bug = false;
        } else {
            self.pc = self.pc.wrapping_add(1);
        }
        v
    }

    fn fetch16(&mut self, bus: &mut Bus) -> u16 {
        let lo = self.fetch(bus);
        let hi = self.fetch(bus);
        u16::from(hi) << 8 | u16::from(lo)
    }

    fn push(&mut self, bus: &mut Bus, v: u16) {
        self.sp = self.sp.wrapping_sub(1);
        bus.write(self.sp, (v >> 8) as u8);
        self.sp = self.sp.wrapping_sub(1);
        bus.write(self.sp, v as u8);
    }

    fn pop(&mut self, bus: &mut Bus) -> u16 {
        // The first SP increase glitches a write if SP was in OAM range; the second does not
        // (Pan Docs: pop corrupts 3 times — one read, one glitched write, another read).
        // The glitch belongs to the same M-cycle as the low-byte read, so it is noted
        // BEFORE that read ticks.
        bus.note_oam(self.sp, true);
        let lo = bus.read(self.sp);
        self.sp = self.sp.wrapping_add(1);
        let hi = bus.read(self.sp);
        self.sp = self.sp.wrapping_add(1);
        u16::from(hi) << 8 | u16::from(lo)
    }

    fn reg(&mut self, bus: &mut Bus, i: u8) -> u8 {
        match i {
            0 => self.b,
            1 => self.c,
            2 => self.d,
            3 => self.e,
            4 => self.h,
            5 => self.l,
            6 => bus.read(self.hl()),
            _ => self.a,
        }
    }

    fn set_reg(&mut self, bus: &mut Bus, i: u8, v: u8) {
        match i {
            0 => self.b = v,
            1 => self.c = v,
            2 => self.d = v,
            3 => self.e = v,
            4 => self.h = v,
            5 => self.l = v,
            6 => bus.write(self.hl(), v),
            _ => self.a = v,
        }
    }

    fn rp(&self, i: u8) -> u16 {
        match i {
            0 => self.bc(),
            1 => self.de(),
            2 => self.hl(),
            _ => self.sp,
        }
    }

    fn set_rp(&mut self, i: u8, v: u16) {
        match i {
            0 => self.set_bc(v),
            1 => self.set_de(v),
            2 => self.set_hl(v),
            _ => self.sp = v,
        }
    }

    fn cond(&self, i: u8) -> bool {
        match i {
            0 => !self.flag(Z),
            1 => self.flag(Z),
            2 => !self.flag(C),
            _ => self.flag(C),
        }
    }

    fn alu(&mut self, op: u8, v: u8) {
        let a = self.a;
        let carry = u8::from(self.flag(C));
        match op {
            0 | 1 => {
                let c = if op == 1 { carry } else { 0 };
                let r = u16::from(a) + u16::from(v) + u16::from(c);
                self.a = r as u8;
                self.set_flags(self.a == 0, false, (a & 0xF) + (v & 0xF) + c > 0xF, r > 0xFF);
            }
            2 | 3 | 7 => {
                let c = if op == 3 { carry } else { 0 };
                let r = i16::from(a) - i16::from(v) - i16::from(c);
                let res = r as u8;
                self.set_flags(res == 0, true, (a & 0xF) < (v & 0xF) + c, r < 0);
                if op != 7 {
                    self.a = res;
                }
            }
            4 => {
                self.a &= v;
                self.set_flags(self.a == 0, false, true, false);
            }
            5 => {
                self.a ^= v;
                self.set_flags(self.a == 0, false, false, false);
            }
            _ => {
                self.a |= v;
                self.set_flags(self.a == 0, false, false, false);
            }
        }
    }

    fn add_sp_e(&mut self, e: u8) -> u16 {
        let sp = self.sp;
        let ev = i16::from(e as i8) as u16;
        let low = (sp & 0xFF) + u16::from(e);
        self.set_flags(false, false, (sp & 0xF) + u16::from(e & 0xF) > 0xF, low > 0xFF);
        sp.wrapping_add(ev)
    }

    /// Goes to the interrupt that is waiting: five M-cycles, the last of which runs before the
    /// handler's first opcode is read, like any other instruction's.
    fn interrupt(&mut self, bus: &mut Bus) {
        self.ime = false;
        // PC goes up and back down again, and the push's SP decrease comes a cycle early (Pan
        // Docs, "OAM Corruption Bug").
        bus.note_oam(self.pc, true);
        bus.note_oam(self.sp, true);
        bus.tick();
        bus.tick();
        let pc = self.pc;
        self.sp = self.sp.wrapping_sub(1);
        bus.write(self.sp, (pc >> 8) as u8);
        // IE is read after the high byte is pushed: a push that overwrote IE can cancel it. IF
        // is read as the low byte goes, before that byte could change it.
        let enabled = bus.ie;
        self.sp = self.sp.wrapping_sub(1);
        bus.write(self.sp, pc as u8);
        let pending = enabled & bus.iflag & 0x1F;
        if pending == 0 {
            self.pc = 0;
        } else {
            let bit = pending.trailing_zeros() as u8;
            bus.acknowledge(bit);
            self.pc = 0x40 + u16::from(bit) * 8;
        }
    }

    /// The registers of another emulator's save state: PC, AF, BC, DE, HL and SP, the interrupt
    /// switch, and whether it runs (0), is halted (1) or stopped (2).
    pub(crate) fn import(&mut self, regs: [u16; 6], ime: bool, state: u8) {
        *self = Cpu { pc: regs[0], a: (regs[1] >> 8) as u8, f: regs[1] as u8 & 0xF0, sp: regs[5], ime, ..Cpu::default() };
        self.set_bc(regs[2]);
        self.set_de(regs[3]);
        self.set_hl(regs[4]);
        self.halted = state == 1;
        self.stopped = state == 2;
        self.pause.outside_hblank = true;
    }

    /// The CPU stops running instructions until an interrupt is asked for.
    fn sleep(&mut self, bus: &mut Bus) {
        self.halted = true;
        self.pause.outside_hblank = !bus.ppu.copy_time(true);
        self.held_op = bus.copy_due().then(|| bus.read_now(self.pc));
        bus.set_idle(true);
    }

    fn wake(&mut self, bus: &mut Bus, switched: bool) {
        self.halted = false;
        self.speed_halt = 0;
        bus.wake(self.pause.outside_hblank, !switched);
        if !self.ime && self.held_op.is_some() {
            bus.run_hdma(true);
        }
        if self.ime {
            self.held_op = None;
        }
    }

    /// An HBlank copy that is due goes before the interrupt, once the opcode the interrupt
    /// throws away has been read.
    fn copy_before_interrupt(&mut self, bus: &mut Bus) {
        if bus.copy_due() {
            bus.read_now(self.pc);
            bus.run_hdma(false);
        }
    }

    /// One instruction (or one M-cycle of HALT, or an interrupt dispatch).
    ///
    /// An instruction runs from its opcode's read to the M-cycle before the next one's: that
    /// M-cycle, at whose end the CPU looks for interrupts and then reads the opcode, runs at the
    /// start of the next step.
    pub fn step(&mut self, bus: &mut Bus) {
        if self.locked {
            bus.tick();
            return;
        }
        // Low-power STOP: the CPU does nothing, the bus keeps ticking, until a
        // button press (a joypad interrupt request) wakes it.
        if self.stopped {
            if bus.iflag & INT_JOYPAD == 0 {
                bus.tick();
                return;
            }
            self.stopped = false;
        }
        let waiting;
        if self.halted {
            // A Game Boy looks for the interrupt half-way through each M-cycle of HALT, but for
            // the first; a Color as each one starts.
            let early = bus.cgb_hardware || self.pause.fresh;
            if !early {
                bus.half();
            }
            waiting = bus.waiting();
            bus.half();
            if early {
                bus.half();
            }
            self.pause.ran = true;
        } else {
            if !self.pause.ran {
                // Running code from OAM corrupts it twice on a DMG: once for the read, once for
                // PC increasing inside it (Pan Docs, "OAM Corruption Bug").
                bus.note_oam(self.pc, false);
                bus.note_oam(self.pc, true);
                bus.tick();
            }
            self.pause.ran = false;
            waiting = bus.waiting();
        }
        self.pause.fresh = false;
        // EI's effect lands after the instruction that follows it (that instruction cannot be
        // interrupted); a DI in that slot cancels it.
        let ime = self.ime;
        self.ei_now = std::mem::take(&mut self.ei_pending);
        self.ime |= self.ei_now;
        if waiting != 0 {
            if self.halted {
                self.wake(bus, false);
                if !ime {
                    return;
                }
            }
            if ime {
                self.pause.ran = false;
                self.copy_before_interrupt(bus);
                self.interrupt(bus);
                return;
            }
        }
        if self.halted {
            if self.speed_halt > 0 {
                self.speed_halt -= 1;
                if self.speed_halt == 0 {
                    self.wake(bus, true);
                }
            }
            return;
        }
        bus.trace_pc = self.pc;
        bus.trace_bank = bus.cart.rom_bank;
        let op = self.read_opcode(bus);
        bus.run_hdma(false);
        self.execute(bus, op);
        self.ei_now = false;
    }

    /// The opcode at PC, whose M-cycle has already run.
    fn read_opcode(&mut self, bus: &mut Bus) -> u8 {
        if let Some(op) = self.held_op.take() {
            // PC has not moved past it, so it runs again.
            return op;
        }
        let op = bus.read_now(self.pc);
        if self.halt_bug {
            self.halt_bug = false;
        } else {
            self.pc = self.pc.wrapping_add(1);
        }
        op
    }

    /// HALT. It reads the byte after it before anything else, so what is waiting by the end of
    /// that M-cycle decides what it does.
    fn halt(&mut self, bus: &mut Bus) {
        bus.tick();
        self.pause.ran = true;
        self.pause.fresh = true;
        if bus.waiting() == 0 {
            self.sleep(bus);
        } else if self.ime {
            // The interrupt is taken, and returns to the HALT, which then halts (SameSuite
            // ei_delay_halt).
            self.pc = self.pc.wrapping_sub(1);
        } else {
            self.halt_bug = true;
        }
    }

    /// STOP. A CGB speed switch when KEY1 is armed: the CPU sleeps through the switch unless an
    /// interrupt is waiting. Otherwise low-power standby until a button press — unless
    /// an interrupt is already pending, in which case STOP is skipped (IME set: the
    /// interrupt is taken on the next step) or becomes HALT (IME clear), the
    /// hardware's glitch (Pan Docs, "Reducing Power Consumption"). The DIV reset
    /// happens for every STOP, speed switch or standby alike.
    fn stop(&mut self, bus: &mut Bus) {
        bus.tick();
        let waiting = bus.waiting() != 0;
        let copy_due = bus.copy_due();
        // DIV stands still while the CPU is stopped, and an M-cycle more with interrupts off.
        let second = bus.cgb && bus.speed_prepare && !waiting;
        bus.stop(u8::from(second) + u8::from(!self.ime));
        self.pause.ran = true;
        if bus.cgb && bus.speed_prepare {
            // The second byte is only read when nothing is waiting; otherwise it runs.
            if !waiting {
                self.pc = self.pc.wrapping_add(1);
                bus.tick();
            }
            let to_double = !bus.double_speed;
            bus.switch_speed(waiting);
            if !waiting {
                self.pause.fresh = true;
                self.speed_halt = SPEED_SWITCH;
                self.sleep(bus);
                if !copy_due {
                    self.held_op = None;
                    bus.forget_copy();
                } else {
                    // What runs after the switch is STOP's own second byte.
                    self.held_op = Some(bus.read_now(self.pc.wrapping_sub(1)));
                    if to_double {
                        self.speed_halt -= bus.copy_while_stopped();
                    }
                }
            }
            return;
        }
        self.pc = self.pc.wrapping_add(1);
        if waiting {
            if !self.ime {
                // No interrupt is taken, but the CPU halts until one is requested.
                self.sleep(bus);
            }
            return;
        }
        self.stopped = true;
        if bus.ppu.on() {
            bus.ppu.write_lcdc(bus.ppu.lcdc & 0x7F);
        }
    }

    fn execute(&mut self, bus: &mut Bus, op: u8) {
        let x = op >> 6;
        let y = (op >> 3) & 7;
        let z = op & 7;
        match op {
            0x00 => {}
            0x08 => {
                let a = self.fetch16(bus);
                bus.write(a, self.sp as u8);
                bus.write(a.wrapping_add(1), (self.sp >> 8) as u8);
            }
            0x10 => {
                self.stop(bus);
            }
            0x18 => {
                let e = self.fetch(bus) as i8;
                bus.tick();
                self.pc = self.pc.wrapping_add(e as u16);
            }
            0x20 | 0x28 | 0x30 | 0x38 => {
                let e = self.fetch(bus) as i8;
                if self.cond(y - 4) {
                    bus.tick();
                    self.pc = self.pc.wrapping_add(e as u16);
                }
            }
            _ if x == 0 && z == 1 => {
                let p = y >> 1;
                if y & 1 == 0 {
                    let v = self.fetch16(bus);
                    self.set_rp(p, v);
                } else {
                    let hl = self.hl();
                    let v = self.rp(p);
                    let r = u32::from(hl) + u32::from(v);
                    let z = self.flag(Z);
                    self.set_flags(z, false, (hl & 0xFFF) + (v & 0xFFF) > 0xFFF, r > 0xFFFF);
                    self.set_hl(r as u16);
                    bus.tick();
                }
            }
            _ if x == 0 && z == 2 => {
                let addr = match y >> 1 {
                    0 => self.bc(),
                    1 => self.de(),
                    _ => self.hl(),
                };
                if matches!(y >> 1, 2 | 3) {
                    // The HL increase/decrease after the access corrupts OAM too, in the same
                    // M-cycle as the access (Pan Docs: these corrupt twice).
                    bus.note_oam(addr, true);
                }
                if y & 1 == 0 {
                    bus.write(addr, self.a);
                } else {
                    self.a = bus.read(addr);
                }
                match y >> 1 {
                    2 => self.set_hl(addr.wrapping_add(1)),
                    3 => self.set_hl(addr.wrapping_sub(1)),
                    _ => {}
                }
            }
            _ if x == 0 && z == 3 => {
                let p = y >> 1;
                let v = self.rp(p);
                // Increasing or decreasing a 16-bit register in OAM range triggers a write
                // corruption on a DMG (Pan Docs, "OAM Corruption Bug").
                bus.note_oam(v, true);
                self.set_rp(p, if y & 1 == 0 { v.wrapping_add(1) } else { v.wrapping_sub(1) });
                bus.tick();
            }
            _ if x == 0 && (z == 4 || z == 5) => {
                let v = self.reg(bus, y);
                let c = self.flag(C);
                let r = if z == 4 {
                    let r = v.wrapping_add(1);
                    self.set_flags(r == 0, false, v & 0xF == 0xF, c);
                    r
                } else {
                    let r = v.wrapping_sub(1);
                    self.set_flags(r == 0, true, v & 0xF == 0, c);
                    r
                };
                self.set_reg(bus, y, r);
            }
            _ if x == 0 && z == 6 => {
                let v = self.fetch(bus);
                self.set_reg(bus, y, v);
            }
            0x07 => {
                let c = self.a >> 7;
                self.a = self.a << 1 | c;
                self.set_flags(false, false, false, c != 0);
            }
            0x0F => {
                let c = self.a & 1;
                self.a = self.a >> 1 | c << 7;
                self.set_flags(false, false, false, c != 0);
            }
            0x17 => {
                let c = self.a >> 7;
                self.a = self.a << 1 | u8::from(self.flag(C));
                self.set_flags(false, false, false, c != 0);
            }
            0x1F => {
                let c = self.a & 1;
                self.a = self.a >> 1 | u8::from(self.flag(C)) << 7;
                self.set_flags(false, false, false, c != 0);
            }
            0x27 => {
                let mut a = self.a;
                let mut carry = self.flag(C);
                if !self.flag(N) {
                    if carry || a > 0x99 {
                        a = a.wrapping_add(0x60);
                        carry = true;
                    }
                    if self.flag(H) || a & 0x0F > 0x09 {
                        a = a.wrapping_add(0x06);
                    }
                } else {
                    if carry {
                        a = a.wrapping_sub(0x60);
                    }
                    if self.flag(H) {
                        a = a.wrapping_sub(0x06);
                    }
                }
                self.a = a;
                let n = self.flag(N);
                self.set_flags(a == 0, n, false, carry);
            }
            0x2F => {
                self.a = !self.a;
                self.f |= N | H;
            }
            0x37 => self.f = (self.f & Z) | C,
            0x3F => self.f = (self.f & Z) | if self.flag(C) { 0 } else { C },
            0x76 => self.halt(bus),
            _ if x == 1 => {
                if op == 0x40 {
                    self.ld_b_b = true;
                }
                let v = self.reg(bus, z);
                self.set_reg(bus, y, v);
            }
            _ if x == 2 => {
                let v = self.reg(bus, z);
                self.alu(y, v);
            }
            0xC0 | 0xC8 | 0xD0 | 0xD8 => {
                bus.tick();
                if self.cond(y) {
                    self.pc = self.pop(bus);
                    bus.tick();
                }
            }
            0xC9 | 0xD9 => {
                self.pc = self.pop(bus);
                bus.tick();
                if op == 0xD9 {
                    self.ime = true;
                }
            }
            0xC1 | 0xD1 | 0xE1 | 0xF1 => {
                let v = self.pop(bus);
                match y >> 1 {
                    0 => self.set_bc(v),
                    1 => self.set_de(v),
                    2 => self.set_hl(v),
                    _ => {
                        self.a = (v >> 8) as u8;
                        self.f = v as u8 & 0xF0;
                    }
                }
            }
            0xC5 | 0xD5 | 0xE5 | 0xF5 => {
                let v = match y >> 1 {
                    0 => self.bc(),
                    1 => self.de(),
                    2 => self.hl(),
                    _ => u16::from(self.a) << 8 | u16::from(self.f),
                };
                // The implied SP decrease glitches a write if SP was in OAM range.
                bus.note_oam(self.sp, true);
                bus.tick();
                self.push(bus, v);
            }
            0xC2 | 0xCA | 0xD2 | 0xDA => {
                let a = self.fetch16(bus);
                if self.cond(y) {
                    bus.tick();
                    self.pc = a;
                }
            }
            0xC3 => {
                let a = self.fetch16(bus);
                bus.tick();
                self.pc = a;
            }
            0xE9 => self.pc = self.hl(),
            0xC4 | 0xCC | 0xD4 | 0xDC => {
                let a = self.fetch16(bus);
                if self.cond(y) {
                    bus.note_oam(self.sp, true);
                    bus.tick();
                    let pc = self.pc;
                    self.push(bus, pc);
                    self.pc = a;
                }
            }
            0xCD => {
                let a = self.fetch16(bus);
                bus.note_oam(self.sp, true);
                bus.tick();
                let pc = self.pc;
                self.push(bus, pc);
                self.pc = a;
            }
            _ if x == 3 && z == 6 => {
                let v = self.fetch(bus);
                self.alu(y, v);
            }
            _ if x == 3 && z == 7 => {
                bus.note_oam(self.sp, true);
                bus.tick();
                let pc = self.pc;
                self.push(bus, pc);
                self.pc = u16::from(y) * 8;
            }
            0xCB => {
                let cb = self.fetch(bus);
                self.execute_cb(bus, cb);
            }
            0xE0 => {
                let a = 0xFF00 | u16::from(self.fetch(bus));
                bus.write(a, self.a);
            }
            0xF0 => {
                let a = 0xFF00 | u16::from(self.fetch(bus));
                self.a = bus.read(a);
            }
            0xE2 => bus.write(0xFF00 | u16::from(self.c), self.a),
            0xF2 => self.a = bus.read(0xFF00 | u16::from(self.c)),
            0xEA => {
                let a = self.fetch16(bus);
                bus.write(a, self.a);
            }
            0xFA => {
                let a = self.fetch16(bus);
                self.a = bus.read(a);
            }
            0xE8 => {
                let e = self.fetch(bus);
                self.sp = self.add_sp_e(e);
                bus.tick();
                bus.tick();
            }
            0xF8 => {
                let e = self.fetch(bus);
                let v = self.add_sp_e(e);
                self.set_hl(v);
                bus.tick();
            }
            0xF9 => {
                self.sp = self.hl();
                bus.tick();
            }
            0xF3 => {
                self.ime = false;
                self.ei_pending = false;
            }
            0xFB => self.ei_pending = true,
            _ => {
                // D3 DB DD E3 E4 EB EC ED F4 FC FD: the real CPU locks up.
                self.locked = true;
                let at = self.pc.wrapping_sub(1);
                bus.log(format!("CPU locked: illegal opcode {op:02X} at {at:04X} (ROM bank {}, SP {:04X})",
                    bus.cart.rom_bank, self.sp));
            }
        }
    }

    fn execute_cb(&mut self, bus: &mut Bus, op: u8) {
        let x = op >> 6;
        let y = (op >> 3) & 7;
        let z = op & 7;
        let v = self.reg(bus, z);
        match x {
            0 => {
                let c_in = u8::from(self.flag(C));
                let (r, c) = match y {
                    0 => (v.rotate_left(1), v >> 7),
                    1 => (v.rotate_right(1), v & 1),
                    2 => (v << 1 | c_in, v >> 7),
                    3 => (v >> 1 | c_in << 7, v & 1),
                    4 => (v << 1, v >> 7),
                    5 => ((v as i8 >> 1) as u8, v & 1),
                    6 => (v.rotate_left(4), 0),
                    _ => (v >> 1, v & 1),
                };
                self.set_flags(r == 0, false, false, c != 0);
                self.set_reg(bus, z, r);
            }
            1 => {
                let c = self.flag(C);
                self.set_flags(v & (1 << y) == 0, false, true, c);
            }
            2 => self.set_reg(bus, z, v & !(1 << y)),
            _ => self.set_reg(bus, z, v | (1 << y)),
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::gb::{GameBoy, Model};

    /// A machine with the LCD on, run until the PPU is in mode 2 at `dot` (a multiple of 4
    /// below 80), so the next instruction's triggers land on row `dot / 4 + 1`.
    fn machine_in_mode2(model: Model, dot: u16) -> GameBoy {
        let mut gb = GameBoy::with_model(vec![0u8; 0x8000], model, None).unwrap();
        gb.bus.ppu.lcdc = 0x91;
        let mut n = 0;
        while !(gb.bus.ppu.mode() == 2 && gb.bus.ppu.dot == dot) {
            gb.bus.tick();
            n += 1;
            assert!(n < 100_000, "PPU never reached mode 2 at dot {dot}");
        }
        gb
    }

    fn set_oam_word(gb: &mut GameBoy, row: usize, word: usize, v: u16) {
        let i = row * 8 + word * 2;
        gb.bus.ppu.oam[i] = v as u8;
        gb.bus.ppu.oam[i + 1] = (v >> 8) as u8;
    }

    fn row_words(gb: &GameBoy, row: usize) -> [u16; 4] {
        let o = &gb.bus.ppu.oam;
        let w = |i: usize| u16::from(o[row * 8 + i]) | u16::from(o[row * 8 + i + 1]) << 8;
        [w(0), w(2), w(4), w(6)]
    }

    /// Rows 4 and 5 as in the PPU formula tests: row 4 [0x5678, 0x1111, 0x9ABC, 0x2222],
    /// row 5 [0x1234, 0x3333, 0x4444, 0x5555].
    fn two_rows(gb: &mut GameBoy) {
        for (w, v) in [0x5678u16, 0x1111, 0x9ABC, 0x2222].into_iter().enumerate() {
            set_oam_word(gb, 4, w, v);
        }
        for (w, v) in [0x1234u16, 0x3333, 0x4444, 0x5555].into_iter().enumerate() {
            set_oam_word(gb, 5, w, v);
        }
    }

    #[test]
    fn inc_hl_in_oam_range_corrupts_the_row_being_read_on_a_dmg() {
        let mut gb = machine_in_mode2(Model::Dmg, 16);
        two_rows(&mut gb);
        gb.bus.cart.rom[0x100] = 0x23; // INC HL
        gb.cpu.pc = 0x100;
        gb.cpu.set_hl(0xFE08);
        gb.cpu.step(&mut gb.bus);
        assert_eq!(gb.cpu.hl(), 0xFE09, "the instruction itself still runs");
        // The fetch took the dot to 20, so the internal cycle corrupted row 5, as a write.
        assert_eq!(row_words(&gb, 5), [0x123C, 0x1111, 0x9ABC, 0x2222]);
        assert_eq!(row_words(&gb, 4), [0x5678, 0x1111, 0x9ABC, 0x2222], "the preceding row is untouched");
        assert_eq!(row_words(&gb, 6), [0, 0, 0, 0], "no other row is touched");
    }

    #[test]
    fn ld_a_hl_plus_in_oam_range_corrupts_read_and_write_on_a_dmg() {
        let mut gb = machine_in_mode2(Model::Dmg, 16);
        set_oam_word(&mut gb, 3, 0, 0x0F0F);
        for (w, v) in [0x3333u16, 0x1111, 0x5555, 0x2222].into_iter().enumerate() {
            set_oam_word(&mut gb, 4, w, v);
        }
        for (w, v) in [0x00FFu16, 0x4444, 0x6666, 0x7777].into_iter().enumerate() {
            set_oam_word(&mut gb, 5, w, v);
        }
        gb.bus.cart.rom[0x100] = 0x2A; // LD A,[HL+]
        gb.cpu.pc = 0x100;
        gb.cpu.set_hl(0xFE28); // OAM byte 40, in row 5's range (the row corrupted is the PPU's)
        gb.cpu.step(&mut gb.bus);
        assert_eq!(gb.cpu.a, 0xFF, "OAM reads are blocked in mode 2, but the access still corrupts");
        assert_eq!(gb.cpu.hl(), 0xFE29);
        // Row 5 is read+written in one M-cycle: the complex pattern copies row 4 (with its
        // word0 corrupted to 0x1337) to rows 5 and 3.
        let expect = [0x1337u16, 0x1111, 0x5555, 0x2222];
        assert_eq!(row_words(&gb, 4), expect);
        assert_eq!(row_words(&gb, 5), expect);
        assert_eq!(row_words(&gb, 3), expect);
    }

    #[test]
    fn oam_corruption_does_not_happen_on_a_colour_outside_mode_2_or_outside_oam() {
        // A Color is not affected, even in mode 2 with HL in OAM range.
        let mut gb = machine_in_mode2(Model::Cgb, 16);
        two_rows(&mut gb);
        gb.bus.cart.rom[0x100] = 0x23;
        gb.cpu.pc = 0x100;
        gb.cpu.set_hl(0xFE08);
        gb.cpu.step(&mut gb.bus);
        assert_eq!(row_words(&gb, 5), [0x1234, 0x3333, 0x4444, 0x5555]);

        // A DMG with HL outside OAM range does not corrupt either.
        let mut gb = machine_in_mode2(Model::Dmg, 16);
        two_rows(&mut gb);
        gb.bus.cart.rom[0x100] = 0x23;
        gb.cpu.pc = 0x100;
        gb.cpu.set_hl(0xC000);
        gb.cpu.step(&mut gb.bus);
        assert_eq!(row_words(&gb, 5), [0x1234, 0x3333, 0x4444, 0x5555]);

        // And a DMG outside mode 2 does not corrupt, even with HL in OAM range.
        let mut gb = GameBoy::with_model(vec![0u8; 0x8000], Model::Dmg, None).unwrap();
        gb.bus.ppu.lcdc = 0x91;
        let mut n = 0;
        while !(gb.bus.ppu.mode() == 0 && gb.bus.ppu.dot == 300) {
            gb.bus.tick();
            n += 1;
            assert!(n < 100_000, "PPU never reached mode 0 at dot 300");
        }
        two_rows(&mut gb);
        gb.bus.cart.rom[0x100] = 0x23;
        gb.cpu.pc = 0x100;
        gb.cpu.set_hl(0xFE08);
        gb.cpu.step(&mut gb.bus);
        assert_eq!(row_words(&gb, 5), [0x1234, 0x3333, 0x4444, 0x5555]);
    }
}
