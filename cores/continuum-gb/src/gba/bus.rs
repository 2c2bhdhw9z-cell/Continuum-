//! The GBA memory map and everything clocked by the CPU: waitstates (WAITCNT and the work RAM's
//! own control, every access sequential or not as the CPU says, and the cartridge's prefetch
//! buffer), I/O registers, the four DMA channels, the four timers, interrupts, the keypad, the
//! display timing, sound (the four PSG channels from the Game Boy core, plus the two DirectSound
//! FIFOs) and the save chip.
//!
//! Every access first spends its cycles and then happens, the way the real bus finishes a read
//! or a write at the end of its last cycle; so a timer read sees the time the read ends.

use serde::{Deserialize, Serialize};

use super::ppu::Ppu;
use super::ppu::W;
use super::save::{Save, SaveKind};
use crate::apu::Apu;

pub const CPU_HZ: u64 = 16_777_216;
pub(super) const LINE: u32 = 1232;
const HBLANK_AT: u32 = 1007;
/// The first of a line's 240 dots comes this many cycles into it; the last ends at HBlank.
const FIRST_DOT_AT: u32 = HBLANK_AT - 4 * W as u32;
/// When a line reads which backgrounds are on: before its first dot.
const BG_LATCH_AT: u32 = 40;
const FRAME: u64 = LINE as u64 * 228;

pub const IRQ_VBLANK: u16 = 1;
pub const IRQ_HBLANK: u16 = 2;
pub const IRQ_VCOUNT: u16 = 4;
pub const IRQ_TIMER0: u16 = 8;
pub const IRQ_DMA0: u16 = 0x100;
pub const IRQ_KEYPAD: u16 = 0x1000;

#[derive(Clone, Default, Serialize, Deserialize)]
struct Dma {
    src: u32,
    dst: u32,
    count: u32,
    active: bool,
    /// Units still to move when a higher priority channel cut in, whether the next one
    /// follows on from the one before it (it does: the interrupted channel picks up where it
    /// stopped, as on the console), and, when the cut came between a unit's read and its
    /// write, the value already read and the address it still has to be written to.
    #[serde(skip)]
    pending_channel: Option<(u32, bool)>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct Timer {
    counter: u16,
    reload: u16,
    ctrl: u16,
    acc: u32,
}

/// The last stage of the console's sound. The mix is a ten-bit number with SOUNDBIAS's level
/// added, and what does not fit in ten bits is cut off; then it goes out as pulses, the faster
/// they come (SOUNDBIAS bits 14-15) the fewer steps of loudness each can have.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum SoundLimit {
    /// No limit but the phone's own.
    Off,
    #[default]
    Clip,
    /// The limit and the steps.
    Exact,
}

impl SoundLimit {
    /// One of the console's ten-bit steps, in ours: a recorded channel at full volume swings
    /// 512 of them and 16384 of ours either side.
    const STEP: i32 = 32;

    fn apply(self, v: i32, soundbias: u16) -> i16 {
        if self == SoundLimit::Off {
            return v.clamp(-32768, 32767) as i16;
        }
        let bias = i32::from(soundbias & 0x3FE) * Self::STEP;
        let mut level = (v + bias).clamp(0, 0x3FF * Self::STEP);
        if self == SoundLimit::Exact {
            // Nine bits at 32 KHz, down to six at 262 KHz.
            let step = (Self::STEP * 2) << (soundbias >> 14);
            level -= level % step;
        }
        (level - bias) as i16
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct Fifo {
    data: Vec<i8>,
    current: i8,
}

/// The cartridge's prefetch buffer (WAITCNT bit 14). While the CPU runs from the cartridge, any
/// cycle in which the CPU leaves the cartridge bus alone (an internal cycle, or a read or write
/// somewhere else) is used to read the next halfwords ahead, one at a time with sequential
/// timing, into a queue of eight. An opcode waiting there then takes the CPU one cycle instead of
/// a cartridge read (an ARM opcode is two halfwords).
///
/// The rules, as measured on a real console by the author of the timing test programs in
/// tests/gba.rs (Alyosha's), whose own emulator models them this way:
/// - an opcode read that is not the oldest one held empties the queue: the CPU reads the
///   cartridge itself, and reading ahead starts again after it;
/// - an opcode read of the halfword on its way waits for the rest of that read, except a jump
///   to it in the very first cycle of the first read after such a restart, which is read
///   non-sequentially by the CPU instead;
/// - when the queue is full it stops; the CPU can still take what it holds, and once it has
///   taken the last one the next opcode read is a non-sequential one that starts it again;
/// - at a 128 KiB boundary it keeps reading but never gets anything into the queue, and the
///   CPU reads the boundary itself, non-sequentially;
/// - the CPU reading or writing the cartridge or its save chip throws the queue away, and if
///   that happens in the cycle a halfword being read ahead arrives, it costs one cycle more.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Prefetch {
    /// Allowed to read ahead (it is switched on again by the next opcode read it misses).
    run: bool,
    /// The halfword being read ahead, or the next one to read.
    read: u32,
    /// The oldest halfword held: the next opcode it can hand out. 0 when it has nothing to hand
    /// out (thrown away, or emptied after it was full).
    check: u32,
    /// Halfwords held.
    held: u32,
    /// Cycles spent on the read in progress, 0 when none has started.
    done: u32,
    /// Cycles that read takes.
    wait: u32,
    /// It found the queue full and stopped.
    full: bool,
    /// The read in progress is at a 128 KiB boundary: it never arrives.
    boundary: bool,
    /// It has got past the first cycle of a read since it last started again.
    following: bool,
    /// The next opcode read it cannot hand out is a non-sequential one.
    force_n: bool,
    /// A read arrived in the cycle just ticked.
    arrived: bool,
    /// WAITCNT bit 14.
    enabled: bool,
}

/// Room in the queue, in halfwords.
const PREFETCH_HALVES: u32 = 8;

impl Prefetch {
    /// `n` cycles in which the cartridge bus is free for it, each doing what the console's
    /// prefetch unit does in a cycle: start a read if there is room, or carry one on.
    #[inline(always)]
    fn tick(&mut self, n: u32) {
        self.arrived = false;
        if !self.run || self.check == 0 || self.full {
            return;
        }
        self.tick_run(n);
    }

    #[inline(never)]
    fn tick_run(&mut self, mut n: u32) {
        while n > 0 {
            if self.done == 0 {
                if self.held == PREFETCH_HALVES {
                    self.full = true;
                    return;
                }
                self.boundary = self.read & 0x1_FFFE == 0;
                self.done = 1;
                self.arrived = false;
                n -= 1;
            } else {
                self.following = true;
                let s = n.min(self.wait - self.done);
                self.done += s;
                n -= s;
                if self.done == self.wait {
                    self.done = 0;
                    if !self.boundary {
                        self.held += 1;
                        self.read = self.read.wrapping_add(2);
                    }
                    self.arrived = n == 0;
                    if !self.enabled {
                        self.run = false;
                        return;
                    }
                }
            }
        }
    }

    /// The CPU took the last halfword it held.
    fn emptied(&mut self) {
        if self.full {
            self.check = 0;
            self.force_n = true;
        }
        if !self.enabled {
            self.check = 0;
        }
    }

    /// The CPU read the halfword (or the ARM opcode) it was in the middle of reading: it starts
    /// on the next one after it.
    fn taken_over(&mut self, bytes: u32) {
        self.read = self.read.wrapping_add(bytes);
        self.check = self.check.wrapping_add(bytes);
        self.done = 0;
        if !self.enabled {
            self.check = 0;
            self.run = false;
        }
    }
}

/// Machine state added after the save-state layout was fixed. It is saved after the rest of the
/// machine (`Gba::save_state`), so a state made before it was added still loads, and these then
/// start from their defaults.
#[derive(Clone, Serialize, Deserialize)]
pub struct BusTiming {
    pub prefetch: Prefetch,
    /// The bus cycle just gone was an opcode read, so the next opcode read can be sequential.
    after_code: bool,
    /// The last opcode read was a Thumb one.
    thumb: bool,
    /// The cycle each timer's `counter` was last pinned to: a running timer counts on from it.
    pub timer_at: [u64; 4],
    /// Internal memory control ($04000800): bits 24-27 set the work RAM's wait states.
    pub memcnt: u32,
    /// The cycle each channel switched on to run straight away really starts (two cycles
    /// after the write; the CPU carries on until then), `u64::MAX` for none.
    dma_due: [u64; 4],
    /// Not used any more; it keeps its place in the saved layout.
    bus_end: u64,
}

impl Default for BusTiming {
    fn default() -> Self {
        BusTiming { prefetch: Prefetch::default(), after_code: false, thumb: false, timer_at: [0; 4], memcnt: 0x0D00_0020, dma_due: [u64::MAX; 4], bus_end: 0 }
    }
}

/// A signal on its way to the processor: what it reads now, and the changes still travelling
/// towards it (each with the cycle it gets there).
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Signal {
    level: bool,
    coming: [(u64, bool); 4],
    n: u8,
}

impl Signal {
    /// The level it ends up at once everything on its way has arrived.
    fn last(&self) -> bool {
        if self.n == 0 { self.level } else { self.coming[usize::from(self.n) - 1].1 }
    }

    fn push(&mut self, at: u64, level: bool) {
        if self.last() == level {
            return;
        }
        if self.n == 4 {
            self.arrive();
        }
        let at = if self.n == 0 { at } else { at.max(self.coming[usize::from(self.n) - 1].0) };
        self.coming[usize::from(self.n)] = (at, level);
        self.n += 1;
    }

    fn arrive(&mut self) {
        self.level = self.coming[0].1;
        self.coming.rotate_left(1);
        self.n -= 1;
    }

    /// What it reads at cycle `now`.
    #[inline(always)]
    fn at(&mut self, now: u64) -> bool {
        while self.n > 0 && self.coming[0].0 <= now {
            self.arrive();
        }
        self.level
    }

    /// The cycle it goes high, if it is not high yet and on its way there.
    fn rises(&self) -> Option<u64> {
        self.coming[..usize::from(self.n)].iter().find(|c| c.1).map(|c| c.0)
    }

    /// The processor stood still for a DMA from cycle `from` up to `to`: its last two steps in
    /// did not happen in those cycles.
    fn stall(&mut self, from: u64, to: u64) {
        for c in &mut self.coming[..usize::from(self.n)] {
            if c.0 >= from && c.0 <= to {
                c.0 = if c.0 == from { to } else { to + 1 };
            }
        }
    }
}

/// The interrupt line's and the halt's short-lived state. Saved last (`Gba::save_state`): a state
/// is made at the end of a frame, just when the VBlank interrupt is on its way.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Lines {
    /// IME and a flag IE allows, as the processor sees it.
    irq: Signal,
    /// The same without IME: what ends a halt.
    wake: Signal,
    /// The first cycle of the last bus access (or the last cycle of its own) of the instruction
    /// just run: when the processor looks at the interrupt line.
    looked: u64,
    /// The cycle the halt in progress took hold.
    halt_at: u64,
    /// The flags raised last, and the cycle they can first be read in IF.
    raised: (u16, u64),
    /// The video-capture DMA runs this frame: looked at once, at the end of the picture before.
    capture: bool,
}

/// The mini BIOS this core puts at $00000000: the IRQ vector and the real BIOS's IRQ dispatcher
/// (save registers, call the handler at [$03FFFFFC], restore, return). Everything else the BIOS
/// does is high-level (`bios.rs`).
fn full_fifo() -> [u8; 2] {
    [100; 2]
}

fn yes() -> bool {
    true
}

fn mini_bios() -> Vec<u8> {
    let mut b = vec![0u8; 0x4000];
    let mut put = |a: usize, op: u32| b[a..a + 4].copy_from_slice(&op.to_le_bytes());
    for v in (0..0x20).step_by(4) {
        put(v, 0xEAFF_FFFE); // B . (unused vectors)
    }
    put(0x18, 0xEA00_0042); // B $128
    // The BIOS's own wait, at $70: a processor that halts waits here for the interrupt, and the
    // handler's return comes back into it (which is why the real one's return address is $74).
    // It has to be a loop that can be left, not `B .`: the return address the handler works back
    // to lands on $74, so $74 has to jump back to $70 and $70 has to let the interrupt be taken.
    put(0x70, 0xEAFF_FFFE); // B $70 (the wait the handler subtracts four from)
    put(0x74, 0xEAFF_FFFB); // B $70 (what the handler actually returns to)
    put(0x128, 0xE92D_500F); // STMFD SP!, {R0-R3, R12, LR}
    put(0x12C, 0xE3A0_0301); // MOV R0, #$04000000
    put(0x130, 0xE28F_E000); // ADD LR, PC, #0
    put(0x134, 0xE510_F004); // LDR PC, [R0, #-4]
    put(0x138, 0xE8BD_500F); // LDMFD SP!, {R0-R3, R12, LR}
    put(0x13C, 0xE25E_F004); // SUBS PC, LR, #4
    // Never run; there so a BIOS read from outside after an IRQ or SWI returns what the real
    // BIOS's prefetch would (games and tests read it).
    put(0x144, 0xE55E_C002);
    put(0x190, 0xE3A0_2004);
    b
}

