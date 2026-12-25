//! The Master System's memory map and I/O ports, as the Z80 sees them.
//!
//! Memory: the cartridge in the bottom 48 KiB through the Sega mapper (the first KiB never moves,
//! then three 16 KiB slots whose banks are set by writing $FFFD, $FFFE and $FFFF, and $FFFC to put
//! cartridge RAM in the third slot), and 8 KiB of work RAM at $C000, seen again at $E000. Writes
//! to the four mapper registers land in work RAM too.
//!
//! Ports, decoded only by address lines 7, 6 and 0 as on a Master System: $3E memory control and
//! $3F the pads' output pins (writes); $7E and $7F the V and H counters (reads) and the sound chip
//! (writes); $BE and $BF the picture chip's data and control ports; $DC and $DD the two pads
//! (reads). Writes to $FC and $FD are the SDSC debug console, which nothing on a real console
//! answers and test programs print to.
//!
//! From SMS Power's "Sega Mapper", "Port $3E: Memory control" and "I/O port map" pages.

use serde::{Deserialize, Serialize};

use crate::cheats::Cheats;
use crate::eeprom::{self, Eeprom};
use crate::fm::Fm;
use crate::peripherals::{self, Device, Port};
use crate::psg::Psg;
use crate::vdp::Vdp;
use crate::z80;

/// How the cartridge banks its ROM (SMS Power, "Mappers").
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mapper {
    /// Sega's own: $FFFC-$FFFF, the first KiB fixed.
    #[default]
    Sega,
    /// Codemasters': a write to $0000, $4000 or $8000 picks that slot's bank, nothing fixed, and
    /// 8 KiB of RAM at $A000 when bit 7 of the $4000 bank is set (Ernie Els Golf).
    Codemasters,
    /// The Korean one: a write to $A000 picks the third slot's bank; the first two stay.
    Korean,
    /// Korean ports of MSX games: the first 16 KiB fixed, four 8 KiB slots from $4000 picked by
    /// writes to $0000-$0003 ($0002 the slot at $4000, $0003 $6000, $0000 $8000, $0001 $A000).
    Msx,
    /// Nemesis: the MSX one, with the last 8 KiB of the cartridge always at $0000.
    Nemesis,
    /// Janggun-ui Adeul: four 8 KiB slots from $4000 picked by writes to $4000, $6000, $8000 and
    /// $A000, or two at a time by $FFFE and $FFFF, whose bit 6 also reverses the bits of every
    /// byte read from them.
    Janggun,
    /// Sega's banking with a 93C46 save chip at $8000 in place of cartridge RAM, switched in by
    /// bit 3 of $FFFC (the Game Gear's baseball games).
    Eeprom,
    /// No banking at all: the first 48 KiB, as it is.
    Flat,
    /// Hi-Com's collections: $FFFF picks 32 KiB for the bottom, the first 16 KiB stay at $8000.
    HiCom,
    /// HES's 4 PAK All Action: $3FFE, $7FFF and $BFFF pick the slots, the first also moving the
    /// third within the cartridge's four games.
    FourPak,
    /// A Korean 188-game collection: a write to $2000-$3FFF picks 32 KiB for $4000, upside down.
    Korean188,
    /// SG-1000 cartridges with RAM of their own: 8 KiB at $2000 and 1 KiB in place of the
    /// console's (DahJee's type A), or 8 KiB in place of the console's (type B).
    DahjeeA,
    DahjeeB,
    /// 8 KiB of RAM at $8000 (The Castle), or 2 KiB seen four times (Othello).
    CartRam8,
    CartRam2,
}

impl Mapper {
    /// The three slots' banks as the cartridge starts.
    pub fn first_banks(self) -> [u8; 3] {
        match self {
            Mapper::Codemasters | Mapper::HiCom => [0, 1, 0],
            Mapper::FourPak => [0, 0, 0],
            _ => [0, 1, 2],
        }
    }