/// A bus that answers from a list instead of a machine, for the one-instruction processor tests
/// (`tests/sst.rs`), whose addresses are anywhere at all. Test only.
#[cfg(feature = "bus_script")]
#[derive(Clone, Default)]
pub struct BusScript {
    /// Where the instruction under test is, and what it is: other opcode reads get their own
    /// address back.
    pub base: u32,
    pub opcode: u32,
    /// The reads still to come, as (bytes, address, value), and any that came out different.
    pub reads: std::collections::VecDeque<(u32, u32, u32)>,
    pub wrong: Vec<(u32, u32)>,
    pub wrote: Vec<(u32, u32, u32)>,
}

#[cfg(feature = "bus_script")]
impl BusScript {
    fn code(&self, addr: u32) -> u32 {
        if addr == self.base { self.opcode } else { addr }
    }

    fn read(&mut self, addr: u32, size: u32) -> u32 {
        match self.reads.pop_front() {
            Some((n, a, v)) if n == size && a & !(n - 1) == addr & !(size - 1) => v,
            // A signed halfword at an odd address is a byte to us: the same byte of it.
            Some((1, a, v)) if size == 2 && a == addr => v * 0x0101,
            _ => {
                self.wrong.push((size, addr));
                0
            }
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Bus {
    #[cfg(feature = "bus_script")]
    #[serde(skip)]
    pub script: Option<BusScript>,
    /// DirectSound A/B volume from the core options, percent. Output only, not saved.
    #[serde(skip, default = "full_fifo")]
    pub fifo_vol: [u8; 2],
    /// Smooth DirectSound between samples (core option). Output only.
    #[serde(skip)]
    pub fifo_smooth: bool,
    /// How the console's output stage is imitated (core option).
    #[serde(skip)]
    pub sound_limit: SoundLimit,
    /// The game's own music engine, mixed again at the output rate ("Advance music quality").
    /// Output only: it reads the engine's state out of the machine's memory every frame.
    #[serde(skip)]
    pub mp2k: super::mp2k::Mp2k,
    /// The two channels' samples on their way out at the output rate. Saved after the layout
    /// above (see `Gba::save_state`).
    #[serde(skip)]
    pub(super) fifo_out: super::fifo_filter::FifoFilter,
    /// Answer the Game Boy Player handshake and take its rumble bit (core option).
    #[serde(skip)]
    pub gbp: bool,
    /// Keep the BIOS's unpacking inside the size the data asks for, the way VisualBoy Advance
    /// did, instead of spilling over it like a real console (core option). Output only.
    #[serde(skip, default = "yes")]
    pub vba_compat: bool,
    /// Bytes written to the AGBEEG Aging Cartridge's CI register ($04999990), a single-byte
    /// MMIO register the ROM uses to report test results headlessly (null-terminated test
    /// name, null-terminated "PASS"/"FAIL", repeated, then null-terminated "DONE"). Not part
    /// of a save state: it is only a log for the test harness.
    #[serde(skip)]
    pub ci_log: Vec<u8>,
    #[serde(skip)]
    gbp_i: u8,
    #[serde(skip)]
    pub gbp_motor: bool,
    #[serde(skip, default = "mini_bios")]
    pub bios: Vec<u8>,
    /// Running a real BIOS file (core option): SWIs go through it instead of the built-in calls.
    #[serde(default)]
    pub real_bios: bool,
    /// Cartridge extras: clock, solar, gyro, rumble or tilt.
    #[serde(default)]
    pub gpio: super::gpio::Gpio,
    /// CPU writes so far, for idle-loop detection (not saved).
    #[serde(skip)]
    pub writes: u64,
    pub ewram: Vec<u8>,
    pub iwram: Vec<u8>,
    pub io: Vec<u8>,
    pub pal: Vec<u8>,
    pub vram: Vec<u8>,
    pub oam: Vec<u8>,
    #[serde(skip)]
    pub rom: Vec<u8>,
    pub save: Save,
    pub ppu: Ppu,
    pub apu: Apu,
    dma: [Dma; 4],
    timers: [Timer; 4],
    fifo: [Fifo; 2],
    pub halted: bool,
    /// Pressed keys, bit set = pressed, in KEYINPUT order.
    pub keys: u16,
    line_cycle: u32,
    pub line: u32,
    /// Cycles spent but not yet run through the rest of the machine.
    pending: u32,
    pub cycles: u64,
    last_addr: u32,
    pub exec_pc: u32,
    pub bios_latch: u32,
    open_bus: u32,
    /// Past-the-end cartridge reads follow GBATEK's stepping rule (`unsafe/unsafe` checks it)
    /// rather than the zero fill a fixed-size ROM array gives.
    #[serde(skip)]
    pub open_fill_stepping: bool,
    gb_acc: u32,
    seq_acc: u32,
    #[serde(skip)]
    pub frame_ready: bool,
    /// Interrupts on their way to the processor, and the halt (saved on its own).
    #[serde(skip)]
    pub lines: Lines,
    /// Mid-scanline span state: the line a span belongs to (-1: none open) and the next dot
    /// to render from on it. Not saved: a state made mid-line re-renders the line whole.
    #[serde(skip)]
    span_line: i32,
    #[serde(skip)]
    span_x: u32,
    /// The OAM snapshot taken at the previous line's HBlank: sprite evaluation is one line
    /// ahead, so a write to OAM during a line reaches the picture a line later. Empty until
    /// the first HBlank, when the live OAM is used instead. Not saved.
    #[serde(skip)]
    oam_snap: Vec<u8>,
    /// The background-enable bits (DISPCNT 8-11) each of the last three lines read, newest
    /// first, and the line the newest is from. Not saved; re-synced from DISPCNT on load.
    #[serde(skip)]
    bg_latch: [u16; 3],
    #[serde(skip)]
    bg_latched: u64,
    /// Absolute line counter (never wraps), so what is dated by it survives the 228-line wrap.
    #[serde(skip)]
    line_abs: u64,
    #[serde(skip)]
    in_dma: bool,
    /// What the small work RAM's own data lines last carried (see `drive`). Not saved.
    #[serde(skip)]
    iwram_bus: u32,
    /// The value the last unit of each channel's transfers carried. The channel keeps it, and
    /// carries it again when it reads from where nothing answers. Not saved.
    #[serde(skip)]
    dma_bus: [u32; 4],
    /// A transfer had the bus after the opcode just read, so its value is what is on the lines.
    #[serde(skip)]
    dma_was_last: bool,
    #[serde(skip)]
    dma_last: u32,
    /// A SWP is between its read and its write: the bus is locked, so a DMA that comes due
    /// waits until the write has happened (the Aging Cartridge's "SWP LOCKS BUS"). Only ever
    /// true while one instruction runs, so it is not saved.
    #[serde(skip)]
    pub dma_locked: bool,
    /// Where a halt has to go back to when it ends: the wait at $70 is the BIOS's own, and once
    /// the interrupt has been dealt with it returns the processor to the game. Saved with the
    /// rest of the short-lived state, not in the fixed layout above.
    #[serde(skip)]
    pub halt_return: Option<u32>,
    /// Saved on its own after the rest (see `BusTiming`).
    #[serde(skip)]
    pub tm: BusTiming,
    /// The link port's transfer, and whether a second phone is on the cable (`sio.rs`).
    #[serde(skip)]
    pub sio: super::sio::Sio,
    /// The BIOS sound driver's work area (SWI 0x1A `SoundDriverInit`), or 0 when no game has
    /// started it, and the mode it was last given (SWI 0x1B). Not saved: they live in the
    /// game's own memory as the SoundArea itself, which is saved, but the driver's pointer
    /// to it is the BIOS's own business; after a state is loaded the driver is quiet until
    /// the game starts it again (it only ever does that once, at start-up).
    #[serde(skip)]
    pub sound_area: u32,
    #[serde(skip)]
    pub sound_mode: u32,
    /// Whether the driver's V-Blank DMA is running (SWI 0x28/0x29). Not saved, with the
    /// rest of the driver state above.
    #[serde(skip)]
    pub sound_vsync_on: bool,
    /// The Wireless Adapter on the link port (`rfu.rs`), and whether the setting lets a game
    /// that looks for one find it.
    #[serde(skip)]
    pub rfu: super::rfu::Rfu,
    #[serde(skip)]
    pub rfu_allowed: bool,
    /// RCNT's SD pin was driven high in general-purpose mode: the start of the adapter's reset.
    #[serde(skip)]
    rfu_sd_high: bool,
    /// ROM bytes cheat codes change while they are on (cheats.rs): (offset into the cartridge,
    /// byte), sorted. Not saved: the app sets the codes.
    #[serde(skip)]
    pub rom_patches: Vec<(u32, u8)>,
    /// Speed only, never saved: the cycle the next counting timer overflows (`u64::MAX` when
    /// none is counting), so the clock isn't worked out for all four timers on every access.
    /// `None` means a timer changed and it has to be worked out again.
    #[serde(skip)]
    next_timer: Option<u64>,
    /// The cycle each timer's reload value was last written to land on, and the value it had.
    #[serde(skip)]
    reload_was: [(u64, u16); 4],
    /// The last cycle a timer switched on still reads as it stood before, and that count.
    #[serde(skip)]
    counter_was: [(u64, u16); 4],
    /// Speed only, never saved: the earliest cycle a DMA is due (`u64::MAX`: none is).
    #[serde(skip)]
    next_dma: u64,
    /// Speed only, never saved: a channel waits for an HBlank, a VBlank, a line or a sound queue,
    /// so one can come due in the middle of an instruction.
    #[serde(skip)]
    dma_armed: bool,
    /// Speed only, never saved: the cycle before which running the machine on changes
    /// nothing but the clock counters and the sound chip. Up to there `run_pending` moves the
    /// counters and leaves the sound for later; 0 = worked out again on the next access.
    #[serde(skip)]
    fast_until: u64,
    /// Speed only: cycles the sound chip has still to run through. No output sample, no
    /// sequencer step and no event falls inside them, so running them later in one go comes out
    /// exactly the same (`sync_sound`).
    #[serde(skip)]
    lazy_sound: u32,
    /// Speed only, never saved: one cartridge halfword's cycles in each wait-state area,
    /// [area][seq], worked out from WAITCNT when it is written (and after a state load)
    /// instead of on every cartridge access.
    #[serde(skip)]
    rom_wait: [[u32; 2]; 3],
}

impl Bus {
    pub fn new(rom: Vec<u8>) -> Bus {
        let save = Save::detect(&rom);
        let mut apu = Apu::default();
        apu.agb = true;
        apu.write(0xFF26, 0); // the GBA starts with sound off
        let mp2k = super::mp2k::Mp2k::new(&rom);
        let mut bus = Bus {
            fifo_vol: [100; 2],
            fifo_smooth: false,
            sound_limit: SoundLimit::default(),
            mp2k,
            fifo_out: Default::default(),
            gbp: false,
            vba_compat: true,
            ci_log: Vec::new(),
            gbp_i: 0,
            sio: Default::default(),
            sound_area: 0,
            sound_mode: super::bios::SOUND_DRIVER_DEFAULT_MODE,
            sound_vsync_on: true,
            rfu: Default::default(),
            rfu_allowed: true,
            rfu_sd_high: false,
            gbp_motor: false,
            bios: mini_bios(),
            real_bios: false,
            writes: 0,
            gpio: super::gpio::Gpio::new(super::gpio::detect(&rom)),
            ewram: vec![0; 0x40000],
            iwram: vec![0; 0x8000],
            io: vec![0; 0x400],
            pal: vec![0; 0x400],
            vram: vec![0; 0x18000],
            oam: vec![0; 0x400],
            rom,
            save,
            ppu: Ppu::default(),
            apu,
            dma: Default::default(),
            timers: Default::default(),
            fifo: Default::default(),
            halted: false,
            keys: 0,
            // Where the picture is when the console's BIOS hands over to the cartridge: the only
            // cycle that satisfies every one of the timing programs that measure from there.
            line_cycle: 839,
            line: 126,
            pending: 0,
            cycles: 0,
            last_addr: 0,
            exec_pc: 0x0800_0000,
            bios_latch: 0xE129_F000,
            open_bus: 0,
            open_fill_stepping: false,
            gb_acc: 0,
            seq_acc: 0,
            frame_ready: false,
            lines: Lines::default(),
            span_line: -1,
            span_x: 0,
            oam_snap: Vec::new(),
            bg_latch: [0; 3],
            bg_latched: 0,
            line_abs: 0,
            in_dma: false,
            dma_bus: [0; 4],
            dma_was_last: false,
            dma_last: 0,
            dma_locked: false,
            halt_return: None,
            tm: BusTiming::default(),
            rom_patches: Vec::new(),
            next_timer: None,
            iwram_bus: 0,
            next_dma: u64::MAX,
            dma_armed: false,
            reload_was: [(0, 0); 4],
            counter_was: [(0, 0); 4],
            fast_until: 0,
            lazy_sound: 0,
            #[cfg(feature = "bus_script")]
            script: None,
            rom_wait: [[0; 2]; 3],
        };
        bus.work_out_rom_wait();
        bus
    }

    /// The cartridge's wait states from WAITCNT (`rom16`'s table, worked out once).
    fn work_out_rom_wait(&mut self) {
        let wc = u32::from(self.io16(0x204));
        for ws in 0..3usize {
            let seq = if wc & [0x10, 0x80, 0x400][ws] != 0 { 2 } else { [3, 5, 9][ws] };
            let non = [5, 4, 3, 9][((wc >> (2 + ws as u32 * 3)) & 3) as usize];
            self.rom_wait[ws] = [non, seq];
        }
    }

    /// Forget the times worked out ahead (after a state load replaced the timers or the DMAs).
    pub fn forget_cached_times(&mut self) {
        self.next_timer = None;
        self.note_dma();
        self.fast_until = 0;
        self.work_out_rom_wait();
    }

    /// A cheat code's read: memory as the program sees it, with no time passing (cheats.rs).
    pub fn cheat_read(&self, addr: u32, width: u8) -> u32 {
        match width {
            1 => self.peek8(addr),
            2 => self.peek16(addr),
            _ => self.peek32(addr),
        }
    }

    /// A cheat code's write, made as the processor would make it (so registers answer), with no
    /// time passing.
    pub fn cheat_write(&mut self, addr: u32, width: u8, v: u32) {
        let save = addr >> 25 == 7;
        match width {
            1 => self.poke8(addr, v as u8),
            2 if save => self.save.write8(addr, (v >> ((addr & 1) * 8)) as u8),
            2 => self.poke16(addr & !1, v as u16),
            _ if save => self.save.write8(addr, (v >> ((addr & 3) * 8)) as u8),
            _ => {
                self.poke16(addr & !3, v as u16);
                self.poke16((addr & !3) + 2, (v >> 16) as u16);
            }
        }
    }

    /// A ROM halfword at `off` through the cheat codes' patches.
    fn patched(&self, off: u32, v: u32) -> u32 {
        let byte = |o: u32, own: u32| {
            self.rom_patches.binary_search_by_key(&o, |p| p.0).map_or(own, |i| u32::from(self.rom_patches[i].1))
        };
        byte(off, v & 0xFF) | byte(off + 1, v >> 8) << 8
    }

    /// Switched on with a BIOS of its own to run: where the picture is then, as measured on a
    /// console after a reset (NanoBoyAdvance, ppu.cc).
    pub(super) fn power_on(&mut self) {
        self.line = 225;
        self.line_cycle = LINE - 226;
    }

    pub fn post_bios(&mut self) {
        self.io[0x300] = 1; // POSTFLG
        // The start-up jingle used timer 0, and stopped it where it stood. The low byte is what
        // Alyosha's `timer_reset` finds there on a console; the high byte is not known.
        self.timers[0].counter = 0xFF8B;
        self.io[0x88] = 0x00;
        self.io[0x89] = 0x02; // SOUNDBIAS $200
        // BG2/BG3 affine identity.
        for base in [0x20usize, 0x30] {
            self.io[base] = 0;
            self.io[base + 1] = 1;
            self.io[base + 6] = 0;
            self.io[base + 7] = 1;
        }
    }

    pub(super) fn io16(&self, a: usize) -> u16 {
        u16::from(self.io[a]) | u16::from(self.io[a + 1]) << 8
    }

    pub(super) fn set_io16(&mut self, a: usize, v: u16) {
        self.io[a] = v as u8;
        self.io[a + 1] = (v >> 8) as u8;
    }

    pub fn request_irq(&mut self, bits: u16) {
        self.request_irq_at(bits, self.now());
    }

    fn request_irq_at(&mut self, bits: u16, at: u64) {
        let v = self.io16(0x202);
        let new = bits & !v;
        if new != 0 {
            let same = self.lines.raised.1 == at + 1;
            self.lines.raised = (new | if same { self.lines.raised.0 } else { 0 }, at + 1);
        }
        self.set_io16(0x202, v | bits);
        self.irq_changed(at);
    }

    /// A flag, IE or IME changed at cycle `at`. The processor sees what that does to the
    /// interrupt line two cycles later, whichever way it changed: an interrupt switched off in
    /// that time is still taken if the processor looks before the change gets there.
    fn irq_changed(&mut self, at: u64) {
        let on = self.irq_requested();
        self.lines.wake.push(at + Self::IRQ_DELAY, on);
        self.lines.irq.push(at + Self::IRQ_DELAY, on && self.io[0x208] & 1 != 0);
    }

    /// The cycles a change takes to get to the processor.
    const IRQ_DELAY: u64 = 2;
    /// The cycles the processor takes to start again once it sees the flag that ends a halt.
    const HALT_LEAVE: u64 = 1;

    /// The few pieces of state that live only a handful of cycles — a transfer in progress on
    /// the link port, the units a DMA has left after a higher priority channel cut in — so a
    /// save state made in the middle of one carries on the same. (The interrupt's part of it is
    /// as older states had it; `lines` is what counts now.)
    pub fn cycle_state(
        &self,
    ) -> (super::sio::Sio, (bool, u64, bool), (u8, [Option<(u32, bool)>; 4]), Option<u32>) {
        let pend = self.dma.each_ref().map(|d| d.pending_channel);
        (self.sio.clone(), (self.irq_requested(), self.now() + 1, false), (0, pend), self.halt_return)
    }

    /// For a state with nothing of the sound filter in it.
    pub(super) fn hold_fifo_levels(&mut self) {
        self.fifo_out.hold([self.fifo[0].current, self.fifo[1].current]);
    }

    pub fn set_cycle_state(
        &mut self,
        c: (super::sio::Sio, (bool, u64, bool), (u8, [Option<(u32, bool)>; 4]), Option<u32>),
    ) {
        let (sio, _, (wait, pend), halt_return) = c;
        self.sio = sio;
        self.halt_return = halt_return;
        for (ch, (d, p)) in self.dma.iter_mut().zip(pend).enumerate() {
            d.pending_channel = p;
            if wait & (1 << ch) != 0 {
                self.tm.dma_due[ch] = 0;
            }
        }
    }

    /// For a state with nothing of `lines` in it: what is asked for now is on its way.
    pub(super) fn restart_lines(&mut self) {
        let capture = self.io16(0xDE) & 0xB000 == 0xB000;
        self.lines = Lines { looked: self.now(), halt_at: self.now(), capture, ..Lines::default() };
        self.irq_changed(self.now());
    }

    /// The interrupt line as the instruction just run found it.
    #[inline(always)]
    pub fn irq_line(&mut self) -> bool {
        let looked = self.lines.looked;
        self.lines.irq.at(looked)
    }

    /// The processor stops until a flag IE allows is set.
    pub fn halt(&mut self) {
        self.halted = true;
        self.lines.halt_at = self.now();
    }

    /// The cycle the halted processor starts again, if what ends the halt is on its way.
    fn wakes_at(&mut self) -> Option<u64> {
        let halt_at = self.lines.halt_at;
        let seen = if self.lines.wake.at(halt_at) { Some(halt_at) } else { self.lines.wake.rises() };
        seen.map(|t| t + Self::HALT_LEAVE)
    }

    /// Ends the halt if its time has come.
    pub fn wake(&mut self) -> bool {
        if self.wakes_at().is_none_or(|t| t > self.now()) {
            return false;
        }
        self.halted = false;
        self.lines.looked = self.now();
        true
    }

    pub fn irq_requested(&self) -> bool {
        self.io16(0x200) & self.io16(0x202) & 0x3FFF != 0
    }

    // ------------------------------------------------------------ timing

    /// Cycles of one 16-bit cartridge read in wait-state area `ws` (0 to 2), from WAITCNT.
    #[inline(always)]
    fn rom16(&self, ws: u32, seq: bool) -> u32 {
        self.rom_wait[ws as usize][seq as usize]
    }

    /// Cycles one access takes: 32 bits wide or not, sequential (following on from the one
    /// before, which only the cartridge cares about) or not.
    fn cost(&self, addr: u32, word: bool, seq: bool) -> u32 {
        match addr >> 24 {
            0x02 => {
                // 15 minus the setting is the number of wait states (15 would lock the console up).
                let w = 16 - ((self.tm.memcnt >> 24) & 15).min(14);
                if word { 2 * w } else { w }
            }
            0x05 => if word { 2 } else { 1 },
            // VRAM belongs to the picture unit, which is using it all through the visible part
            // of a line: a CPU access has to wait a cycle for it, whether it reads or writes.
            // In the blank the unit is idle, so nothing is added there.
            0x06 => {
                let n = if word { 2 } else { 1 };
                n + u32::from(self.line < 160 && self.line_cycle < HBLANK_AT)
            }
            0x08..=0x0D => {
                // The cartridge bus is 16 bits wide: a word is a halfword and the one after it.
                let ws = (addr >> 25) - 4;
                let first = self.rom16(ws, seq);
                if word { first + self.rom16(ws, true) } else { first }
            }
            0x0E | 0x0F => [5, 4, 3, 9][(self.io16(0x204) & 3) as usize],
            _ => 1,
        }
    }

    /// Lets `n` cycles pass with the cartridge bus free: the prefetch buffer reads ahead in them.
    fn spend(&mut self, n: u32) {
        self.pending += n;
        self.tm.prefetch.tick(n);
    }

    /// The first cycle of a cartridge access is still one the prefetch unit has to itself (it
    /// gives the bus up at the end of it). Says whether a halfword it was reading arrived in
    /// that cycle, which holds the bus one cycle longer.
    fn cart_first_cycle(&mut self) -> bool {
        self.tm.prefetch.tick(1);
        self.tm.prefetch.arrived
    }

    /// A data read or write (by the CPU or by DMA) spends its cycles. `seq` is the access
    /// following on from the one before: the second word on of a block transfer or a DMA.
    fn data(&mut self, addr: u32, word: bool, seq: bool) {
        if !self.in_dma {
            self.dma_catch_up();
            self.lines.looked = self.now();
        }
        let seq = seq && addr & 0x1_FFFF != 0;
        let mut c = self.cost(addr, word, seq);
        if (0x08..=0x0F).contains(&(addr >> 24)) {
            // The cartridge or its save chip: whatever was being read ahead is thrown away.
            c += u32::from(self.cart_first_cycle());
            let p = &mut self.tm.prefetch;
            p.done = 0;
            p.check = 0;
            self.pending += c;
        } else {
            self.spend(c);
        }
        #[cfg(feature = "gba_trace")]
        eprintln!("  {:6} data {addr:08X} {} {} +{c}", self.now(), if word { 32 } else { 16 }, if seq { "S" } else { "N" });
        self.tm.after_code = false;
    }

    /// Before the processor's next bus access: a DMA that has come due by now takes the bus first.
    #[inline(always)]
    fn dma_catch_up(&mut self) {
        // A SWP holds the bus for its read and write: nothing starts until it is done.
        if self.dma_locked {
            return;
        }
        if self.dma_armed && self.now() >= self.fast_until {
            // Something that starts one can have happened during this instruction.
            self.run_pending();
        }
        while self.next_dma <= self.now() {
            if !self.dma_run(0) {
                break;
            }
        }
    }

    /// Works out again when the next transfer is due.
    fn note_dma(&mut self) {
        self.next_dma = self.tm.dma_due.iter().copied().min().unwrap_or(u64::MAX);
        self.dma_armed = (0..4).any(|ch| self.io16(0xBA + ch * 12) & 0xB000 > 0x8000);
    }

    /// Channel `ch` is due at cycle `at` (one that is due already, or busy, misses it).
    fn dma_ask(&mut self, ch: usize, at: u64) {
        if self.tm.dma_due[ch] == u64::MAX {
            self.tm.dma_due[ch] = at;
            self.next_dma = self.next_dma.min(at);
        }
    }

    /// An opcode read from the cartridge, from the prefetch buffer when it can. Returns the
    /// cycles it takes, its first cycle included.
    fn cart_code(&mut self, addr: u32, thumb: bool, seq: bool) -> u32 {
        let glitch = u32::from(self.cart_first_cycle());
        let ws = (addr >> 25) - 4;
        let (n16, s16) = (self.rom16(ws, false), self.rom16(ws, true));
        let p = &mut self.tm.prefetch;
        #[cfg(feature = "gba_trace")]
        eprintln!("  {:6} code {addr:08X} {} pf run={} read={:08X} check={:08X} held={} done={}/{} full={} fol={} glitch={glitch}", self.cycles + u64::from(self.pending), if seq { "S" } else { "N" }, p.run, p.read, p.check, p.held, p.done, p.wait, p.full, p.following);
        let (step, edge) = if thumb { (2, 0x1_FFFE) } else { (4, 0x1_FFFC) };
        if p.check != 0 && addr & !(step - 1) == p.check {
            if p.check != p.read && p.held > 0 {
                p.check = p.check.wrapping_add(2);
                p.held -= 1;
                if thumb || (p.check != p.read && p.held > 0) {
                    if !thumb {
                        p.check = p.check.wrapping_add(2);
                        p.held -= 1;
                    }
                    if p.held == 0 {
                        p.emptied();
                    }
                    return 1;
                }
                // An ARM opcode whose second half is still on its way.
                let wait = p.wait - p.done + 1;
                p.held = 0;
                p.taken_over(2);
                p.run = p.enabled;
                return wait;
            }
            if addr & edge == 0 {
                // A 128 KiB boundary: the CPU reads it itself, non-sequentially.
                p.taken_over(step);
                return if thumb { n16 } else { n16 + s16 } + glitch;
            }
            // On its way: wait for the rest of that read, unless this is a non-sequential read
            // in the very first cycle of the first read since it last started again.
            let first = if !seq && p.done == 1 && !p.following { n16 } else { p.wait - p.done + 1 };
            p.taken_over(step);
            if !thumb {
                p.run = p.enabled;
            }
            return if thumb { first } else { first + s16 };
        }
        // Nothing it can hand out: the CPU reads the cartridge itself, and reading ahead starts
        // again after it.
        let seq = seq && !p.force_n && addr & edge != 0;
        p.force_n = false;
        let c = match (thumb, seq) {
            (true, true) => s16,
            (true, false) => n16,
            (false, true) => 2 * s16,
            (false, false) => n16 + s16,
        } + glitch;
        let enabled = p.enabled;
        *p = Prefetch {
            run: enabled,
            read: if enabled { addr.wrapping_add(step) } else { 0 },
            check: if enabled { addr.wrapping_add(step) } else { 0 },
            wait: s16,
            enabled,
            ..Prefetch::default()
        };
        c
    }

    /// Cycles run so far, counting those spent but not yet run through the machine.
    pub fn now(&self) -> u64 {
        self.cycles + u64::from(self.pending)
    }

    /// Cycles left in the current scanline.
    pub fn cycles_to_line_end(&self) -> u32 {
        LINE.saturating_sub(self.line_cycle).max(1)
    }

    /// Internal CPU cycles: the bus is free (the prefetch buffer reads ahead, and a DMA can run
    /// alongside them), and the opcode read after them is non-sequential.
    pub fn idle(&mut self, n: u32) {
        let end = self.now() + u64::from(n);
        if self.next_dma < end || self.dma_armed && end >= self.fast_until {
            self.idle_with_dma(n);
        } else {
            self.idle_only(n);
        }
        self.lines.looked = end - u64::from(n > 0);
    }

    fn idle_only(&mut self, n: u32) {
        #[cfg(feature = "gba_trace")]
        eprintln!("  {:6} idle +{n}", self.now());
        self.spend(n);
        self.tm.after_code = false;
    }

    /// Cycles the BIOS spends running its own instructions. Unlike the inside of a multiply these
    /// use the bus every cycle, so a DMA holds them up.
    pub fn bios_busy(&mut self, n: u32) {
        if self.next_dma >= self.now() + u64::from(n) && !self.dma_armed {
            return self.idle(n);
        }
        for _ in 0..n {
            self.dma_catch_up();
            if self.halted {
                // That DMA wrote HALTCNT. The bus's cycle of handing back comes after the wait.
                self.sit_out_halt();
                self.idle_only(1);
            }
            self.idle_only(1);
            self.run_pending();
        }
        self.lines.looked = self.now() - 1;
    }

    /// Sits out a halt begun in the middle of a BIOS call by what the call wrote (HALTCNT under
    /// a CpuSet). Gives up after a few frames so that a halt nothing ends still hands back to
    /// the caller, halted.
    pub fn sit_out_halt(&mut self) {
        let end = self.now() + 4 * u64::from(super::FRAME_CYCLES);
        while self.halted && !self.wake() && self.now() < end {
            self.halt_skip();
        }
    }

    #[inline(never)]
    fn idle_with_dma(&mut self, n: u32) {
        let end = self.now() + u64::from(n);
        loop {
            self.run_pending();
            let now = self.now();
            if now >= end {
                break;
            }
            if self.next_dma <= now {
                self.dma_run(end);
                continue;
            }
            let left = (end - now) as u32;
            let left = if self.dma_armed { left.min(self.to_event()) } else { left };
            self.idle_only(u64::from(left).min(self.next_dma - now) as u32);
        }
        self.tm.after_code = false;
    }

    /// Cycles until the next line edge or timer overflow: what can start a DMA.
    fn to_event(&mut self) -> u32 {
        let edge = if self.line_cycle < HBLANK_AT { HBLANK_AT } else { LINE } - self.line_cycle;
        let timer = self.next_timer_at().saturating_sub(self.cycles);
        u64::from(edge).min(timer).max(1) as u32
    }

    /// An opcode read at `addr`, Thumb or ARM. `seq` is the CPU saying it follows on from the
    /// opcode before (false for the first read after a jump); it only does when the bus cycle
    /// before was an opcode read too.
    pub fn code(&mut self, addr: u32, thumb: bool, seq: bool) -> u32 {
        #[cfg(feature = "bus_script")]
        if let Some(s) = &mut self.script {
            return s.code(addr) & if thumb { 0xFFFF } else { !0 };
        }
        self.dma_catch_up();
        self.lines.looked = self.now();
        let seq = seq && self.tm.after_code;
        self.exec_pc = addr;
        self.tm.thumb = thumb;
        if (0x08..=0x0D).contains(&(addr >> 24)) {
            let c = self.cart_code(addr, thumb, seq);
            self.pending += c;
        } else {
            let c = self.cost(addr, !thumb, seq);
            self.spend(c);
        }
        self.tm.after_code = true;
        self.dma_was_last = false;
        self.run_pending();
        let v = self.opcode(addr, thumb);
        if self.dma_was_last {
            // A transfer came in right behind the opcode.
            self.open_bus = self.dma_last;
        }
        v
    }

    /// The opcode at `addr`, which stays on the data lines after it is read.
    fn opcode(&mut self, addr: u32, thumb: bool) -> u32 {
        if thumb {
            let v = self.fetch16(addr);
            // What an unmapped read returns afterwards: the last opcode read, arranged by where
            // the code runs from (two halves of the same opcode for most of the memory map).
            if addr >> 24 == 0 {
                self.open_bus = self.fetch32(addr & !3);
            } else {
                self.drive(addr, v, 2);
            }
            v
        } else {
            let v = self.fetch32(addr);
            self.drive(addr, v, 4);
            if addr < 0x4000 {
                // What a BIOS read from outside returns: the last opcode the BIOS read.
                self.bios_latch = v;
            }
            v
        }
    }

    /// A read or write leaves its value on the data lines, where a read nothing answers finds it.
    /// A narrow one fills them with copies of itself, except in the memories that are 32 bits
    /// wide: the small work RAM keeps what its other lanes last carried, and the sprite memory
    /// always gives the whole word.
    #[inline(always)]
    fn drive(&mut self, addr: u32, v: u32, bytes: u32) {
        self.open_bus = match addr >> 24 {
            0x03 => {
                let at = (addr & 3 & !(bytes - 1)) * 8;
                let lanes = (u32::MAX >> (32 - 8 * bytes)) << at;
                self.iwram_bus = self.iwram_bus & !lanes | v << at & lanes;
                self.iwram_bus
            }
            0x07 => self.peek32(addr & !3),
            0x02 | 0x05 | 0x06 | 0x08..=0x0F => match bytes {
                1 => (v & 0xFF) * 0x0101_0101,
                2 => (v & 0xFFFF) * 0x1_0001,
                _ => v,
            },
            0x04 if addr & 0xFF_FFFF < 0x400 => match bytes {
                1 => (v & 0xFF) * 0x0101_0101,
                2 => (v & 0xFFFF) * 0x1_0001,
                _ => v,
            },
            _ => return,
        };
    }

    // ------------------------------------------------------------ CPU access

    /// Before the processor reads a register: the sound chip is brought up to date (the
    /// speed path leaves it behind between events).
    #[inline(always)]
    fn before_io_read(&mut self, addr: u32) {
        if addr >> 24 == 0x04 {
            self.sync_sound();
        }
    }

    /// Before a register is written: the sound chip is brought up to date, and what lies ahead
    /// is worked out again afterwards (the write can start a timer, a transfer or the sound).
    fn before_io_write(&mut self) {
        self.sync_sound();
        self.fast_until = 0;
    }

    /// Start and end of a frame: everything owed is run, and what lies ahead worked out afresh.
    pub fn sync_all(&mut self) {
        self.sync_sound();
        self.fast_until = 0;
    }

    pub fn read8(&mut self, addr: u32) -> u32 {
        #[cfg(feature = "bus_script")]
        if let Some(s) = &mut self.script {
            return s.read(addr, 1);
        }
        self.data(addr, false, false);
        self.run_pending();
        self.before_io_read(addr);
        let v = self.peek8(addr);
        self.drive(addr, v, 1);
        v
    }

    pub fn read16(&mut self, addr: u32) -> u32 {
        #[cfg(feature = "bus_script")]
        if let Some(s) = &mut self.script {
            return s.read(addr, 2);
        }
        self.data(addr, false, false);
        self.run_pending();
        self.before_io_read(addr);
        if self.eeprom_at(addr) {
            return u32::from(self.save.eeprom_read());
        }
        let v = self.fetch16(addr);
        self.drive(addr, v, 2);
        v
    }

    pub fn read32(&mut self, addr: u32) -> u32 {
        self.read32_seq(addr, false)
    }

    /// A word read; `seq` for the second word on of a block transfer.
    pub fn read32_seq(&mut self, addr: u32, seq: bool) -> u32 {
        #[cfg(feature = "bus_script")]
        if let Some(s) = &mut self.script {
            return s.read(addr, 4);
        }
        self.data(addr, true, seq);
        self.run_pending();
        self.before_io_read(addr);
        if self.eeprom_at(addr) {
            // The cartridge bus is 16 bits wide: a word is two reads, two bits.
            let lo = u32::from(self.save.eeprom_read());
            return lo | u32::from(self.save.eeprom_read()) << 16;
        }
        let v = self.fetch32(addr);
        self.drive(addr, v, 4);
        v
    }

    /// The EEPROM's own address range (cartridges up to 16 MiB put it all over $0D000000).
    /// Reading it takes the chip's next bit: the answer to a read request, or 1 (ready).
    /// Before this the phone core always answered 1 here, so a game read back nothing but
    /// $FF and called its save broken (Super Mario Advance 2: "Your save data is corrupt").
    /// `peek16` still answers 1: it does not consume a bit, so opcode fetches and cheat
    /// reads through it leave the chip alone.
    #[inline(always)]
    fn eeprom_at(&self, addr: u32) -> bool {
        addr >> 24 == 0x0D && self.save.kind == SaveKind::Eeprom && self.rom.len() <= 0x100_0000
    }

    pub fn write8(&mut self, addr: u32, v: u8) {
        #[cfg(feature = "bus_script")]
        if let Some(s) = &mut self.script {
            return s.wrote.push((1, addr, u32::from(v)));
        }
        self.writes += 1;
        self.data(addr, false, false);
        self.run_pending();
        self.poke8(addr, v);
        self.drive(addr, u32::from(v), 1);
        self.run_pending();
    }

    pub fn write16(&mut self, addr: u32, v: u16) {
        #[cfg(feature = "bus_script")]
        if let Some(s) = &mut self.script {
            return s.wrote.push((2, addr, u32::from(v)));
        }
        self.writes += 1;
        self.data(addr, false, false);
        self.run_pending();
        if addr >> 25 == 7 {
            // The save chip's 8-bit bus takes the byte the address lands on.
            self.save.write8(addr, (v >> ((addr & 1) * 8)) as u8);
            return;
        }
        self.poke16(addr & !1, v);
        self.drive(addr, u32::from(v), 2);
        self.run_pending();
    }

    pub fn write32(&mut self, addr: u32, v: u32) {
        self.write32_seq(addr, v, false);
    }

    /// A word write; `seq` for the second word on of a block transfer.
    pub fn write32_seq(&mut self, addr: u32, v: u32, seq: bool) {
        #[cfg(feature = "bus_script")]
        if let Some(s) = &mut self.script {
            return s.wrote.push((4, addr, v));
        }
        self.writes += 1;
        self.data(addr, true, seq);
        self.run_pending();
        if addr >> 25 == 7 {
            self.save.write8(addr, (v >> ((addr & 3) * 8)) as u8);
            return;
        }
        // A single store to a channel's control register sets the count and switches it on in
        // one go: the halfwords are written together, not one after the other with the machine
        // running in between (which would start the channel with half the setting in place).
        let a = (addr & 0xFF_FFFF) as usize;
        let dma_cnt = (0xB8..0xE0).contains(&a) && (a - 0xB8) % 12 == 0;
        if addr >> 24 == 0x04 && dma_cnt {
            self.before_io_write();
            self.io_write16(a, v as u16);
            self.io_write16(a + 2, (v >> 16) as u16);
            self.run_pending();
            return;
        }
        self.poke16(addr & !3, v as u16);
        self.poke16((addr & !3) + 2, (v >> 16) as u16);
        self.run_pending();
    }

    fn vram_index(addr: u32) -> usize {
        let a = (addr & 0x1FFFF) as usize;
        if a >= 0x18000 { a - 0x8000 } else { a }
    }

    fn vram_hole(&self, addr: u32) -> bool {
        self.io[0] & 7 >= 3 && addr & 0x1_C000 == 0x1_8000
    }

    /// `peek16` with the work RAMs and the plain part of the cartridge read straight (the
    /// speed path); everything else goes through `peek16` itself. Same values.
    #[inline(always)]
    fn fetch16(&self, addr: u32) -> u32 {
        let r = |m: &[u8], i: usize| u32::from(m[i]) | u32::from(m[i + 1]) << 8;
        match addr >> 24 {
            0x03 => r(&self.iwram, (addr & 0x7FFE) as usize),
            0x02 => r(&self.ewram, (addr & 0x3FFFE) as usize),
            0x08..=0x0C => {
                let a = (addr & 0x1FF_FFFE) as usize;
                if a >= 0x100 && a + 1 < self.rom.len() && self.rom_patches.is_empty() {
                    r(&self.rom, a)
                } else {
                    self.peek16(addr)
                }
            }
            _ => self.peek16(addr),
        }
    }

    /// `peek32` the same way.
    #[inline(always)]
    fn fetch32(&self, addr: u32) -> u32 {
        let a = addr & !3;
        match a >> 24 {
            0x02 | 0x03 | 0x08..=0x0C => self.fetch16(a) | self.fetch16(a + 2) << 16,
            _ => self.peek32(addr),
        }
    }

    pub fn peek8(&self, addr: u32) -> u32 {
        if addr >> 24 == 0x0E {
            if let Some(v) = self.gpio.tilt_read(addr) {
                return u32::from(v);
            }
        }
        if addr >> 25 == 7 {
            return u32::from(self.save.read8(addr));
        }
        let h = self.peek16(addr & !1);
        if addr & 1 != 0 { h >> 8 } else { h & 0xFF }
    }

    pub fn peek16(&self, addr: u32) -> u32 {
        if addr >> 25 == 7 {
            return u32::from(self.save.read8(addr)) * 0x0101;
        }
        let addr = addr & !1;
        let r = |m: &[u8], i: usize| u32::from(m[i]) | u32::from(m[i + 1]) << 8;
        match addr >> 24 {
            0x00 => {
                if addr < 0x4000 {
                    if self.exec_pc < 0x4000 {
                        r(&self.bios, addr as usize)
                    } else {
                        (self.bios_latch >> ((addr & 2) * 8)) & 0xFFFF
                    }
                } else {
                    self.open_bus >> ((addr & 2) * 8) & 0xFFFF
                }
            }
            0x02 => r(&self.ewram, (addr & 0x3FFFF) as usize),
            0x03 => r(&self.iwram, (addr & 0x7FFF) as usize),
            0x04 => {
                let a = addr & 0xFF_FFFF;
                if a < 0x400 {
                    u32::from(self.io_read16(a as usize))
                } else if a & 0xFFFC == 0x800 {
                    // Internal memory control, mirrored every 64 KiB.
                    (self.tm.memcnt >> ((a & 2) * 8)) & 0xFFFF
                } else if a < 0x1000 {
                    0
                } else {
                    // Above the mirrors the region is unmapped, and the shared lines answer.
                    self.open_bus >> ((addr & 2) * 8) & 0xFFFF
                }
            }
            0x05 => r(&self.pal, (addr & 0x3FF) as usize),
            // With a bitmap on screen the mirror of the sprite tiles is not there.
            0x06 if self.vram_hole(addr) => 0,
            0x06 => r(&self.vram, Self::vram_index(addr)),
            0x07 => r(&self.oam, (addr & 0x3FF) as usize),
            0x08..=0x0D => {
                if self.save.kind == SaveKind::Eeprom && addr >> 24 == 0x0D && self.rom.len() <= 0x100_0000 {
                    return 1;
                }
                if (0x0800_00C4..=0x0800_00C9).contains(&addr) {
                    if let Some(v) = self.gpio.read(addr) {
                        return u32::from(v);
                    }
                }
                let a = (addr & 0x1FF_FFFF) as usize;
                if a + 1 < self.rom.len() {
                    let v = r(&self.rom, a);
                    if self.rom_patches.is_empty() { v } else { self.patched(a as u32, v) }
                } else {
                    // Past the end of the cartridge image the space is zero-filled (GBAHawk keeps
                    // a full-size ROM array and indexes it), while the jsmolka program that checks
                    // the other rule (values that step by one) wants that one instead.
                    // Past the end of the cartridge the bus keeps counting, as GBATEK describes:
                    // the shared address/data lines leave 16-bit values that step by one.
                    (addr >> 1) & 0xFFFF
                }
            }
            0x0E | 0x0F => u32::from(self.save.read8(addr)) * 0x0101,
            _ => self.open_bus >> ((addr & 2) * 8) & 0xFFFF,
        }
    }

    pub fn peek32(&self, addr: u32) -> u32 {
        let a = addr & !3;
        if a >> 24 == 0x0E || a >> 24 == 0x0F {
            return u32::from(self.save.read8(addr)) * 0x0101_0101;
        }
        self.peek16(a) | self.peek16(a + 2) << 16
    }

    fn poke8(&mut self, addr: u32, v: u8) {
        match addr >> 24 {
            0x02 => self.ewram[(addr & 0x3FFFF) as usize] = v,
            0x03 => self.iwram[(addr & 0x7FFF) as usize] = v,
            0x04 => {
                self.before_io_write();
                let a = (addr & 0xFF_FFFF) as usize;
                if a == 0x999990 {
                    // The AGBEEG Aging Cartridge's CI register: a byte of a test result.
                    self.ci_log.push(v);
                } else if a < 0x400 {
                    self.io_write8(a, v);
                } else if a & 0xFFFC == 0x800 {
                    let sh = (a & 3) * 8;
                    self.tm.memcnt = (self.tm.memcnt & !(0xFF << sh)) | u32::from(v) << sh;
                }
            }
            // Byte writes to palette and background VRAM write the byte to both halves;
            // to OBJ VRAM and OAM they are ignored.
            0x05 => {
                self.flush_span();
                let a = (addr & 0x3FE) as usize;
                self.pal[a] = v;
                self.pal[a + 1] = v;
            }
            0x06 if self.vram_hole(addr) => {}
            0x06 => {
                self.flush_span();
                let a = Self::vram_index(addr) & !1;
                let limit = if self.io[0] & 7 >= 3 { 0x14000 } else { 0x10000 };
                if a < limit {
                    self.vram[a] = v;
                    self.vram[a + 1] = v;
                }
            }
            0x0E | 0x0F => {
                if !self.gpio.tilt_write(addr, v) {
                    self.save.write8(addr, v);
                }
            }
            _ => {}
        }
    }

    fn poke16(&mut self, addr: u32, v: u16) {
        let w = |m: &mut [u8], i: usize| {
            m[i] = v as u8;
            m[i + 1] = (v >> 8) as u8;
        };
        match addr >> 24 {
            0x02 => w(&mut self.ewram, (addr & 0x3FFFF) as usize),
            0x03 => w(&mut self.iwram, (addr & 0x7FFF) as usize),
            0x04 => {
                self.before_io_write();
                let a = (addr & 0xFF_FFFF) as usize;
                if a == 0x999990 {
                    // The AGBEEG Aging Cartridge's CI register: the low byte of a result.
                    self.ci_log.push(v as u8);
                } else if a < 0x400 {
                    self.io_write16(a, v);
                } else if a & 0xFFFC == 0x800 {
                    let sh = (a & 2) * 8;
                    self.tm.memcnt = (self.tm.memcnt & !(0xFFFF << sh)) | u32::from(v) << sh;
                }
            }
            0x05 => {
                self.flush_span();
                w(&mut self.pal, (addr & 0x3FF) as usize)
            }
            0x06 if self.vram_hole(addr) => {}
            0x06 => {
                self.flush_span();
                w(&mut self.vram, Self::vram_index(addr))
            }
            0x07 => {
                self.flush_span();
                w(&mut self.oam, (addr & 0x3FF) as usize)
            }
            0x08 if (0x0800_00C4..=0x0800_00C9).contains(&addr) => {
                // The clock reads the time on a write, so tell it how long the game has run.
                self.gpio.run_secs = self.cycles / CPU_HZ;
                self.gpio.write(addr, v);
            }
            0x0D if self.save.kind == SaveKind::Eeprom => self.save.eeprom_write(v),
            0x0E | 0x0F => self.save.write8(addr, (v >> ((addr & 1) * 8)) as u8),
            _ => {}
        }
    }

    // ------------------------------------------------------------ I/O

    /// Game Boy sound register for a GBA sound address, if any.
    fn psg_reg(a: usize) -> Option<u16> {
        Some(match a {
            0x60 => 0xFF10, 0x62 => 0xFF11, 0x63 => 0xFF12, 0x64 => 0xFF13, 0x65 => 0xFF14,
            0x68 => 0xFF16, 0x69 => 0xFF17, 0x6C => 0xFF18, 0x6D => 0xFF19,
            0x70 => 0xFF1A, 0x72 => 0xFF1B, 0x73 => 0xFF1C, 0x74 => 0xFF1D, 0x75 => 0xFF1E,
            0x78 => 0xFF20, 0x79 => 0xFF21, 0x7C => 0xFF22, 0x7D => 0xFF23,
            0x80 => 0xFF24, 0x81 => 0xFF25, 0x84 => 0xFF26,
            0x90..=0x9F => 0xFF30 + (a - 0x90) as u16,
            _ => return None,
        })
    }

    /// The switches a sound register of the Advance really has: the bits it lacks read zero,
    /// whatever was written to them. (The Game Boy's chip raises the bits it lacks instead, so
    /// the raw read is not what the console answers here.)
    fn sound_mask(a: usize) -> u16 {
        match a {
            0x60 => 0x007F,
            0x62 | 0x68 => 0xFFC0,
            0x64 | 0x6C | 0x74 => 0x4000,
            0x70 => 0x00E0,
            0x72 => 0xE000,
            0x78 => 0xFF00,
            0x7C => 0x40FF,
            _ => 0xFFFF,
        }
    }

    fn io_read16(&self, a: usize) -> u16 {
        match a {
            0x04 => {
                let mut v = self.io16(4) & 0xFF38;
                if (160..227).contains(&self.line) { v |= 1 }
                if self.line_cycle >= HBLANK_AT { v |= 2 }
                if self.line == u32::from(self.io[5]) { v |= 4 }
                v
            }
            0x06 => self.line as u16,
            // A flag can be read a cycle after it was raised.
            0x202 if self.cycles < self.lines.raised.1 => self.io16(a) & !self.lines.raised.0,
            // Bits the console does not implement read back as zero, whatever was written: BG0
            // and BG1 have no affine wrap bit (13), a window register only holds six bits a
            // byte (its top two read zero), BLDCNT's top two bits and BLDALPHA's bits 5-7 and
            // 13-15 likewise. The mGBA suite writes FFFF to each and reads the mask back.
            0x08 | 0x0A => self.io16(a) & 0xDFFF,
            0x48 | 0x4A => self.io16(a) & 0x3F3F,
            0x50 => self.io16(a) & 0x3FFF,
            0x52 => self.io16(a) & 0x1F1F,
            0x100 | 0x104 | 0x108 | 0x10C => {
                let i = (a - 0x100) / 4;
                let (until, old) = self.counter_was[i];
                if self.cycles <= until { old } else { self.timer_count(i, self.cycles) }
            }
            0x102 | 0x106 | 0x10A | 0x10E => self.timers[(a - 0x100) / 4].ctrl,
            0x120..=0x12B | 0x134 | 0x140..=0x15F => self.sio_read(a),
            0x130 => 0x3FF & !self.keys,
            // The Advance's own sound registers, not the Game Boy sound chip's mirror of them:
            // several bits are fixed, which is how a game tells the Advance's registers from the
            // ones it just wrote.
            0x80 => {
                if self.io16(0x84) & 0x80 != 0 {
                    self.io16(0x80) & 0xFF77
                } else {
                    0
                }
            }
            0x82 => self.io16(0x82) & 0x770F,
            // SOUNDCNT_X: bit 7 is the master switch and the four bits below it say which
            // channels the chip is running. The three bits between them read zero on the
            // Advance, where the Game Boy's own chip raises them — the suite writes FFFF here
            // and reads 0080 back once the channel registers it restored have stopped their
            // channels. The write below already reaches the chip (the sound area's arm does it),
            // so this is only the answer the register gives.
            0x84 => u16::from(self.io[0x84] & 0x80) | u16::from(self.apu.read(0xFF26) & 0x0F),
            // The sound registers are the Game Boy's chip's, but the halves around them are the
            // Advance's own: a register answers with the switches it really has (the bits it
            // lacks read zero, where the Game Boy's chip raises them), a halfword with no
            // register behind it reads zero, and the two in the gap after SOUNDBIAS read the
            // shared lines. The mGBA suite writes FFFF to each and reads the mask back.
            0x60 | 0x62 | 0x64 | 0x68 | 0x6C | 0x70 | 0x72 | 0x74 | 0x78 | 0x7C => {
                self.io16(a) & Self::sound_mask(a)
            }
            0x66 | 0x6A | 0x6E | 0x76 | 0x7A | 0x7E | 0x86 | 0x8A => 0,
            0x8C | 0x8E => (self.open_bus >> ((a & 2) * 8)) as u16,
            0x90 | 0x92 | 0x94 | 0x96 | 0x98 | 0x9A | 0x9C | 0x9E => self.io16(a),
            // A channel's count is written, not read back (the count and the switch are two
            // halfwords, and only the switch's answers), and the switch leaves out the bits the
            // Advance's channel does not have: the Game Pak's DRQ bit sits on the fourth
            // channel, whose first three do not have it.
            0xB8 | 0xC4 | 0xD0 | 0xDC => 0,
            0xBA | 0xC6 | 0xD2 => self.io16(a) & 0xF7E0,
            0xDE => self.io16(a) & 0xFFE0,
            // A halfword the Advance has no register behind reads zero where the lines are
            // driven; the ones a game may write but never read (the video and sound FIFO
            // registers, the address registers, and the whole gap above them) read the shared
            // lines instead.
            0x136 | 0x206 | 0x20A | 0x302 => 0,
            0x10..=0x1F | 0x20..=0x3F | 0x40..=0x47 | 0x4C..=0x4F | 0x54..=0x5F
            | 0xA0..=0xB7 | 0xBC..=0xC3 | 0xC8..=0xCF | 0xD4..=0xDB | 0xE0..=0xFF => {
                (self.open_bus >> ((a & 2) * 8)) as u16
            }
            _ => self.io16(a),
        }
    }

    fn io_write8(&mut self, a: usize, v: u8) {
        match a {
            0xA0..=0xA3 => self.fifo_push(0, v as i8),
            0xA4..=0xA7 => self.fifo_push(1, v as i8),
            0x202 | 0x203 => {
                self.io[a] &= !v;
                self.irq_changed(self.now());
            }
            0x300 | 0x301 if self.exec_pc >= 0x4000 => {} // only the BIOS can reach these
            0x301 => self.halt(),
            _ => {
                if a == 0x84 && v & 0x80 == 0 {
                    self.fifo.iter_mut().for_each(|f| f.data.clear());
                }
                if let Some(r) = Self::psg_reg(a) {
                    self.apu.write(r, v);
                    self.io[a] = v;
                    return;
                }
                let h = a & !1;
                let mut cur = self.io16(h);
                if a & 1 != 0 {
                    cur = (cur & 0x00FF) | u16::from(v) << 8;
                } else {
                    cur = (cur & 0xFF00) | u16::from(v);
                }
                self.io_write16(h, cur);
            }
        }
    }

    pub(super) fn io_write16(&mut self, a: usize, v: u16) {
        // A write to a picture register during HDraw moves the picture from this dot on:
        // draw up to here with the state as it stands first. (DISPSTAT and VCOUNT are not
        // picture registers; the DMA control registers live above this range.)
        if a <= 0x54 && a != 0x04 && a != 0x06 {
            self.flush_span();
        }
        match a {
            0 => {
                // What each line has latched so far, it latched with the old value.
                self.latch_bg();
                self.set_io16(0, v);
            }
            0x04 => {
                let cur = self.io16(4);
                self.set_io16(4, (cur & 7) | (v & 0xFF38));
            }
            0x06 => {}
            0x28..=0x2F | 0x38..=0x3F => {
                self.set_io16(a, v);
                self.ppu.reload_affine(&self.io, false);
            }
            0x82 => {
                self.set_io16(a, v);
                if v & 0x0800 != 0 {
                    self.fifo[0].data.clear();
                }
                if v & 0x8000 != 0 {
                    self.fifo[1].data.clear();
                }
            }
            0xA0..=0xA7 => {
                self.io_write8(a, v as u8);
                self.io_write8(a + 1, (v >> 8) as u8);
            }
            0x60..=0x9F => {
                if a == 0x84 && v & 0x80 == 0 {
                    // Switching the sound off empties the queues.
                    self.fifo.iter_mut().for_each(|f| f.data.clear());
                }
                for (i, b) in [(a, v as u8), (a + 1, (v >> 8) as u8)] {
                    if let Some(r) = Self::psg_reg(i) {
                        self.apu.write(r, b);
                    }
                    self.io[i] = b;
                }
            }
            0xB8 | 0xC4 | 0xD0 | 0xDC | 0xBA | 0xC6 | 0xD2 | 0xDE => {
                // A channel's control register can be written a halfword at a time, and the low
                // half carries the count and the switch: the test programs do exactly that.
                // The control register is at an even address and its high halfword one on; the
                // switch lives in the high halfword, so only a write there can start a channel.
                let ch = (a.wrapping_sub(0xB8)) / 12;
                let hi = (a.wrapping_sub(0xB8)) & 3 == 2;
                let was = self.io16(a) & 0x8000 != 0;
                self.set_io16(a, v);
                let on = self.io16(a) & 0x8000 != 0;
                if hi && !was && on {
                    self.dma_enable(ch);
                }
                if hi && !on {
                    self.tm.dma_due[ch] = u64::MAX;
                }
                self.note_dma();
            }
            0x100 | 0x104 | 0x108 | 0x10C => {
                // Like the control register it lands a cycle after the write: a timer that
                // overflows in that cycle still starts again from the old value.
                let i = (a - 0x100) / 4;
                self.reload_was[i] = (self.cycles + 1, self.timers[i].reload);
                self.timers[i].reload = v;
            }
            0x102 | 0x106 | 0x10A | 0x10E => self.timer_control((a - 0x100) / 4, v),
            0x204 => {
                // Bit 13 is unused and bit 15 says it is an Advance (0), read-only.
                self.set_io16(0x204, v & 0x5FFF);
                self.work_out_rom_wait();
                let thumb = self.tm.thumb;
                let p = &mut self.tm.prefetch;
                let on = v & 0x4000 != 0;
                if !p.enabled && on {
                    p.check = 0;
                    p.held = 0;
                    p.done = 0;
                    p.run = true;
                }
                if p.enabled && !on {
                    // Switched off: a read in progress is finished (and in ARM, a lone half of
                    // an opcode gets its other half), what is held can still be used, and the
                    // next opcode read it cannot hand out is non-sequential.
                    p.force_n = true;
                    if p.done == 0 {
                        if p.held & 1 == 0 || thumb {
                            p.run = false;
                        }
                        if p.held == 0 {
                            p.check = 0;
                        }
                    }
                }
                p.enabled = on;
            }
            0x128 => {
                // The busy bit of a transfer still running is the port's, not the write's.
                let busy = if self.sio_busy() { 0x80 } else { 0 };
                self.set_io16(a, v | busy);
                if self.gbp && v & 0x80 != 0 && (v >> 12) & 3 == 1 && v & 1 == 0 {
                    self.gbp_clock();
                } else if v & 0x80 != 0 && busy == 0 {
                    self.sio_start();
                }
            }
            0x120 | 0x122 if self.in_multi() => {} // the words that came in, read only
            0x124 | 0x126 | 0x150..=0x157 => {}
            0x140 => self.set_io16(a, v & 0x40), // the low three are switched off by writing 1
            0x158 => self.set_io16(a, v & 0x30),
            0x130 => {}
            0x134 => {
                self.set_io16(a, v);
                // General-purpose mode with SD an output: high then low resets the adapter,
                // which is how a game looks for one (gba-link-connection's pingAdapter).
                if v & 0xC000 == 0x8000 && v & 0x20 != 0 {
                    let high = v & 0x02 != 0;
                    if self.rfu_sd_high && !high && self.rfu_allowed {
                        self.rfu.reset();
                    }
                    self.rfu_sd_high = high;
                }
            }
            0x202 => {
                let cur = self.io16(0x202);
                self.set_io16(0x202, cur & !v);
                self.irq_changed(self.now());
            }
            0x300 if self.exec_pc >= 0x4000 => {}
            0x300 => {
                // The flag that says the console has started, once set, stays set; HALTCNT is
                // the high byte.
                self.io[0x300] |= v as u8 & 1;
                self.halt();
            }
            0x200 | 0x208 => {
                self.set_io16(a, v);
                self.irq_changed(self.now());
            }
            _ => self.set_io16(a, v),
        }
    }

    // ------------------------------------------------------------ DMA

    fn dma_enable(&mut self, ch: usize) {
        let base = 0xB0 + ch * 12;
        let src = u32::from(self.io16(base)) | u32::from(self.io16(base + 2)) << 16;
        let dst = u32::from(self.io16(base + 4)) | u32::from(self.io16(base + 6)) << 16;
        let d = &mut self.dma[ch];
        // Channel 0's source register is a bit short, so it cannot reach the cartridge at all:
        // a cartridge address lands in the BIOS area, where a transfer reads what the last one
        // left on the lines (see `dma_channel`), and a save-memory one in video memory.
        d.src = src & if ch == 0 { 0x07FF_FFFF } else { 0x0FFF_FFFF };
        d.dst = dst & if ch == 3 { 0x0FFF_FFFF } else { 0x07FF_FFFF };
        d.active = true;
        self.dma_reload_count(ch);
        if (self.io16(base + 10) >> 12) & 3 == 0 {
            // It starts two cycles after the write that switched it on has ended.
            self.tm.dma_due[ch] = self.now() + 2;
        }
    }

    fn dma_reload_count(&mut self, ch: usize) {
        let base = 0xB0 + ch * 12;
        let c = u32::from(self.io16(base + 8));
        let max = if ch == 3 { 0x10000 } else { 0x4000 };
        self.dma[ch].count = if c == 0 { max } else { c & (max - 1) }.max(1);
        if c != 0 && c & (max - 1) == 0 {
            self.dma[ch].count = max;
        }
    }

    /// Something `timing` waits for happened now: the channels that wait for it come due a cycle
    /// later.
    fn trigger_dma(&mut self, timing: u16) {
        for ch in 0..4 {
            let cnt = self.io16(0xBA + ch * 12);
            if cnt & 0x8000 != 0 && (cnt >> 12) & 3 == timing && self.dma[ch].active {
                self.dma_ask(ch, self.cycles + Self::DMA_AFTER_EDGE);
            }
        }
    }

    const DMA_AFTER_EDGE: u64 = 2;

    /// Runs the transfers that have come due, the lowest channel number first, letting the rest
    /// of the machine catch up after each unit: a line's HBlank, a timer's overflow and the sound
    /// all happen while a long transfer is under way, and a higher priority channel that comes
    /// due then takes the bus between two of its units, as it does on the console. The bus takes
    /// a cycle to hand over and one to come back; one transfer after another needs neither.
    /// Says whether it got through them all.
    /// `busy`: the cycle up to which the processor is only busy inside itself (not held up).
    #[inline(never)]
    fn dma_run(&mut self, busy: u64) -> bool {
        self.run_pending();
        // A transfer can read and write the sound registers: the sound chip catches up first.
        self.sync_sound();
        self.fast_until = 0;
        self.in_dma = true;
        let start = self.now();
        let saves = |a: u32| a >> 24 >= 0x0E;
        let first = (0..4).find(|&c| self.tm.dma_due[c] <= start).unwrap_or(0);
        self.idle_only(if saves(self.dma[first].src) && saves(self.dma[first].dst) { 3 } else { 1 });
        self.dma_advance();
        let mut done = true;
        while let Some(ch) = (0..4).find(|&c| self.tm.dma_due[c] <= self.now()) {
            if self.now() - start > FRAME {
                // Channels that keep coming due during each other hold the bus for good, on the
                // console as well, but its picture goes on. So does this one: what is waiting
                // runs at the next bus access, and the frame gets to end in between.
                done = false;
                break;
            }
            self.dma_channel(ch);
            self.note_dma();
        }
        self.idle_only(1);
        let end = self.now();
        self.lines.irq.stall(start.max(busy), end);
        self.in_dma = false;
        self.note_dma();
        self.run_pending();
        done
    }

    /// Lets the rest of the machine run through the cycles a DMA has spent, so everything that
    /// happens at its own cycle happens at it.
    fn dma_advance(&mut self) {
        let n = std::mem::take(&mut self.pending);
        if n > 0 {
            self.advance(n);
        }
    }

    /// One channel's transfer, when it is picked to run: from its first unit, or from where a
    /// higher priority channel interrupted it.
    fn dma_channel(&mut self, ch: usize) {
        let cntaddr = 0xBA + ch * 12;
        let cnt = self.io16(cntaddr);
        let fifo = (cnt >> 12) & 3 == 3 && (ch == 1 || ch == 2);
        let word = cnt & 0x400 != 0 || fifo;
        let step: u32 = if word { 4 } else { 2 };
        let dctl = if fifo { 2 } else { (cnt >> 5) & 3 };
        let sctl = (cnt >> 7) & 3;
        let resume = self.dma[ch].pending_channel.take();
        #[cfg(feature = "gba_trace")]
        eprintln!("DMA{ch} start now={} src={:08X} dst={:08X} cnt={:04X} resume={:?}", self.now(), self.dma[ch].src, self.dma[ch].dst, cnt, resume);
        let (mut s, mut d) = (self.dma[ch].src, self.dma[ch].dst);
        // The cartridge does its own counting, always upwards: it is given an address once, by
        // whichever end gets there first, and both ends then read and write on from it whatever
        // their own addresses say.
        let in_rom = |a: u32| (0x08..=0x0D).contains(&(a >> 24));
        let mut rom = [s, d].into_iter().find(|&a| in_rom(a));
        // The first unit is a non-sequential read and write, and every one after it sequential,
        // except the one after an end's own address was at the end of a 128 KiB block.
        let last = 0x2_0000 - step;
        let (mut seq, mut s_edge, mut d_edge) = (false, false, false);
        let mut left = match resume {
            Some((left, _)) => left,
            None => {
                let count = if fifo { 4 } else { self.dma[ch].count };
                if self.dma[ch].dst >> 24 == 0x0D {
                    self.save.eeprom_dma(count);
                }
                count
            }
        };
        while left > 0 {
            // Below the work RAM nothing answers a transfer (the BIOS only opens up to the
            // processor): the channel carries what it carried last once more.
            let nothing = s < 0x0200_0000;
            let from = if in_rom(s) { rom.unwrap_or(s) } else { s } & !(step - 1);
            self.data(from, word, seq && !s_edge);
            self.dma_advance();
            s_edge = in_rom(s) && s & 0x1_FFFF & !(step - 1) == last;
            let v = if nothing {
                self.dma_bus[ch]
            } else if self.eeprom_at(from) {
                let lo = u32::from(self.save.eeprom_read());
                if word { lo | u32::from(self.save.eeprom_read()) << 16 } else { lo | lo << 16 }
            } else if word {
                self.peek32(from)
            } else {
                // A halfword sits on both halves of the lines.
                self.peek16(from) * 0x1_0001
            };
            if !nothing {
                self.drive(from, v, step);
                // The channel carries the halfword on both halves, wherever it read it.
                self.open_bus = v;
            }
            if in_rom(s) {
                rom = Some(from.wrapping_add(step));
            }
            self.dma_bus[ch] = v;
            self.dma_was_last = true;
            self.dma_last = v;
            s = match sctl { 0 | 3 => s.wrapping_add(step), 1 => s.wrapping_sub(step), _ => s };
            if in_rom(s) && rom.is_none() {
                rom = Some(s);
            }
            let to = if in_rom(d) { rom.unwrap_or(d) } else { d } & !(step - 1);
            self.data(to, word, (seq || in_rom(from) && in_rom(d)) && !d_edge);
            self.dma_advance();
            d_edge = in_rom(d) && d & 0x1_FFFF & !(step - 1) == last;
            if word {
                self.poke16(to, v as u16);
                self.poke16(to + 2, (v >> 16) as u16);
            } else {
                self.poke16(to, (v >> ((to & 2) * 8)) as u16);
            }
            self.drive(to, v, step);
            if in_rom(d) {
                rom = Some(to.wrapping_add(step));
            }
            d = match dctl { 0 | 3 => d.wrapping_add(step), 1 => d.wrapping_sub(step), _ => d };
            if in_rom(d) && rom.is_none() {
                rom = Some(d);
            }
            seq = true;
            self.dma[ch].src = s;
            self.dma[ch].dst = d;
            left -= 1;
            if left > 0 && self.tm.dma_due[ch] == u64::MAX {
                return; // it switched itself off
            }
            if left > 0 && (0..ch).any(|c| self.tm.dma_due[c] <= self.now()) {
                // A higher priority channel has come due: this one stops here, part way, and
                // carries on from its next unit once that one has run.
                self.dma[ch].pending_channel = Some((left, false));
                return;
            }
        }
        self.tm.dma_due[ch] = u64::MAX;
        if cnt & 0x4000 != 0 {
            self.request_irq_at(IRQ_DMA0 << ch, self.now() + 1);
        }
        let timing = (cnt >> 12) & 3;
        if cnt & 0x200 != 0 && timing != 0 {
            if !fifo {
                self.dma_reload_count(ch);
            }
            if dctl == 3 {
                let base = 0xB0 + ch * 12;
                let dst = u32::from(self.io16(base + 4)) | u32::from(self.io16(base + 6)) << 16;
                self.dma[ch].dst = dst & if ch == 3 { 0x0FFF_FFFF } else { 0x07FF_FFFF };
            }
        } else {
            self.dma[ch].active = false;
            self.set_io16(cntaddr, cnt & 0x7FFF);
        }
    }

    // ------------------------------------------------------------ sound

    /// Asks for a refill of sound queue `n`: the copy that keeps it full comes due at `at`.
    fn fifo_refill(&mut self, n: usize, at: u64) {
        let want = 0x0400_00A0 + 4 * n as u32;
        for ch in 1..3 {
            let cnt = self.io16(0xBA + ch * 12);
            if cnt & 0x8000 != 0 && (cnt >> 12) & 3 == 3 && self.dma[ch].dst == want {
                self.dma_ask(ch, at);
            }
        }
    }

    fn fifo_push(&mut self, n: usize, v: i8) {
        // A write into a queue is ignored while the sound circuit is off (GBAHawk,
        // GBA_System.h `snd_Write_FIFO_Data`: the whole write is gated on `snd_CTRL_power`).
        // That is why a game that fills its queues first and switches sound on afterwards starts
        // with them empty, which the timing programs check.
        if self.io[0x84] & 0x80 == 0 {
            return;
        }
        // The write that fills the last place leaves the queue empty: its counter goes round.
        let f = &mut self.fifo[n];
        f.data.push(v);
        if f.data.len() >= 32 {
            f.data.clear();
        }
    }

    fn gbp_clock(&mut self) {
        // Words the Game Boy Player shifts in. The game answers, and 0x40000026 means the motor is on.
        const WORDS: [u32; 19] = [
            0x0000_494E, 0xB6B1_494E, 0xB6B1_494E, 0xB6B1_544E, 0xABB1_544E, 0xABB1_4E45, 0xB1BA_4E45,
            0xB1BA_4F44, 0xB0BB_4F44, 0xB0BB_8002, 0x1000_0010, 0x2000_0013, 0x4000_0004, 0x3000_0003,
            0x3000_0003, 0x3000_0003, 0x3000_0003, 0x3000_0003, 0x3000_0003,
        ];
        let sent = u32::from(self.io16(0x120)) | u32::from(self.io16(0x122)) << 16;
        if sent & 0xFFFF_FF00 == 0x4000_0000 {
            self.gbp_motor = sent & 0xFF == 0x26;
        }
        let word = WORDS[usize::from(self.gbp_i) % WORDS.len()];
        self.gbp_i = self.gbp_i.wrapping_add(1);
        self.set_io16(0x120, word as u16);
        self.set_io16(0x122, (word >> 16) as u16);
        let cnt = self.io16(0x128);
        self.set_io16(0x128, cnt & !0x80);
        if cnt & 0x4000 != 0 {
            let iflag = self.io16(0x202);
            self.set_io16(0x202, iflag | 0x0080);
        }
    }

    /// Reads the game's music engine out of the machine's memory, ready to be played again at the
    /// output rate. Lifted out of the bus for a moment so it can read the machine it lives in.
    pub fn mp2k_sync(&mut self) {
        let mut m = std::mem::take(&mut self.mp2k);
        m.sync(self, self.apu.out_hz);
        self.mp2k = m;
    }

    fn timer_overflow_sound(&mut self, timer: usize, at: u64) {
        let cnth = self.io16(0x82);
        for n in 0..2 {
            let sel = (cnth >> (10 + n * 4)) & 1;
            if sel as usize != timer {
                continue;
            }
            let f = &mut self.fifo[n];
            if !f.data.is_empty() {
                let sample = f.data.remove(0);
                f.current = sample;
                self.fifo_out.step(n, at, sample, self.apu.out_hz, self.fifo_smooth);
            }
            // The refill is asked for once the queue is down to fourteen units, and the copy
            // starts three cycles after that (GBAHawk, GBA_System.cpp), which is what the timing
            // programs measure.
            if self.fifo[n].data.len() <= 14 {
                self.fifo_refill(n, at + 3);
            }
        }
    }

    fn sound(&mut self, cycles: u32) {
        // The PSG runs at the Game Boy clock (a quarter of the GBA's); its frame sequencer is
        // clocked at 512 Hz.
        // The sequencer's clock rises half way through each period and falls at its end.
        let before = self.seq_acc;
        self.seq_acc += cycles;
        if before < 16384 && self.seq_acc >= 16384 {
            self.apu.frame_rise();
        }
        while self.seq_acc >= 32768 {
            self.seq_acc -= 32768;
            self.apu.frame_step();
            if self.seq_acc >= 16384 {
                self.apu.frame_rise();
            }
        }
        self.gb_acc += cycles;
        let t = self.gb_acc / 4;
        if t == 0 {
            return;
        }
        self.gb_acc -= t * 4;
        let before = self.apu.samples.len();
        self.apu.tick(t);
        let cnth = self.io16(0x82);
        let psg_shift = [2, 1, 0, 0][(cnth & 3) as usize];
        let hq = self.mp2k.live;
        let bias = self.io16(0x88);
        let mut i = before;
        while i + 1 < self.apu.samples.len() {
            if hq {
                self.mp2k.step();
            }
            let fifo = self.fifo_out.next();
            let mut l = i32::from(self.apu.samples[i]) >> psg_shift;
            let mut r = i32::from(self.apu.samples[i + 1]) >> psg_shift;
            for n in 0..2 {
                let full = cnth & (4 << n) != 0;
                // The game's own music engine, mixed again at the output rate, in place of what
                // the engine itself squeezed into this channel. Only where it is really the
                // engine feeding it, and only with the setting on High.
                if let Some(hq) = if hq { self.mp2k.lane(n) } else { None } {
                    let mut v = hq * if full { 128 } else { 64 };
                    v = v * i32::from(self.fifo_vol[n]) / 100;
                    if cnth & (0x100 << (n * 4)) != 0 { r += v }
                    if cnth & (0x200 << (n * 4)) != 0 { l += v }
                    continue;
                }
                let mut v = if full { fifo[n] / 2 } else { fifo[n] / 4 };
                v = v * i32::from(self.fifo_vol[n]) / 100;
                if cnth & (0x100 << (n * 4)) != 0 { r += v }
                if cnth & (0x200 << (n * 4)) != 0 { l += v }
            }
            self.apu.samples[i] = self.sound_limit.apply(l, bias);
            self.apu.samples[i + 1] = self.sound_limit.apply(r, bias);
            i += 2;
        }
    }

    // ------------------------------------------------------------ the clock

    fn timer_shift(ctrl: u16) -> u32 {
        [0, 6, 8, 10][(ctrl & 3) as usize]
    }

    /// How far into its prescaler period the divider already is when our cycle 0 arrives.
    const TIMER_PHASE: u64 = 41;

    /// The last cycle at or before `now` on which a prescaler of `bits` is on one of its
    /// boundaries. One divider runs free from power-on and every timer ticks on its boundaries,
    /// so a timer's ticks fall at a fixed phase however long ago it was switched on; our cycles
    /// count from the first instruction the game runs, a fixed time after the console's own
    /// power-on where the divider starts, so the boundaries sit this far off.
    fn prescaler_at(now: u64, bits: u32) -> u64 {
        let mask = (1u64 << bits) - 1;
        now - (now.wrapping_sub(Self::TIMER_PHASE) & mask)
    }

    /// A timer that is on and counts cycles (not another timer's overflows).
    fn timer_free(&self, i: usize) -> bool {
        let c = self.timers[i].ctrl;
        c & 0x80 != 0 && (i == 0 || c & 4 == 0)
    }

    /// What timer `i` reads at cycle `now`. A running timer's `counter` is its count at
    /// `timer_at`, and every overflow up to the present has already been run.
    fn timer_count(&self, i: usize, now: u64) -> u16 {
        let t = &self.timers[i];
        let at = self.tm.timer_at[i];
        if !self.timer_free(i) || now <= at {
            return t.counter;
        }
        let n = (now - at) >> Self::timer_shift(t.ctrl);
        (u64::from(t.counter) + n).min(0xFFFF) as u16
    }

    /// The cycle a counting timer next overflows.
    fn timer_overflow_at(&self, i: usize) -> u64 {
        let t = &self.timers[i];
        self.tm.timer_at[i] + ((0x1_0000 - u64::from(t.counter)) << Self::timer_shift(t.ctrl))
    }

    /// A write to a timer's control register. It lands a cycle after the write; a timer just
    /// switched on loads its reload value and counts its first tick on the prescaler's next
    /// step from the cycle after that (the prescaler is one free-running divider all four
    /// timers share, so a slow timer's first tick can come early).
    fn timer_control(&mut self, i: usize, v: u16) {
        self.next_timer = None;
        self.fast_until = 0;
        let now = self.cycles + 1;
        let was_on = self.timers[i].ctrl & 0x80 != 0;
        if self.timer_free(i) {
            // An overflow in the cycle the write takes to land still happens.
            let at = self.timer_overflow_at(i);
            if at <= now {
                self.timer_overflow(i, at);
            }
            self.timers[i].counter = self.timer_count(i, now);
        }
        let ctrl = v & 0xC7;
        self.timers[i].ctrl = ctrl;
        if ctrl & 0x80 == 0 {
            return;
        }
        let bits = Self::timer_shift(ctrl);
        let boundary = Self::prescaler_at(now, bits);
        if !was_on {
            if self.timers[i].counter == 0xFFFF && boundary == now && (i == 0 || ctrl & 4 == 0) {
                // Loading the reload value takes a cycle, and a timer stopped at $FFFF can tick
                // in it: it overflows (interrupt and all) before it starts from the reload value.
                self.tm.timer_at[i] = now;
                return;
            }
            self.counter_was[i] = (now, self.timers[i].counter);
            self.timers[i].counter = self.timers[i].reload;
            self.tm.timer_at[i] = boundary + 1;
        } else {
            self.tm.timer_at[i] = boundary;
        }
    }

    /// Runs every timer overflow due by now, earliest first.
    fn run_timers(&mut self) {
        loop {
            let mut next: Option<(u64, usize)> = None;
            for i in 0..4 {
                if self.timer_free(i) {
                    let at = self.timer_overflow_at(i);
                    if at <= self.cycles && next.is_none_or(|(n, _)| at < n) {
                        next = Some((at, i));
                    }
                }
            }
            let Some((at, i)) = next else { break };
            self.timer_overflow(i, at);
        }
    }

    /// The cycle the next counting timer overflows, `u64::MAX` when none is counting.
    fn next_timer_at(&mut self) -> u64 {
        if let Some(t) = self.next_timer {
            return t;
        }
        let mut m = u64::MAX;
        for i in 0..4 {
            if self.timer_free(i) {
                m = m.min(self.timer_overflow_at(i));
            }
        }
        self.next_timer = Some(m);
        m
    }

    fn timer_overflow(&mut self, i: usize, at: u64) {
        self.next_timer = None;
        let (landed, old) = self.reload_was[i];
        self.timers[i].counter = if at <= landed { old } else { self.timers[i].reload };
        self.tm.timer_at[i] = at;
        if self.timers[i].ctrl & 0x40 != 0 {
            self.request_irq_at(IRQ_TIMER0 << i, at);
        }
        if i < 2 {
            self.timer_overflow_sound(i, at);
        }
        if i < 3 && self.timers[i + 1].ctrl & 0x84 == 0x84 {
            if self.timers[i + 1].counter == 0xFFFF {
                self.timer_overflow(i + 1, at);
            } else {
                self.timers[i + 1].counter += 1;
            }
        }
    }

    /// Cycles until the next timer overflow that raises an interrupt, if any.
    fn cycles_to_timer_irq(&self) -> Option<u64> {
        (0..4)
            .filter(|&i| self.timer_free(i) && self.timers[i].ctrl & 0x40 != 0)
            .map(|i| self.timer_overflow_at(i).saturating_sub(self.cycles))
            .min()
    }

    /// Runs the rest of the machine through the cycles spent so far. The usual case (the
    /// speed path): nothing happens before `fast_until`, so only the clock counters move and
    /// the sound chip's share waits in `lazy_sound`. Everything else goes the full way.
    #[inline(always)]
    pub fn run_pending(&mut self) {
        if self.in_dma {
            return;
        }
        let end = self.cycles + u64::from(self.pending);
        if end < self.fast_until {
            let n = self.pending;
            self.pending = 0;
            self.cycles = end;
            self.line_cycle += n;
            self.lazy_sound += n;
            return;
        }
        self.run_pending_full();
    }

    /// Runs the sound chip through the cycles it was left behind by. They hold no output
    /// sample, no sequencer step and no event, so this is what running them one access at a
    /// time would have done.
    #[inline]
    pub fn sync_sound(&mut self) {
        if self.lazy_sound != 0 {
            let n = self.lazy_sound;
            self.lazy_sound = 0;
            self.sound(n);
        }
    }

    /// The cycle before which running on changes nothing but the counters and the sound chip:
    /// the next line edge, timer overflow, sound sequencer step and output sample. 0 (always
    /// the full way) while anything shorter-lived is under way.
    fn work_out_fast_until(&mut self) -> u64 {
        if self.in_dma
            || self.cycles_to_sio().is_some()
            || self.apu.hq
            || self.apu.out_hz == 0
            || self.apu.settling()
        {
            return 0;
        }
        let boundary = if self.line_cycle < HBLANK_AT { HBLANK_AT } else { LINE };
        let mut until = self.cycles + u64::from(boundary - self.line_cycle);
        until = until.min(self.next_timer_at());
        // `sound` with the cycles still owed to it counted in.
        let seq = self.seq_acc + self.lazy_sound;
        let to_seq = if seq < 16384 { 16384 - seq } else { 32768 - seq };
        until = until.min(self.cycles + u64::from(to_seq));
        let hz = self.apu.out_hz;
        let left = crate::apu::CPU_HZ - self.apu.sample_acc();
        let ticks = left.div_ceil(hz);
        let to_sample = (4 * u64::from(ticks)).saturating_sub(u64::from(self.gb_acc + self.lazy_sound));
        until.min(self.cycles + to_sample)
    }

    #[inline(never)]
    fn run_pending_full(&mut self) {
        self.sync_sound();
        let n = std::mem::take(&mut self.pending);
        if n > 0 {
            self.advance(n);
        }
        self.fast_until = self.work_out_fast_until();
    }

    /// Runs the rest of the machine for `n` cycles. It stops at every point something happens
    /// at its own cycle — a timer overflow, the link port's transfer ending, a scanline's edge —
    /// so a register read taken at that moment sees the count the console would show.
    fn advance(&mut self, n: u32) {
        self.sync_sound();
        self.fast_until = 0;
        let mut left = n;
        while left > 0 {
            let boundary = if self.line_cycle < HBLANK_AT { HBLANK_AT } else { LINE };
            let mut step = left.min(boundary - self.line_cycle);
            // The next timer overflow (remembered between accesses) or link transfer's end.
            let timer_at = self.next_timer_at();
            let timer = (timer_at != u64::MAX).then(|| timer_at.saturating_sub(self.cycles));
            let event = match (timer, self.cycles_to_sio()) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (a, b) => a.or(b),
            };
            if let Some(d) = event {
                step = step.min(d.clamp(1, u64::from(u32::MAX)) as u32);
            }
            self.cycles += u64::from(step);
            // Only an overflow that is due now has anything to run.
            if timer_at <= self.cycles {
                self.run_timers();
            }
            self.line_cycle += step;
            left -= step;
            if self.line_cycle == HBLANK_AT {
                self.hblank();
            } else if self.line_cycle == LINE {
                self.line_cycle = 0;
                self.next_line();
            }
            self.sio_tick();
        }
        self.sound(n);
    }

    /// The background enables as they stand after a state load: the live DISPCNT, with no
    /// change pending and no span open. (A state made mid-line re-renders the line whole.)
    pub fn sync_bg_bits(&mut self) {
        self.bg_latch = [self.io16(0) & 0xF00; 3];
        self.bg_latched = self.line_abs;
        self.span_line = -1;
        self.span_x = 0;
        self.oam_snap.clear();
    }

    /// Takes the background enables into the latches for every line begun since the last time.
    /// Each line reads DISPCNT's bits once, shortly before its first dot, and a background is
    /// drawn from what was read two lines earlier: one switched on takes that long to appear.
    fn latch_bg(&mut self) {
        let upto = if self.line_cycle >= BG_LATCH_AT { self.line_abs } else { self.line_abs.saturating_sub(1) };
        let bits = self.io16(0) & 0xF00;
        for _ in 0..upto.saturating_sub(self.bg_latched).min(3) {
            self.bg_latch = [bits, self.bg_latch[0], self.bg_latch[1]];
        }
        self.bg_latched = self.bg_latched.max(upto);
    }

    /// The backgrounds that show at this moment: the latched ones that DISPCNT still has on, so
    /// one switched off goes at once, and one switched back on within two lines comes back.
    fn bg_showing(&mut self) -> u16 {
        self.latch_bg();
        self.bg_latch[2] & self.io16(0)
    }

    /// Renders the dots of the current line up to the dot the machine has reached, with the
    /// state as it stands before the write that called this. Only during HDraw of a visible
    /// line; a write in HBlank or VBlank finds the line already drawn (or not drawn at all).
    /// The objects come from the snapshot taken at the previous line's HBlank, and the
    /// background enables are the delayed ones — so the span shows the picture as it was,
    /// not as the write is about to make it.
    fn flush_span(&mut self) {
        if self.line >= 160 || self.line_cycle >= HBLANK_AT || self.ppu.no_render {
            return;
        }
        if self.span_line != self.line as i32 {
            self.span_line = self.line as i32;
            self.span_x = 0;
        }
        let x = (self.line_cycle.saturating_sub(FIRST_DOT_AT) / 4).min(240);
        if x <= self.span_x {
            return;
        }
        let y = self.line as usize;
        let x0 = self.span_x as usize;
        let x1 = x as usize;
        let bg = self.bg_showing();
        let (io, vram, pal) = (&self.io, &self.vram, &self.pal);
        let oam = if self.oam_snap.is_empty() { &self.oam } else { &self.oam_snap };
        self.ppu.render_span(io, vram, pal, oam, y, x0, x1, bg);
        self.span_x = x;
    }

    fn hblank(&mut self) {
        if self.line < 160 && !self.ppu.no_render {
            // Finish the line: the spans already drawn stop where the last mid-line write
            // left off, and the rest renders with the state as it stands at HBlank.
            let y = self.line as usize;
            let x0 = if self.span_line == self.line as i32 { self.span_x as usize } else { 0 };
            if x0 < W {
                let bg = self.bg_showing();
                let (io, vram, pal) = (&self.io, &self.vram, &self.pal);
                let oam = if self.oam_snap.is_empty() { &self.oam } else { &self.oam_snap };
                        self.ppu.render_span(io, vram, pal, oam, y, x0, W, bg);
            }
            self.span_line = -1;
            self.span_x = 0;
            // Sprite evaluation is one line ahead: the OAM as it stands at this HBlank is
            // what the next line's sprites are drawn from. A write to OAM after this point
            // (in HBlank, or during the next line) reaches the picture a line later still.
            self.oam_snap = self.oam.clone();
        }
        // The HBlank IF flag is set at the start of HBlank only when DISPSTAT
        // bit 4 is set (same gate as VBlank bit 3, VCount bit 5). An earlier
        // P7 experiment ungated VBlank and HBlank because the suite's menu and
        // DMA tests hung without the bits set — that was a scaffold bug, not an
        // emulator bug: real libgba's irqEnable sets the DISPSTAT bits (see
        // scripts/mgba-suite-build/src/interrupt.c), and ungating regressed
        // Alyosha's Halt_DMA_IRQ_Read_OAM. The gates stay.
        if self.io16(4) & 0x10 != 0 {
            self.request_irq_at(IRQ_HBLANK, self.cycles + 1);
        }
        if self.line < 160 {
            self.trigger_dma(2);
        }
    }

    fn next_line(&mut self) {
        self.sio_line();
        self.line += 1;
        self.line_abs += 1;
        if self.line == 228 {
            self.line = 0;
            // The start of a frame, by which time a game has done its once-a-frame sound work:
            // the music engine's own notes are at their freshest here.
            if self.mp2k.on {
                self.mp2k_sync();
            }
        }
        let stat = self.io16(4);
        if self.line == 160 {
            self.frame_ready = true;
            self.ppu.reload_affine(&self.io, true);
            if stat & 0x08 != 0 {
                self.request_irq_at(IRQ_VBLANK, self.cycles + 1);
            }
            self.trigger_dma(1);
        }
        if self.line == u32::from(self.io[5]) && stat & 0x20 != 0 {
            self.request_irq_at(IRQ_VCOUNT, self.cycles + 2);
        }
        // Video-capture DMA (DMA3 special timing) runs on lines 2-161, in a frame that found it on
        // when the last one's picture had ended, and is then switched off.
        let on = self.io16(0xDE) & 0xB000 == 0xB000 && self.dma[3].active;
        match self.line {
            2..=161 if on && self.lines.capture => self.dma_ask(3, self.cycles + 5),
            162 if on && self.lines.capture => {
                self.dma[3].active = false;
                self.tm.dma_due[3] = u64::MAX;
                let cnt = self.io16(0xDE);
                self.set_io16(0xDE, cnt & 0x7FFF);
                self.note_dma();
            }
            163 => self.lines.capture = on,
            _ => {}
        }
    }

    /// While halted: jump to the next display event (timers and sound run in step).
    pub fn halt_skip(&mut self) {
        self.run_pending();
        if self.next_dma <= self.now() {
            self.dma_run(u64::MAX);
            return;
        }
        let mut to = if self.line_cycle < HBLANK_AT { HBLANK_AT - self.line_cycle } else { LINE - self.line_cycle };
        if let Some(t) = self.cycles_to_timer_irq() {
            to = to.min(t.min(256) as u32);
        }
        // The link port's transfer ending is an event of its own: never jump past it, or the
        // interrupt it raises lands later than the console raises it.
        if let Some(d) = self.cycles_to_sio() {
            to = to.min(d.min(256) as u32);
        }
        // The processor starts again at its own cycle, and a DMA can run meanwhile.
        let next = self.wakes_at().unwrap_or(u64::MAX).min(self.next_dma);
        to = to.min((next - self.now()).min(256) as u32);
        self.pending += to.clamp(1, 256);
        self.run_pending();
    }

    pub fn keypad_irq(&mut self) {
        let cnt = self.io16(0x132);
        if cnt & 0x4000 == 0 {
            return;
        }
        let want = cnt & 0x3FF;
        let hit = if cnt & 0x8000 != 0 { self.keys & want == want } else { self.keys & want != 0 };
        if hit {
            self.request_irq(IRQ_KEYPAD);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sound_is_cut_off_where_the_console_cuts_it() {
        use SoundLimit::{Clip, Exact, Off};
        // Two recorded channels at full volume together ask for twice what ten bits hold.
        assert_eq!((Clip.apply(32512, 0x200), Clip.apply(-32768, 0x200)), (511 * 32, -512 * 32));
        assert_eq!((Off.apply(32512, 0x200), Off.apply(40000, 0x200)), (32512, 32767));
        // The level it sits on moves what is left on either side.
        assert_eq!((Clip.apply(9000, 0x300), Clip.apply(-9000, 0x300)), (255 * 32, -9000));
        // Steps of two at nine bits, of sixteen at six.
        assert_eq!((Exact.apply(100, 0x200), Exact.apply(100, 0xC200)), (64, 0));
        assert_eq!((Exact.apply(0, 0x200), Exact.apply(-1, 0xC200)), (0, -512));
    }

    #[test]
    fn game_boy_player_handshake_sets_the_motor() {
        let mut bus = Bus::new(vec![0u8; 0x200]);
        bus.gbp = true;
        bus.write32(0x0400_0120, 0);
        bus.write16(0x0400_0128, 0x5080);
        assert_eq!(bus.read32(0x0400_0120), 0x0000_494E, "first word from the Player");
        assert_eq!(bus.read16(0x0400_0202) & 0x80, 0x80, "serial interrupt");
        assert_eq!(bus.read16(0x0400_0128) & 0x80, 0, "the transfer finishes");
        bus.write32(0x0400_0120, 0x4000_0026);
        bus.write16(0x0400_0128, 0x5080);
        assert!(bus.gbp_motor);
        bus.write32(0x0400_0120, 0x4000_0004);
        bus.write16(0x0400_0128, 0x5080);
        assert!(!bus.gbp_motor);
    }
}