    /// Codemasters cartridges carry their own header at $7FE0, whose checksum at $7FE6 and its
    /// complement at $7FE8 add up to $10000 (the way Gearsystem and Genesis Plus GX tell them).
    ///
    /// The unusual ones come from a list by their contents (cart_list.rs).
    pub fn detect(rom: &[u8]) -> Mapper {
        if let Some(known) = crate::cart_list::find(rom) {
            return known.mapper;
        }
        let word = |a: usize| rom.get(a..a + 2).map_or(0u32, |b| u32::from(b[0]) | u32::from(b[1]) << 8);
        if rom.len() >= 0x8000 && word(0x7FE6) != 0 && word(0x7FE6) + word(0x7FE8) == 0x10000 {
            Mapper::Codemasters
        } else {
            Mapper::Sega
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Bus {
    #[serde(skip)]
    pub rom: Vec<u8>,
    /// The console's own start-up program, when the player has one and asked for it: a Master
    /// System's whole BIOS (through the same mapper), or the Game Gear's 1 KiB at $0000. Answers
    /// while bit 3 of port $3E is 0, until it switches itself off and starts the cartridge.
    #[serde(skip)]
    pub bios: Vec<u8>,
    pub ram: Vec<u8>,
    /// Cartridge RAM (two 16 KiB banks at most), and whether the game has used it.
    pub cart_ram: Vec<u8>,
    pub cart_ram_used: bool,
    /// The mapper's registers: $FFFC (RAM control) and the banks of the three slots.
    pub ram_ctrl: u8,
    pub banks: [u8; 3],
    #[serde(default)]
    pub mapper: Mapper,
    /// The 8 KiB mappers' four slots from $4000, and which read reversed (Janggun).
    #[serde(default = "natural8")]
    pub banks8: [u8; 4],
    #[serde(default)]
    pub reversed8: [bool; 4],
    /// The save chip of an `Eeprom` cartridge; its memory is the start of `cart_ram`. Like the
    /// other fields marked "carried beside", saved after the rest of the state (sms.rs).
    #[serde(skip)]
    pub eeprom: Eeprom,
    /// `FourPak`'s $3FFE and $BFFF as written, `Korean188`'s one register: carried beside.
    #[serde(skip)]
    pub pak: [u8; 2],
    /// The sound made so far in the line now running, and up to which of its cycles: the sound
    /// chips are run up to each write, so a change lands where the game made it.
    #[serde(skip)]
    pub sound: Vec<i16>,
    #[serde(skip)]
    pub sound_to: u32,
    #[serde(skip)]
    pub sound_rate: u32,
    /// Port $3E. Bit 6 off: the cartridge answers; bit 4 off: work RAM answers.
    pub mem_ctrl: u8,
    pub vdp: Vdp,
    pub psg: Psg,
    /// The YM2413 FM chip of a Japanese Master System (or a Mark III's FM Sound Unit), when there
    /// is one: ports $F0 (register), $F1 (data) and $F2 (the audio control port).
    #[serde(default)]
    pub has_fm: bool,
    #[serde(default)]
    pub fm: Fm,
    /// Port $F2 as last written: bit 0 the FM chip on, bit 1 together with it says whether the
    /// other chip still plays (SMS Power, "Audio Control Port").
    #[serde(default)]
    pub audio_ctrl: u8,
    /// The SegaScope 3-D glasses: the last bit written to $FFF8-$FFFB (1 the left eye's
    /// picture, 0 the right's), and whether the game has written there at all (SMS Power,
    /// "3D Glasses").
    #[serde(default)]
    pub glasses_left: bool,
    #[serde(default)]
    pub glasses_used: bool,
    /// The pads, as their ports read (a bit is 0 while its button is held): $DC and $DD.
    pub pad_dc: u8,
    pub pad_dd: u8,
    /// What is plugged into the two controller ports besides a pad (peripherals.rs).
    #[serde(default)]
    pub ports: [Port; 2],
    /// CPU cycles since power-on at the start of the line now running, for the devices' timing.
    #[serde(default)]
    pub clock: u64,
    /// The Game Gear's link port (link.rs).
    #[serde(default)]
    pub ext: crate::link::Ext,
    /// Port $3F, the pads' output pins (for the region check and the light phaser).
    pub io_ctrl: u8,
    /// A Game Gear: its own ports $00-$06 (the Start button, the region, the link port, stereo).
    #[serde(default)]
    pub gg: bool,
    /// An SG-1000: the cartridge straight in the bottom 48 KiB with no banking, 1 KiB of work RAM
    /// seen eight times over at $C000, no memory control port.
    #[serde(default)]
    pub sg: bool,
    /// An SC-3000: the SG-1000 with a keyboard, read through its 8255 at ports $DC-$DF (port C's
    /// low three bits pick one of eight rows: seven of keys, the last the two pads), 2 KiB of
    /// work RAM, and RAM at $8000-$BFFF on the cartridge for BASIC (Charles MacDonald's SC-3000H
    /// hardware notes).
    #[serde(default)]
    pub sc3000: bool,
    #[serde(default = "row7")]
    pub ppi_c: u8,
    /// The keys held, per row: bits 0-7 the ones on port A, 8-11 on port B (1 held).
    #[serde(skip)]
    pub keys: [u16; 7],
    /// The Game Gear's Start button is held.
    #[serde(skip)]
    pub gg_start: bool,
    /// The console is an export one (not Japanese), as port $00 (Game Gear) reports.
    #[serde(default = "yes")]
    pub export: bool,
    /// CPU cycles into the line at the start of the instruction now running (`Sms::run_line`).
    #[serde(skip)]
    pub line_cycle: u32,
    /// The H counter as port $7F reads it: latched when a TH pin goes from 0 to 1.
    #[serde(default)]
    pub hcount: u8,
    /// What test programs have printed to the SDSC debug console.
    #[serde(skip)]
    pub console: String,
    /// The last SDSC console command (1 asks the emulator to stop).
    #[serde(skip)]
    pub console_stop: bool,
    /// The cheat codes switched on (cheats.rs). Not part of a save state: the app sets them.
    #[serde(skip)]
    pub cheats: Cheats,
}

/// How far into an IN or OUT instruction its port access comes, in CPU cycles: the end of its
/// I/O cycle (T-state 11 of IN A,(n)). FluBBa's VDP test agrees: "Frame IRQ HCount" passes at
/// 11 and at no other value from 8 to 11.
const IO_OFFSET: u32 = 11;

fn yes() -> bool {
    true
}

fn row7() -> u8 {
    7
}

fn natural8() -> [u8; 4] {
    [2, 3, 4, 5]
}

impl Bus {
    pub fn new(rom: Vec<u8>) -> Bus {
        Bus {
            rom,
            bios: Vec::new(),
            ram: vec![0; 0x2000],
            cart_ram: vec![0; 0x8000],
            cart_ram_used: false,
            ram_ctrl: 0,
            banks: [0, 1, 2],
            mapper: Mapper::Sega,
            banks8: natural8(),
            reversed8: [false; 4],
            eeprom: Eeprom::default(),
            pak: [0; 2],
            sound: Vec::new(),
            sound_to: 0,
            sound_rate: 48_000,
            // As a Master System's start-up file leaves it for a cartridge: the cartridge and
            // work RAM on, the BIOS, card and expansion slots off.
            mem_ctrl: 0xAB,
            vdp: Vdp::default(),
            psg: Psg::default(),
            has_fm: false,
            fm: Fm::default(),
            audio_ctrl: 0,
            glasses_left: false,
            glasses_used: false,
            ports: [Port::default(), Port::default()],
            clock: 0,
            ext: crate::link::Ext::default(),
            pad_dc: 0xFF,
            pad_dd: 0xFF,
            io_ctrl: 0xFF,
            gg: false,
            line_cycle: 0,
            hcount: 0,
            sg: false,
            gg_start: false,
            sc3000: false,
            ppi_c: 7,
            keys: [0; 7],
            export: true,
            console: String::new(),
            console_stop: false,
            cheats: Cheats::default(),
        }
    }

    /// Puts a cartridge's own wiring in place, as it is when the console is switched on.
    pub fn set_mapper(&mut self, mapper: Mapper) {
        self.mapper = mapper;
        self.banks = mapper.first_banks();
        if mapper == Mapper::Eeprom {
            // A new chip is all ones; a save the player has is loaded over this.
            self.cart_ram[..eeprom::SIZE].fill(0xFF);
        }
    }

    /// Runs the sound chips up to `cycle` of the line now running (at most its end).
    pub fn sound_up_to(&mut self, cycle: u32) {
        let to = cycle.min(crate::vdp::LINE_CYCLES);
        if to <= self.sound_to {
            return;
        }
        let hz = if self.vdp.pal { crate::sms::CPU_HZ_PAL } else { crate::sms::CPU_HZ_NTSC };
        let start = self.sound.len();
        self.psg.run(to - self.sound_to, hz, self.sound_rate, &mut self.sound);
        self.fm.mix_into(self.sound_rate, &mut self.sound[start..]);
        self.sound_to = to;
    }

    /// Port $DD: the second pad's buttons, then the two TH pins. An export console reads back
    /// what port $3F drives on a TH pin set to output, which is how games tell it from a
    /// Japanese one, whose pins read as their input level (SMS Power, "Region detection").
    pub fn now(&self) -> u64 {
        self.clock + u64::from(self.line_cycle + IO_OFFSET)
    }

    /// What the console drives on port `p`'s TH pin, when it does: an export Master System with
    /// that pin set to output.
    fn th_out(&self, p: usize) -> Option<bool> {
        let (dir, level) = if p == 0 { (0x02, 0x20) } else { (0x08, 0x80) };
        (self.export && !self.sg && !self.gg && self.io_ctrl & dir == 0).then_some(self.io_ctrl & level != 0)
    }

    /// Port `p`'s six lines: the pad's, or the device's plugged in there.
    fn lines(&self, p: usize) -> u8 {
        if self.gg || self.ports[p].device == Device::Pad {
            return if p == 0 { self.pad_dc & 0x3F } else { (self.pad_dc >> 6) | (self.pad_dd & 0x0F) << 2 };
        }
        self.ports[p].lines(self.now(), self.th_out(p))
    }

    fn port_dc(&self) -> u8 {
        self.lines(0) | (self.lines(1) & 0x03) << 6
    }

    /// A Light Phaser in port `p` sees the beam: on a line near where it points, just after the
    /// beam has passed that spot, where the picture is bright. The H counter is latched then
    /// (SMS Power, "Light Phaser"), at the spot it points to.
    fn phaser_lit(&mut self, p: usize) -> bool {
        let port = &self.ports[p];
        if self.gg || port.device != Device::Phaser || !port.aim_on {
            return false;
        }
        let line = i32::from(self.vdp.line);
        let (ax, ay) = (port.aim.0 as i32, port.aim.1 as i32);
        if line >= i32::from(self.vdp.height()) || (line - ay).abs() > peripherals::PHASER_LINES {
            return false;
        }
        self.vdp.draw_up_to(self.line_cycle + IO_OFFSET);
        let h = self.vdp.h_counter(self.line_cycle + IO_OFFSET);
        let beam = 2 * i32::from(h);
        if h > 0x93 || beam < ax || beam > ax + peripherals::PHASER_WIDTH {
            return false;
        }
        let at = line as usize * crate::vdp::WIDTH + ax.clamp(0, 255) as usize;
        if !self.vdp.frame.get(at).is_some_and(|c| peripherals::bright(*c)) {
            return false;
        }
        self.hcount = (ax.clamp(0, 255) / 2) as u8;
        true
    }

    fn port_dd(&mut self) -> u8 {
        let mut v = 0xF0 | self.lines(1) >> 2;
        for p in 0..2 {
            if self.phaser_lit(p) {
                v &= !(0x40 << p);
            }
        }
        if self.export && !self.sg {
            if self.io_ctrl & 0x02 == 0 {
                v = (v & !0x40) | (self.io_ctrl & 0x20) << 1;
            }
            if self.io_ctrl & 0x08 == 0 {
                v = (v & !0x80) | (self.io_ctrl & 0x80);
            }
        }
        v
    }

    /// Makes this an SG-1000.
    pub fn set_sg1000(&mut self) {
        self.sg = true;
        self.vdp.tms = true;
    }

    /// Makes this an SC-3000 (an SG-1000 with its keyboard).
    pub fn set_sc3000(&mut self) {
        self.set_sg1000();
        self.sc3000 = true;
    }

    /// The SC-3000's 8255: port A ($DC), port B ($DD), port C ($DE, as last written); the
    /// control register reads $FF.
    fn ppi_read(&self, a: u8) -> u8 {
        let row = usize::from(self.ppi_c & 7);
        match a {
            0 if row == 7 => self.pad_dc,
            0 => !(self.keys[row] as u8),
            // Port B: the printer's BUSY and FAULT high, the cassette input low, /CONT high.
            1 if row == 7 => 0x70 | (self.pad_dd & 0x0F),
            1 => 0x70 | (!(self.keys[row] >> 8) as u8 & 0x0F),
            2 => self.ppi_c,
            _ => 0xFF,
        }
    }

    /// Makes this a Game Gear.
    pub fn set_game_gear(&mut self) {
        self.gg = true;
        self.vdp.set_game_gear();
    }

    /// An SG-1000's 1 KiB of work RAM, or the 8 KiB DahJee's type B cartridge puts in its place.
    fn sg_ram_mask(&self) -> u16 {
        if self.mapper == Mapper::DahjeeB { 0x1FFF } else { 0x3FF }
    }

    fn rom_at(&self, bank: u8, offset: u16) -> u8 {
        if self.rom.is_empty() {
            return 0xFF;
        }
        let banks = self.rom.len().div_ceil(0x4000).max(1);
        let a = (usize::from(bank) % banks) * 0x4000 + usize::from(offset);
        self.rom.get(a).copied().unwrap_or(0xFF)
    }

    /// What the console reads below $C000: its own start-up program while that is switched in,
    /// nothing with the cartridge slot switched off, else the cartridge, through any Game Genie
    /// codes (the device sits on the cartridge, so it sees only what the cartridge answers).
    fn cart_read(&self, addr: u16) -> u8 {
        if !self.sg {
            if let Some(v) = self.bios_read(addr) {
                return v;
            }
            if self.mem_ctrl & 0x40 != 0 {
                return 0xFF;
            }
        }
        let v = self.cartridge(addr);
        if self.cheats.genie.is_empty() {
            v
        } else {
            self.cheats.read(addr, v)
        }
    }

    /// The start-up program's byte at `addr`, while it is switched in and answers there.
    fn bios_read(&self, addr: u16) -> Option<u8> {
        if self.bios.is_empty() || self.mem_ctrl & 0x08 != 0 {
            return None;
        }
        if self.gg {
            return (addr < 0x400).then(|| self.bios.get(usize::from(addr)).copied().unwrap_or(0xFF));
        }
        let banks = self.bios.len().div_ceil(0x4000).max(1);
        let at = |bank: u8, off: u16| (usize::from(bank) % banks) * 0x4000 + usize::from(off);
        let a = match addr {
            0x0000..=0x03FF => usize::from(addr),
            0x0000..=0x3FFF => at(self.banks[0], addr),
            0x4000..=0x7FFF => at(self.banks[1], addr - 0x4000),
            _ => at(self.banks[2], addr - 0x8000),
        };
        Some(self.bios.get(a % self.bios.len()).copied().unwrap_or(0xFF))
    }

    /// The cartridge's own byte at `addr` (below $C000), through its mapper.
    fn cartridge(&self, addr: u16) -> u8 {
        match (self.mapper, addr) {
            (Mapper::DahjeeA, 0x2000..=0x3FFF) => return self.cart_ram[usize::from(addr & 0x1FFF)],
            (Mapper::CartRam8, 0x8000..=0x9FFF) => return self.cart_ram[usize::from(addr & 0x1FFF)],
            (Mapper::CartRam2, 0x8000..=0x9FFF) => return self.cart_ram[usize::from(addr & 0x7FF)],
            (Mapper::Eeprom, 0x8000) if self.eeprom.on => return self.eeprom.read(),
            _ => {}
        }
        if self.sg || self.mapper == Mapper::Flat {
            return self.rom.get(usize::from(addr)).copied().unwrap_or(0xFF);
        }
        if self.mapper == Mapper::Korean188 && addr >= 0x4000 {
            let at = usize::from(self.pak[0] ^ 0x1F) * 0x2000 + usize::from(addr - 0x4000);
            return self.rom.get(at % self.rom.len().max(1)).copied().unwrap_or(0xFF);
        }
        if self.mapper == Mapper::Codemasters && (0xA000..0xC000).contains(&addr) && self.banks[1] & 0x80 != 0 {
            return self.cart_ram[usize::from(addr - 0xA000)];
        }
        if matches!(self.mapper, Mapper::Msx | Mapper::Nemesis | Mapper::Janggun) {
            let banks = (self.rom.len() / 0x2000).max(1);
            let rom8 = |bank: usize, off: u16| self.rom.get((bank % banks) * 0x2000 + usize::from(off)).copied().unwrap_or(0xFF);
            return match addr {
                0x0000..=0x1FFF if self.mapper == Mapper::Nemesis => rom8(banks - 1, addr),
                0x0000..=0x3FFF => self.rom.get(usize::from(addr)).copied().unwrap_or(0xFF),
                _ => {
                    let slot = usize::from((addr - 0x4000) >> 13);
                    let v = rom8(usize::from(self.banks8[slot]), addr & 0x1FFF);
                    if self.reversed8[slot] { v.reverse_bits() } else { v }
                }
            };
        }
        match addr {
            0x0000..=0x03FF if matches!(self.mapper, Mapper::Sega | Mapper::Eeprom) => self.rom.get(usize::from(addr)).copied().unwrap_or(0xFF),
            0x0000..=0x3FFF => self.rom_at(self.banks[0], addr),
            0x4000..=0x7FFF => self.rom_at(self.banks[1], addr - 0x4000),
            _ if self.ram_ctrl & 0x08 != 0 && self.mapper == Mapper::Sega => {
                let bank = usize::from(self.ram_ctrl >> 2 & 1) * 0x4000;
                self.cart_ram[bank + usize::from(addr - 0x8000)]
            }
            _ => self.rom_at(self.banks[2], addr - 0x8000),
        }
    }
}

impl z80::Bus for Bus {
    fn read(&mut self, addr: u16) -> u8 {
        if self.sc3000 && addr >= 0x8000 && !(addr < 0xC000 && self.rom.len() > 0x8000) {
            // 2 KiB of work RAM at $C000, and the cartridge's 16 KiB at $8000 (kept with the save),
            // which is the cartridge answering, so a Game Genie code sees it.
            if addr >= 0xC000 {
                return self.ram[usize::from(addr & 0x7FF)];
            }
            let v = self.cart_ram[usize::from(addr & 0x3FFF)];
            return if self.cheats.genie.is_empty() { v } else { self.cheats.read(addr, v) };
        }
        if self.sg && addr >= 0xC000 {
            return self.ram[usize::from(addr & self.sg_ram_mask())];
        }
        if addr >= 0xC000 {
            if self.mem_ctrl & 0x10 != 0 {
                return 0xFF;
            }
            return self.ram[usize::from(addr & 0x1FFF)];
        }
        self.cart_read(addr)
    }

    fn write(&mut self, addr: u16, v: u8) {
        if (0xFFF8..=0xFFFB).contains(&addr) && !self.sg && !self.gg {
            // Seen by the glasses' adaptor on the card slot's buses; the work RAM under it takes
            // the write too, below.
            self.glasses_left = v & 1 != 0;
            self.glasses_used = true;
        }
        if self.sc3000 && addr >= 0x8000 && !(addr < 0xC000 && self.rom.len() > 0x8000) {
            if addr >= 0xC000 {
                self.ram[usize::from(addr & 0x7FF)] = v;
            } else {
                self.cart_ram[usize::from(addr & 0x3FFF)] = v;
                self.cart_ram_used = true;
            }
            return;
        }
        if self.sg {
            if addr >= 0xC000 {
                let at = addr & self.sg_ram_mask();
                self.ram[usize::from(at)] = v;
                return;
            }
            let at = match (self.mapper, addr) {
                (Mapper::DahjeeA, 0x2000..=0x3FFF) | (Mapper::CartRam8, 0x8000..=0x9FFF) => addr & 0x1FFF,
                (Mapper::CartRam2, 0x8000..=0x9FFF) => addr & 0x7FF,
                _ => return,
            };
            self.cart_ram[usize::from(at)] = v;
            return;
        }
        match (self.mapper, addr) {
            (Mapper::Codemasters, 0xA000..=0xBFFF) if self.banks[1] & 0x80 != 0 => {
                self.cart_ram[usize::from(addr - 0xA000)] = v;
                self.cart_ram_used = true;
                return;
            }
            (Mapper::Codemasters, 0x0000 | 0x4000 | 0x8000) => {
                self.banks[usize::from(addr >> 14)] = v;
                return;
            }
            (Mapper::Korean, 0xA000) => {
                self.banks[2] = v;
                return;
            }
            (Mapper::Msx | Mapper::Nemesis, 0x0000..=0x0003) => {
                self.banks8[[2, 3, 0, 1][usize::from(addr)]] = v;
                return;
            }
            (Mapper::Janggun, 0x4000 | 0x6000 | 0x8000 | 0xA000) => {
                self.banks8[usize::from((addr - 0x4000) >> 13)] = v & 0x3F;
                return;
            }
            (Mapper::Janggun, 0xFFFE | 0xFFFF) => {
                let first = if addr == 0xFFFE { 0 } else { 2 };
                let bank = (v & 0x3F) * 2;
                self.banks8[first] = bank;
                self.banks8[first + 1] = bank + 1;
                self.reversed8[first] = v & 0x40 != 0;
                self.reversed8[first + 1] = v & 0x40 != 0;
                if self.mem_ctrl & 0x10 == 0 {
                    self.ram[usize::from(addr & 0x1FFF)] = v;
                }
                return;
            }
            (Mapper::Eeprom, 0x8000) => {
                if self.eeprom.on && self.eeprom.write(v, &mut self.cart_ram) {
                    self.cart_ram_used = true;
                }
                return;
            }
            (Mapper::Eeprom, 0xFFFC) => {
                self.eeprom.control(v);
                if self.mem_ctrl & 0x10 == 0 {
                    self.ram[usize::from(addr & 0x1FFF)] = v;
                }
                return;
            }
            (Mapper::HiCom, 0xFFFF) => {
                self.banks[0] = v << 1;
                self.banks[1] = v << 1 | 1;
                if self.mem_ctrl & 0x10 == 0 {
                    self.ram[usize::from(addr & 0x1FFF)] = v;
                }
                return;
            }
            (Mapper::FourPak, 0x3FFE | 0x7FFF | 0xBFFF) => {
                match addr {
                    0x3FFE => {
                        self.pak[0] = v;
                        self.banks[0] = v;
                    }
                    0x7FFF => self.banks[1] = v,
                    _ => self.pak[1] = v,
                }
                self.banks[2] = (self.pak[0] & 0x30).wrapping_add(self.pak[1]);
                return;
            }
            (Mapper::Korean188, 0x2000..=0x3FFF) => {
                self.pak[0] = v;
                return;
            }
            // The rest have none of Sega's registers.
            (mapper, 0xFFFC..=0xFFFF) if !matches!(mapper, Mapper::Sega | Mapper::Eeprom) => {
                if self.mem_ctrl & 0x10 == 0 {
                    self.ram[usize::from(addr & 0x1FFF)] = v;
                }
                return;
            }
            _ => {}
        }
        match addr {
            0x8000..=0xBFFF if self.ram_ctrl & 0x08 != 0 => {
                let bank = usize::from(self.ram_ctrl >> 2 & 1) * 0x4000;
                self.cart_ram[bank + usize::from(addr - 0x8000)] = v;
                self.cart_ram_used = true;
            }
            0xC000..=0xFFFF => {
                if self.mem_ctrl & 0x10 == 0 {
                    self.ram[usize::from(addr & 0x1FFF)] = v;
                }
                match addr {
                    0xFFFC => self.ram_ctrl = v,
                    0xFFFD..=0xFFFF => self.banks[usize::from(addr - 0xFFFD)] = v,
                    _ => {}
                }
            }
            _ => {}
        }
    }

    /// The console takes an interrupt: a Pro Action Replay steps in here and writes its codes
    /// (cheats.rs). Nothing on these consoles answers the acknowledge itself (they run in mode 1).
    fn int_ack(&mut self) -> u8 {
        for i in 0..self.cheats.writes.len() {
            let (addr, v) = self.cheats.writes[i];
            self.write(addr, v);
        }
        0xFF
    }

    fn input(&mut self, port: u16) -> u8 {
        let p = port as u8;
        if self.gg && p < 7 {
            return match p {
                0 => u8::from(!self.gg_start) << 7 | u8::from(self.export) << 6,
                1..=5 => {
                    let now = self.now();
                    self.ext.read(p, now)
                }
                6 => self.psg.stereo,
                _ => 0xFF,
            };
        }
        if self.has_fm && p == 0xF2 {
            // What was last written in the bottom two bits, which is how games find the chip
            // (they write and read back seven times). The top three bits are a counter clocked
            // by the picture's sync; this gives the line count's matching bits. Answered whether
            // or not the game has switched the pads off first, as every game seen does.
            let n = u32::from(self.vdp.line);
            let c = ((n >> 11 & 1) << 7 | (n >> 7 & 1) << 6 | (n >> 3 & 1) << 5) as u8;
            return c | (self.audio_ctrl & 3);
        }
        if self.sc3000 && (0xC0..=0xDF).contains(&p) {
            return self.ppi_read(p & 3);
        }
        match p & 0xC1 {
            0x00 | 0x01 => 0xFF,
            0x40 => {
                // The read comes partway through the instruction, and can already be in the
                // next line.
                if self.line_cycle + IO_OFFSET >= crate::vdp::LINE_CYCLES {
                    self.vdp.v_counter_of((self.vdp.line + 1) % self.vdp.lines())
                } else {
                    self.vdp.v_counter()
                }
            }
            0x41 => self.hcount,
            0x80 => self.vdp.read_data(),
            0x81 => self.vdp.read_status_at(self.line_cycle + IO_OFFSET),
            0xC0 => self.port_dc(),
            _ => self.port_dd(),
        }
    }

    fn output(&mut self, port: u16, v: u8) {
        let p = port as u8;
        match p {
            0xFC => {
                self.console_stop |= v == 1;
                if v == 2 {
                    self.console.clear();
                }
                return;
            }
            0xFD => {
                self.console.push(char::from(v));
                return;
            }
            _ => {}
        }
        if self.has_fm && (0xF0..=0xF2).contains(&p) {
            self.sound_up_to(self.line_cycle + IO_OFFSET);
            match p {
                0xF0 => self.fm.write_addr(v),
                0xF1 => self.fm.write_data(v),
                _ => {
                    // $00 FM off and the other chip on (the default), $01 FM only, $02 neither,
                    // $03 both: a Japanese Master System's mixing.
                    self.audio_ctrl = v & 3;
                    self.fm.enabled = v & 1 != 0;
                    self.psg.muted = (v & 1) != (v >> 1 & 1);
                }
            }
            return;
        }
        if self.gg && p < 7 {
            if p == 6 {
                self.sound_up_to(self.line_cycle + IO_OFFSET);
                self.psg.stereo = v;
            } else if (1..=5).contains(&p) {
                let now = self.now();
                self.ext.write(p, v, now);
            }
            return;
        }
        if self.sc3000 && (0xC0..=0xDF).contains(&p) {
            // Port C picks the keyboard row; a control write with bit 7 clear sets one of its bits.
            match p & 3 {
                2 => self.ppi_c = v,
                3 if v & 0x80 == 0 => {
                    let bit = (v >> 1) & 7;
                    self.ppi_c = (self.ppi_c & !(1 << bit)) | (v & 1) << bit;
                }
                _ => {}
            }
            return;
        }
        match p & 0xC1 {
            0x00 if !self.sg => self.mem_ctrl = v,
            0x01 => {
                // A TH pin going from 0 to 1 latches the H counter: an output driven high, or one
                // switched to input, which nothing plugged in pulls high.
                let th = |c: u8| (c & 0x02 != 0 || c & 0x20 != 0, c & 0x08 != 0 || c & 0x80 != 0);
                let (a0, b0) = th(self.io_ctrl);
                let (a1, b1) = th(v);
                if (!a0 && a1) || (!b0 && b1) {
                    self.hcount = self.vdp.h_counter(self.line_cycle + IO_OFFSET);
                }
                self.io_ctrl = v;
                // A Sports Pad steps through its nibbles as the console drives TH.
                let t = self.now();
                for p in 0..2 {
                    if let Some(level) = self.th_out(p) {
                        self.ports[p].th_driven(level, t);
                    }
                }
            }
            0x40 | 0x41 => {
                self.sound_up_to(self.line_cycle + IO_OFFSET);
                self.psg.write(v);
            }
            0x80 => {
                self.vdp.draw_up_to(self.line_cycle + IO_OFFSET);
                self.vdp.write_data(v);
            }
            0x81 => {
                self.vdp.draw_up_to(self.line_cycle + IO_OFFSET);
                self.vdp.write_control(v);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::z80::Bus as _;

    fn rom(banks: usize) -> Vec<u8> {
        (0..banks * 0x4000).map(|a| (a / 0x4000) as u8).collect()
    }

    #[test]
    fn the_sega_mapper_pages_the_three_slots_and_the_first_kib_stays() {
        let mut b = Bus::new(rom(8));
        b.write(0xFFFD, 5);
        b.write(0xFFFE, 6);
        b.write(0xFFFF, 7);
        assert_eq!((b.read(0x0100), b.read(0x0400), b.read(0x4000), b.read(0x8000)), (0, 5, 6, 7));
        assert_eq!(b.read(0xDFFF), 7, "the register write lands in work RAM too");
        b.write(0xFFFF, 9);
        assert_eq!(b.read(0x8000), 1, "banks past the end wrap");
    }

    #[test]
    fn a_game_genie_code_changes_the_address_the_console_reads_and_nothing_else() {
        let mut b = Bus::new(rom(8));
        // $8005 = byte EE: the sixth digit is 8 xor F = 7.
        b.cheats = Cheats::from_codes(["EE0-057"]);
        b.write(0xFFFE, 3);
        b.write(0xFFFF, 3);
        assert_eq!(b.read(0x8005), 0xEE);
        assert_eq!(b.read(0x4005), 3, "the same bank in another slot is left alone");
        assert_eq!(b.read(0x8006), 3);
        // With a compare byte of 2 (digits E and 2: $E2 rotated right by two is $B8, xor BA $02):
        // only while bank 2 is paged in there.
        b.cheats = Cheats::from_codes(["EE0-057-E02"]);
        assert_eq!(crate::cheats::parse("EE0-057-E02").map(|c| matches!(c, crate::cheats::Code::Genie(g) if g.compare == Some(2))), Some(true));
        assert_eq!(b.read(0x8005), 3);
        b.write(0xFFFF, 2);
        assert_eq!(b.read(0x8005), 0xEE);
        // The console's own memory isn't on the cartridge: a code for work RAM does nothing.
        b.cheats = Cheats::from_codes(["EE0-003"]); // $C000
        b.write(0xC000, 0x42);
        assert_eq!(b.read(0xC000), 0x42);
        // Nor does one for the start-up program while it answers.
        let mut b = Bus::new(rom(8));
        b.bios = vec![0x5A; 0x2000];
        b.mem_ctrl = 0xE3; // the BIOS in, the cartridge out
        b.cheats = Cheats::from_codes(["EE0-05F"]); // $0005
        assert_eq!(b.read(0x0005), 0x5A);
        b.mem_ctrl = 0xAB;
        assert_eq!(b.read(0x0005), 0xEE, "the cartridge's own byte is changed");
    }

    #[test]
    fn a_pro_action_replay_code_is_written_when_the_console_takes_an_interrupt() {
        let mut b = Bus::new(rom(4));
        b.cheats = Cheats::from_codes(["00C1-2399", "C124:01"]);
        b.write(0xC123, 0x10);
        assert_eq!(b.read(0xC123), 0x10, "nothing until an interrupt");
        b.int_ack();
        assert_eq!((b.read(0xC123), b.read(0xC124)), (0x99, 0x01));
    }

    #[test]
    fn cartridge_ram_comes_in_over_the_third_slot() {
        let mut b = Bus::new(rom(4));
        b.write(0xFFFC, 0x08);
        b.write(0x8000, 0x42);
        assert_eq!(b.read(0x8000), 0x42);
        b.write(0xFFFC, 0x0C);
        assert_eq!(b.read(0x8000), 0, "the second bank");
        b.write(0xFFFC, 0);
        assert_eq!(b.read(0x8000), 2);
        assert!(b.cart_ram_used);
    }

    #[test]
    fn codemasters_cartridges_bank_all_three_slots_from_their_own_addresses() {
        let mut r = rom(8);
        r[0x7FE6..0x7FEA].copy_from_slice(&[0x34, 0x12, 0xCC, 0xED]); // $1234 + $EDCC = $10000
        assert_eq!(Mapper::detect(&r), Mapper::Codemasters);
        assert_eq!(Mapper::detect(&rom(8)), Mapper::Sega);
        let mut b = Bus::new(r);
        b.mapper = Mapper::Codemasters;
        b.write(0x0000, 3);
        b.write(0x4000, 4);
        b.write(0x8000, 5);
        assert_eq!((b.read(0x0000), b.read(0x4000), b.read(0x8000)), (3, 4, 5), "nothing fixed");
        b.write(0xFFFF, 7);
        assert_eq!(b.read(0x8000), 5, "Sega's registers do nothing here");
        b.write(0x4000, 0x84);
        b.write(0xA000, 0x99);
        assert_eq!(b.read(0xA000), 0x99, "its RAM");
    }

    #[test]
    fn the_korean_mapper_banks_only_the_third_slot() {
        let mut b = Bus::new(rom(8));
        b.mapper = Mapper::Korean;
        b.write(0xA000, 6);
        assert_eq!((b.read(0x0400), b.read(0x4000), b.read(0x8000)), (0, 1, 6));
    }

    #[test]
    fn an_sg_1000_has_no_banking_and_one_kib_of_ram() {
        let mut b = Bus::new(rom(3));
        b.set_sg1000();
        b.write(0xFFFF, 0);
        assert_eq!(b.read(0x8000), 2, "no mapper");
        b.write(0xC000, 0x55);
        assert_eq!((b.read(0xC400), b.read(0xFC00)), (0x55, 0x55));
    }

    #[test]
    fn an_export_console_reads_back_its_th_pins_and_a_japanese_one_does_not() {
        let mut b = Bus::new(rom(2));
        b.output(0x3F, 0x55); // both TH pins outputs, driven low
        assert_eq!(b.input(0xDD) & 0xC0, 0x00);
        b.output(0x3F, 0xF5); // driven high
        assert_eq!(b.input(0xDD) & 0xC0, 0xC0);
        b.export = false;
        b.output(0x3F, 0x55);
        assert_eq!(b.input(0xDD) & 0xC0, 0xC0, "a Japanese console reads its inputs");
    }

    #[test]
    fn switching_the_cartridge_off_leaves_nothing_there() {
        let mut b = Bus::new(rom(4));
        b.output(0x3E, 0x6B);
        assert_eq!(b.read(0x4000), 0xFF);
        b.output(0x3E, 0xAB);
        assert_eq!(b.read(0x4000), 1);
    }

    #[test]
    fn a_japanese_master_system_answers_the_fm_detection_and_mixes_as_told() {
        let mut b = Bus::new(vec![0; 0x8000]);
        b.output(0xF2, 1);
        assert_ne!(b.input(0xF2) & 7, 1, "no FM chip: nothing to read back");
        b.has_fm = true;
        // SMS Power's detection: write bit 0, read the bottom three bits back, seven times.
        for v in [1u8, 0, 1, 0, 1, 0, 1] {
            b.output(0xF2, v);
            assert_eq!(b.input(0xF2) & 7, v);
        }
        b.output(0xF2, 1);
        assert!(b.fm.enabled && b.psg.muted, "$01: FM only");
        b.output(0xF2, 3);
        assert!(b.fm.enabled && !b.psg.muted, "$03: both");
        b.output(0xF2, 2);
        assert!(!b.fm.enabled && b.psg.muted, "$02: neither");
        b.output(0xF2, 0);
        assert!(!b.fm.enabled && !b.psg.muted, "$00: the other chip only");
        // $F0/$F1 reach the chip, not the picture chip or the sound chip next door.
        b.output(0xF0, 0x30);
        b.output(0xF1, 0x40);
        assert_eq!(b.psg.att, [15; 4]);
    }

    #[test]
    fn the_3d_glasses_follow_the_low_bit_written_at_fff8_and_ram_keeps_it() {
        let mut b = Bus::new(vec![0; 0x8000]);
        assert!(!b.glasses_used);
        b.write(0xFFF8, 1);
        assert!(b.glasses_used && b.glasses_left);
        b.write(0xFFFB, 0);
        assert!(!b.glasses_left, "the bottom two address bits are not looked at");
        b.write(0xFFF9, 0x55);
        assert_eq!(b.read(0xFFF9), 0x55, "work RAM underneath takes the write");
    }

    #[test]
    fn the_8k_mappers_pick_their_banks_and_janggun_reverses_bits() {
        // A 128 KiB cartridge whose every 8 KiB bank starts with its own number.
        let mut rom = vec![0u8; 0x20000];
        for b in 0..16 {
            rom[b * 0x2000] = b as u8;
            rom[b * 0x2000 + 1] = 0x01;
        }
        let mut b = Bus::new(rom.clone());
        b.mapper = Mapper::Msx;
        b.write(0x0002, 7);
        b.write(0x0001, 9);
        assert_eq!((b.read(0x4000), b.read(0xA000), b.read(0x0000)), (7, 9, 0));
        b.mapper = Mapper::Nemesis;
        assert_eq!(b.read(0x0000), 15, "Nemesis: the last 8 KiB at the bottom");
        let mut j = Bus::new(rom);
        j.mapper = Mapper::Janggun;
        j.write(0x6000, 5);
        assert_eq!(j.read(0x6000), 5);
        j.write(0xFFFF, 0x40 | 3);
        assert_eq!((j.read(0x8000), j.read(0xA000)), (6u8.reverse_bits(), 7u8.reverse_bits()));
        assert_eq!(j.read(0x8001), 0x80, "every byte reversed");
        assert_eq!(j.read(0xFFFF), 0x43, "and the write landed in work RAM too");
    }

    #[test]
    fn the_sc3000_keyboard_is_read_a_row_at_a_time_and_row_7_is_the_pads() {
        let mut b = Bus::new(vec![0; 0x8000]);
        b.set_sc3000();
        b.keys[2] = 1 << 1 | 1 << 8; // E and 0
        b.pad_dc = !0x01; // pad 1 up
        b.output(0xDF, 0x92);
        b.output(0xDE, 0x02);
        assert_eq!(b.input(0xDC), !0x02, "E held, the rest up");
        assert_eq!(b.input(0xDD) & 0x0F, 0x0E, "0 held");
        b.output(0xDF, 0x01); // the bit-set form: port C bit 0 on
        b.output(0xDF, 0x03);
        b.output(0xDF, 0x05);
        assert_eq!(b.input(0xDC), !0x01, "row 7: the pads");
        assert_eq!(b.input(0xDE), 0x07);
        b.write(0x8123, 0x5A);
        assert_eq!(b.read(0x8123), 0x5A, "BASIC's RAM on the cartridge");
        b.write(0xC001, 0x11);
        assert_eq!(b.read(0xC801), 0x11, "2 KiB of work RAM, seen again");
    }

    /// Cartridges whose every 16 KiB bank is full of its own number.
    fn wired(banks: usize, mapper: Mapper) -> Bus {
        let mut b = Bus::new(rom(banks));
        b.set_mapper(mapper);
        b
    }

    fn slots(b: &mut Bus) -> (u8, u8, u8) {
        (b.read(0x0000), b.read(0x4000), b.read(0x8000))
    }

    #[test]
    fn the_collections_pick_their_games_their_own_ways() {
        let mut b = wired(16, Mapper::HiCom);
        assert_eq!(slots(&mut b), (0, 1, 0));
        b.write(0xFFFF, 3);
        assert_eq!((slots(&mut b), b.read(0xFFFF)), ((6, 7, 0), 3));

        let mut b = wired(64, Mapper::FourPak);
        assert_eq!(slots(&mut b), (0, 0, 0));
        b.write(0xBFFF, 2);
        b.write(0x7FFF, 5);
        b.write(0x3FFE, 0x21);
        assert_eq!(slots(&mut b), (0x21, 5, 0x22), "the third slot moves with the first's game");
        b.write(0xFFFF, 1);
        assert_eq!(slots(&mut b).2, 0x22, "Sega's registers do nothing");

        let mut b = wired(64, Mapper::Korean188);
        b.write(0x2000, 0x1F ^ 6); // 8 KiB bank 6
        assert_eq!(slots(&mut b), (0, 3, 4));

        let mut b = wired(3, Mapper::Flat);
        b.write(0xFFFF, 0);
        assert_eq!(slots(&mut b), (0, 1, 2));
    }

    #[test]
    fn sg_1000_cartridges_with_their_own_ram() {
        let sg = |mapper| {
            let mut b = wired(3, mapper);
            b.set_sg1000();
            b
        };
        let mut b = sg(Mapper::DahjeeA);
        b.write(0x2005, 0x5A);
        b.write(0xC005, 0x66);
        assert_eq!((b.read(0x2005), b.read(0x1005), b.read(0xC405)), (0x5A, 0, 0x66));
        let mut b = sg(Mapper::DahjeeB);
        b.write(0xC005, 0x66);
        assert_eq!((b.read(0xC405), b.read(0xE005)), (0, 0x66), "8 KiB, not 1");
        let mut b = sg(Mapper::CartRam8);
        b.write(0x9005, 0x5A);
        assert_eq!((b.read(0x9005), b.read(0x8805), b.read(0xA000)), (0x5A, 0, 2));
        let mut b = sg(Mapper::CartRam2);
        b.write(0x8005, 0x5A);
        assert_eq!(b.read(0x8805), 0x5A);
    }

    #[test]
    fn a_baseball_cartridge_keeps_its_save_in_its_chip() {
        let mut b = wired(16, Mapper::Eeprom);
        assert_eq!(b.cart_ram[..crate::eeprom::SIZE], [0xFF; crate::eeprom::SIZE]);
        b.write(0xFFFF, 4);
        assert_eq!(b.read(0x8000), 4, "the cartridge until the chip is switched in");
        b.write(0xFFFC, 0x08);
        // Unlock, then write $1234 to word 1.
        for (bits, n) in [(0b100_11_0000u32, 9u32), (0b101_000001 << 16 | 0x1234, 25)] {
            for i in (0..n).rev() {
                let d = (bits >> i & 1) as u8;
                b.write(0x8000, 4 | d);
                b.write(0x8000, 6 | d);
            }
            b.write(0x8000, 0);
        }
        assert_eq!((b.cart_ram[2], b.cart_ram[3], b.cart_ram_used), (0x34, 0x12, true));
        assert_eq!((b.read(0x8000) & 1, b.read(0x8001)), (1, 4), "ready; the cartridge beside it");
    }

    #[test]
    fn a_volume_change_part_way_through_a_line_is_heard_there() {
        // A steady high output (tone period 0) whose volume a game steps to play a sample.
        let mut b = Bus::new(rom(2));
        b.output(0x7F, 0x80);
        b.output(0x7F, 0x00);
        b.output(0x7F, 0x9F);
        b.line_cycle = 114 - IO_OFFSET;
        b.output(0x7F, 0x90);
        b.sound_up_to(crate::vdp::LINE_CYCLES);
        let left: Vec<i16> = b.sound.chunks(2).map(|p| p[0]).collect();
        assert_eq!(left.len(), 3);
        assert_eq!(left[0], 0);
        assert!(left[1] > 0 && left[2] > left[1], "{left:?}");
    }
}
