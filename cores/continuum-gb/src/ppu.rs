//! The picture processing unit: modes 2/3/0 on each of lines 0-143, then VBlank (lines 144-153),
//! 456 dots a line, with LY, LYC, STAT and its interrupt line, and two drawers for the
//! background, window and sprites. Pixels are DMG shades 0-3 (after the palettes).
//!
//! Mode 3's length comes from `mode3_length` (172 dots plus the SCX, window and sprite delays),
//! whichever drawer runs, so STAT and HBlank timing never depend on the drawer. The drawer is the
//! core option "Picture drawing" (`exact`):
//!   - Exact (the default): the pixel FIFO in fifo.rs, dot by dot, so mid-line register writes
//!     land on the right pixel.
//!   - Standard: `render_line` draws the whole line as mode 3 begins. The proven one; what
//!     every game here was played on before Exact graduated.

use serde::{Deserialize, Serialize};

pub const W: usize = 160;
pub const H: usize = 144;

/// Switches on `Ppu::trace_land`'s output (cargo feature `trace` only).
#[cfg(feature = "trace")]
pub static TRACE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The Color revisions that draw differently (the Mealybug PPU documentation; SameBoy). Revisions
/// 0 to C draw alike, which is what Mealybug's `CPU CGB C` pictures are; a CGB D or later takes
/// a palette write a dot earlier and reads SCY only at the tile-number step, so a write between
/// the steps cannot mix two rows of a tile. The D's own tile-select glitch in the documentation
/// does not show in Mealybug's photos (`fifo.rs::bitplane_read`), so D and E draw alike here (the
/// D is what Mealybug photographed, so the tests run it). An Advance draws as a CGB E. Only the exact drawer and the dot a
/// write lands on (`Bus::landing`) look at it, and only on Color hardware.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CgbRev {
    #[default]
    C,
    D,
    E,
}

/// The DMG shades as XRGB8888, lightest first.
pub const SHADES: [u32; 4] = [0x00FF_FFFF, 0x00AA_AAAA, 0x0055_5555, 0x0000_0000];

#[derive(Clone, Serialize, Deserialize)]
pub struct Ppu {
    pub vram: Vec<u8>,
    pub oam: Vec<u8>,
    pub lcdc: u8,
    pub stat_enable: u8,
    pub scy: u8,
    pub scx: u8,
    pub ly: u8,
    pub lyc: u8,
    pub bgp: u8,
    pub obp0: u8,
    pub obp1: u8,
    pub wy: u8,
    pub wx: u8,
    pub dot: u16,
    pub mode: u8,
    stat_line: bool,
    /// The window's row counter. It advances every time the window starts, so it is one behind
    /// the row being drawn until the first start of the frame; 0xFF is "none yet".
    window_line: u8,
    pub wy_hit: bool,
    /// The LY=LYC comparison, latched: it only updates while the LCD is on (Mooneye stat_lyc_onoff).
    #[serde(default)]
    pub lyc_eq: bool,
    /// The first line after the LCD is switched on: no OAM scan, and mode 3 starts 4 dots later.
    #[serde(default)]
    first_line: bool,
    /// The picture is part of a state: a game that switches the LCD on mid-frame leaves lines
    /// from the frame before, and run-ahead and replays must show the same ones.
    pub frame: Vec<u32>,
    /// Set when line 144 begins (a whole frame is in `frame`).
    #[serde(skip)]
    pub frame_ready: bool,
    /// The first frame after the LCD is switched on is not shown, as on hardware.
    skip_frame: bool,
    /// The dot mode 0 starts at on this line (mode 3 is 172 dots plus SCX and sprite delays).
    #[serde(default)]
    /// The dot mode 3 ends and HBlank begins on this line (set at dot 80 from
    /// `mode3_length`).
    pub hblank_at: u16,
    /// Game Boy Color mode (from the cartridge header, or set by a Color's own start-up file
    /// through KEY0).
    pub cgb: bool,
    /// Color hardware, whichever mode the cartridge runs in: a Color playing a Game Boy game is
    /// still a Color, so its STAT interrupt timing is the Color's and its pixels come out of its
    /// palette memory (`mono_colour`). Comes from the console the player picked, so it is not
    /// part of a save state; gb.rs sets it.
    #[serde(skip)]
    pub cgb_hardware: bool,
    /// Which Color revision the picture hardware is. Like `cgb_hardware` it comes from the
    /// console the player picked, so it is not part of a save state; gb.rs sets it.
    #[serde(skip)]
    pub cgb_rev: CgbRev,
    pub bg_pal: Vec<u8>,
    pub obj_pal: Vec<u8>,
    pub bcps: u8,
    pub ocps: u8,
    pub opri: u8,
    /// Layer switches from the core options (bit 0 background, 1 window, 2 sprites). Not
    /// hardware state, so not in save states.
    #[serde(skip, default = "all_layers")]
    pub layers: u8,
    /// Frame skip: draw nothing this frame (not saved).
    #[serde(skip)]
    pub no_render: bool,
    /// Debug/comfort: draw more than ten sprites on a line (not saved).
    #[serde(skip)]
    pub no_sprite_limit: bool,
    /// Which drawer makes the picture: false the standard per-line one, true the exact
    /// pixel FIFO. A core option, not hardware state, so not saved.
    #[serde(skip)]
    pub exact: bool,
    /// For each pixel of `frame` on the DMG: the shade (0-3, after the palette registers) and
    /// where it came from (0 background or window, 1 sprite palette 0, 2 sprite palette 1).
    /// The output stage uses them for palettes, colourising and the Super Game Boy.
    pub shade: Vec<u8>,
    pub source: Vec<u8>,
    /// Mode 3's pixel pipeline, in the save state whole: its window and glitch state outlive
    /// the line they were set on and are read at the next line's start, including across the
    /// frame boundary where states are taken, and a loaded machine whose pipeline differs draws
    /// the window differently (fuzz cases 217, 283, 42). The line buffers are saved at their
    /// full width so the state keeps one length.
    fifo: fifo::Fifo,
    /// A register write the picture hardware has seen and the register does not hold yet, or
    /// the other way round (`land`).
    #[serde(skip)]
    landed: Landed,
    /// Where the line's state machine is (`Clock`). Carried after the fixed layout of a save
    /// state (gb.rs), because it was added after that layout was.
    #[serde(skip)]
    pub(crate) clock: Clock,
}

/// The picture hardware's line state machine, to the dot: what each part of the console is told,
/// and when. STAT's mode bits, the mode the interrupt line looks at, the LY the CPU reads and the
/// LY that is compared with LYC all change on dots of their own, and a program that times itself
/// against the screen can tell them apart. `Ppu::dot` counts the dots of the line, from 0 as the
/// hardware moves on to it: LY shows it from dot 3 and the object scan starts on dot 4.
///
/// The dots are SameBoy's (MIT; read, not copied), and are held to Gambatte's, Mooneye's,
/// GBMicrotest's and AGE's hardware-checked tests.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Clock {
    /// LY as the CPU reads it.
    pub ly: u8,
    /// The LY compared with LYC, or -1 while LY is changing and nothing matches.
    cmp: i16,
    /// The mode the STAT interrupt line looks at, 3 when there is none to look at.
    irq_mode: u8,
    /// The LY=LYC input of the interrupt line, which holds through the dots nothing matches.
    lyc_line: bool,
    /// The dot mode 3 ended on this line, 0 until it has.
    end: u16,
    /// The next dot something happens on (nothing does before it, but for mode 3's drawing).
    next: u16,
    /// What the CPU is shut out of right now.
    oam_r: bool,
    oam_w: bool,
    vram_r: bool,
    vram_w: bool,
    pal: bool,
    /// WY or LCDC was written, so the window's Y comparison runs again shortly.
    wy_due: bool,
    /// That comparison ran on the dot before this one, which hides a match from the window.
    wy_fresh: bool,
    /// The window started at WX 166 on the dot before, which the interrupt line takes for HBlank.
    wx_166: bool,
    /// The background fetch the window's start on this line put aside.
    held: Option<fifo::Held>,
    /// Objects of this line's scan looked at so far.
    scanned: u8,
    /// The last Y and X the scan read, which it goes on using while OAM is being copied to.
    scan_y: u8,
    scan_x: u8,
    /// The objects found on this line, waiting for mode 3: OAM index, X, Y, and whether it is
    /// past the ten a line can hold (only with the limit switched off).
    found: Vec<(u8, u8, u8, bool)>,
    /// Double speed, as the bus last said.
    pub double: bool,
    /// The copy into OAM, as the bus last said: what is running gets in the way of what the
    /// picture hardware reads.
    pub dma: Dma,
    /// HBlank reached the point where an HBlank copy starts.
    pub hdma_go: bool,
    /// A copy into VRAM is running, and the address the fetcher last asked for during it.
    pub hdma: bool,
    pub hdma_addr: Option<u16>,
    /// The video bank the CPU has switched in (VBK).
    pub vram_bank: u8,
}

/// The copy into OAM (OAM DMA) as the picture hardware meets it.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub(crate) struct Dma {
    /// The byte of OAM written next, `DMA_OFF` when nothing is being copied.
    pub dest: u8,
    /// The address it comes from.
    pub src: u16,
    /// The CPU is halted, which holds the copy still.
    pub held: bool,
    /// The copy's step was on the dot before this one.
    pub fresh: bool,
    /// A Color's fetcher read video memory as the copy did, and the copy's next byte is what the
    /// two addresses made together.
    pub clash: Option<u16>,
}

/// `Dma::dest` with nothing being copied.
pub(crate) const DMA_OFF: u8 = 0xA1;

impl Dma {
    pub fn on(&self) -> bool {
        self.dest != DMA_OFF
    }

    /// Bytes are moving: past the copy's first M-cycle and not yet done.
    pub fn moving(&self) -> bool {
        (1..=0xA0).contains(&self.dest)
    }
}

impl Default for Clock {
    fn default() -> Clock {
        Clock {
            ly: 0,
            cmp: 0,
            irq_mode: 1,
            lyc_line: false,
            end: 0,
            next: LINE,
            oam_r: false,
            oam_w: false,
            vram_r: false,
            vram_w: false,
            pal: false,
            wy_due: false,
            wy_fresh: false,
            wx_166: false,
            held: None,
            scanned: 0,
            scan_y: 0,
            scan_x: 0,
            found: Vec::new(),
            double: false,
            dma: Dma { dest: DMA_OFF, src: 0, held: false, fresh: false, clash: None },
            hdma_go: false,
            hdma: false,
            hdma_addr: None,
            vram_bank: 0,
        }
    }
}

/// Dots in a line.
pub(crate) const LINE: u16 = 456;
/// The dot mode 3 shows in STAT on, and the dot its pipeline starts on.
const MODE_3: u16 = 84;
const DRAW: u16 = 89;
/// The same on the first line after the LCD is switched on.
const DRAW_FIRST: u16 = 91;
/// Neither HBlank, VBlank nor the object scan, for the interrupt line.
const NO_MODE: u8 = 3;

fn all_layers() -> u8 {
    7
}

fn blank_bytes() -> Vec<u8> {
    vec![0; W * H]
}

fn blank() -> Vec<u32> {
    vec![SHADES[0]; W * H]
}

pub struct PpuIrq {
    pub vblank: bool,
    pub stat: bool,
}

/// What reaches the picture hardware at one step of a CPU write to a picture register. The bus
/// decides on which dot each step lands (`Bus::landing`); `Ppu::land` says what each one does.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Land {
    /// The new value.
    Value(u8),
    /// The old value OR the new one.
    Or(u8),
    /// The first of a Game Boy's two LCDC steps (see `Ppu::land`).
    LcdcFirst(u8),
    /// WX on a Game Boy: the new value, and for the next dot the window's one-pixel-late start
    /// is not taken.
    Wx(u8),
    /// LCDC on a Color, changing tile select: the new value, and for the next dot a bitplane read
    /// glitches.
    TileSel(u8),
    /// The value from before the write, for one more dot.
    Hold,
}

/// The picture registers as the picture hardware sees them while a CPU write to one of them is
/// on its way (`None`: as the register holds it), and the one-dot effects a write leaves behind.
/// It only ever lasts a dot past the M-cycle carrying the write, so it is never in a save state.
#[derive(Clone, Default)]
struct Landed {
    reg: [Option<u8>; 12],
    wx_fresh: bool,
    tile_sel_glitch: bool,
}

#[path = "fifo.rs"]
mod fifo;

impl Default for Ppu {
    fn default() -> Self {
        Ppu {
            vram: vec![0; 0x4000],
            oam: vec![0; 0xA0],
            lcdc: 0x91,
            stat_enable: 0,
            scy: 0,
            scx: 0,
            // The boot ROM hands over in VBlank, 56 dots before line 0, on the M-cycle grid.
            ly: 153,
            lyc: 0,
            bgp: 0xFC,
            obp0: 0xFF,
            obp1: 0xFF,
            wy: 0,
            wx: 0,
            dot: 400,
            mode: 1,
            stat_line: false,
            window_line: 0xFF,
            wy_hit: false,
            lyc_eq: true,
            first_line: false,
            frame: blank(),
            frame_ready: false,
            skip_frame: false,
            hblank_at: 252,
            cgb: false,
            cgb_hardware: false,
            cgb_rev: CgbRev::C,
            bg_pal: vec![0xFF; 64],
            layers: 7,
            no_render: false,
            no_sprite_limit: false,
            exact: true,
            fifo: Default::default(),
            landed: Landed::default(),
            clock: Clock::default(),
            shade: blank_bytes(),
            source: blank_bytes(),
            obj_pal: vec![0xFF; 64],
            bcps: 0,
            ocps: 0,
            opri: 0,
        }
    }
}

impl Ppu {
    pub fn on(&self) -> bool {
        self.lcdc & 0x80 != 0
    }

    pub fn mode(&self) -> u8 {
        self.mode
    }

    /// LY as the CPU reads it.
    pub fn ly_read(&self) -> u8 {
        self.clock.ly
    }

    /// Whether the CPU is shut out of OAM and VRAM, for reads and for writes, and out of a
    /// Color's palette memory.
    pub fn oam_blocked(&self) -> bool {
        self.clock.oam_r
    }

    pub fn vram_blocked(&self) -> bool {
        self.clock.vram_r
    }

    pub fn oam_write_blocked(&self) -> bool {
        self.clock.oam_w
    }

    pub fn vram_write_blocked(&self) -> bool {
        self.clock.vram_w
    }

    pub fn palettes_blocked(&self) -> bool {
        self.clock.pal
    }

    /// The dot on which a line gives way to the next one's object scan.
    pub fn at_line_start(&self) -> bool {
        self.on() && self.ly < 144 && self.dot == 4 && !self.first_line
    }

    /// Puts the line's state machine where a state from before it was saved had the picture. The
    /// dots were counted from the object scan's start then, eight later than they are now, and
    /// the rest of the line is worked out from there.
    pub fn adopt_old_state(&mut self) {
        let (mode, eq) = (self.mode, self.lyc_eq);
        self.clock = Clock::default();
        if !self.on() {
            self.clock.next = LINE;
            return;
        }
        self.fifo.active = false;
        self.dot += 8;
        if self.dot >= LINE {
            self.dot -= LINE;
            self.ly = if self.ly == 153 { 0 } else { self.ly + 1 };
        }
        let dot = self.dot;
        let c = &mut self.clock;
        c.ly = if self.ly == 153 && dot >= 8 { 0 } else { self.ly };
        c.cmp = i16::from(c.ly);
        c.lyc_line = eq;
        c.irq_mode = if self.ly >= 144 { 1 } else { NO_MODE };
        // A line under way goes on from its HBlank: its picture is already drawn.
        c.next = LINE;
        if self.ly < 144 && dot < DRAW {
            c.next = if dot < 80 { 80 } else { DRAW };
            (c.oam_r, c.oam_w) = (mode >= 2, mode >= 2);
        } else if self.ly < 144 {
            c.end = self.hblank_at.clamp(DRAW, LINE - 8);
            c.next = c.end + 1;
            if dot >= c.next {
                c.next = LINE;
                c.irq_mode = 0;
            } else {
                (c.oam_r, c.oam_w, c.vram_r, c.vram_w) = (true, true, true, true);
            }
        } else if self.ly == 144 && dot < 5 {
            c.next = 5;
        }
    }

    /// Where the picture is as the start-up code hands over, in the VBlank line `ly`.
    pub fn hand_over(&mut self, ly: u8, dot: u16) {
        (self.ly, self.dot, self.mode) = (ly, dot, 1);
        self.clock.ly = if ly == 153 { 0 } else { ly };
        self.clock.cmp = i16::from(self.clock.ly);
        self.lyc_eq = self.clock.ly == self.lyc;
        self.clock.lyc_line = self.lyc_eq;
    }

    /// The picture's registers from another emulator's save state (BESS). It says which line and
    /// which mode, not how far along the line, so the line goes on from that mode's start; one
    /// that was being drawn goes on from its HBlank.
    pub(crate) fn import(&mut self, io: &[u8]) {
        (self.lcdc, self.stat_enable) = (io[0x40], io[0x41] & 0x78);
        (self.scy, self.scx, self.lyc) = (io[0x42], io[0x43], io[0x45]);
        (self.bgp, self.obp0, self.obp1) = (io[0x47], io[0x48], io[0x49]);
        (self.wy, self.wx) = (io[0x4A], io[0x4B]);
        (self.first_line, self.wy_hit, self.window_line) = (false, false, 0xFF);
        self.hblank_at = 260;
        self.fifo = fifo::Fifo::default();
        let mode = if self.on() { io[0x41] & 3 } else { 0 };
        self.ly = if self.on() { io[0x44].min(153) } else { 0 };
        // LY reads 0 for most of the last line of VBlank.
        if mode == 1 && self.ly < 144 {
            self.ly = 153;
        }
        self.dot = match mode {
            _ if !self.on() => 0,
            2 => 0,
            1 => 12,
            _ => 262,
        };
        self.mode = if mode == 3 { 0 } else { mode };
        self.lyc_eq = self.on() && io[0x44] == self.lyc;
        self.stat_line = self.lyc_eq && self.stat_enable & 0x40 != 0;
    }

    /// The row of OAM the object scan is reading on a Game Boy, for the OAM corruption bug: 0 as
    /// a line begins, then the pair after the one whose objects were just looked at.
    pub fn scan_row(&self) -> Option<usize> {
        if !self.on() || self.ly >= 144 || self.first_line || self.dot > MODE_3 {
            return None;
        }
        if self.dot <= 6 { Some(0) } else { Some(usize::from((self.dot - 7) / 4) + 1) }
    }

    /// One 16-bit word of an OAM row (OAM uses a 16-bit data bus, so the bug works in words).
    fn oam_word(&self, row: usize, word: usize) -> u16 {
        let i = row * 8 + word * 2;
        u16::from(self.oam[i]) | u16::from(self.oam[i + 1]) << 8
    }

    fn set_oam_word(&mut self, row: usize, word: usize, v: u16) {
        let i = row * 8 + word * 2;
        self.oam[i] = v as u8;
        self.oam[i + 1] = (v >> 8) as u8;
    }

    /// The DMG Mode-2 OAM corruption bug (Pan Docs, "OAM Corruption Bug"): a read, a write, or
    /// both touching OAM while the PPU reads `row` (dot / 4) corrupts that row. The first row
    /// (objects 0 and 1) is never affected. A read+write in one M-cycle is a more complex
    /// pattern, but only for rows 4..=18; for the first four rows and the last row it falls
    /// back to a plain read corruption.
    pub fn corrupt_oam(&mut self, row: usize, read: bool, write: bool) {
        if row == 0 || row >= 20 || !(read || write) {
            return;
        }
        if read && write && (4..=18).contains(&row) {
            // The preceding row's first word is corrupted, then the whole preceding row is
            // copied both to the accessed row and to two rows before it.
            let a = self.oam_word(row - 2, 0);
            let b = self.oam_word(row - 1, 0);
            let c = self.oam_word(row, 0);
            let d = self.oam_word(row - 1, 2);
            self.set_oam_word(row - 1, 0, (b & (a | c | d)) | (a & c & d));
            let prev = self.oam[(row - 1) * 8..row * 8].to_vec();
            self.oam[row * 8..(row + 1) * 8].copy_from_slice(&prev);
            self.oam[(row - 2) * 8..(row - 1) * 8].copy_from_slice(&prev);
        }
        if read {
            // `b | (a & c)`: the preceding row's first word, or the accessed row's own where
            // the preceding row's third word has bits set; last three words copied down.
            let a = self.oam_word(row, 0);
            let b = self.oam_word(row - 1, 0);
            let c = self.oam_word(row - 1, 2);
            self.set_oam_word(row, 0, b | (a & c));
            let prev = self.oam[(row - 1) * 8 + 2..row * 8].to_vec();
            self.oam[row * 8 + 2..(row + 1) * 8].copy_from_slice(&prev);
        } else if write {
            // `((a ^ c) & (b ^ c)) ^ c`; last three words copied down, as for a read.
            let a = self.oam_word(row, 0);
            let b = self.oam_word(row - 1, 0);
            let c = self.oam_word(row - 1, 2);
            self.set_oam_word(row, 0, ((a ^ c) & (b ^ c)) ^ c);
            let prev = self.oam[(row - 1) * 8 + 2..row * 8].to_vec();
            self.oam[row * 8 + 2..(row + 1) * 8].copy_from_slice(&prev);
        }
    }

    pub fn read_stat(&self) -> u8 {
        0x80 | self.stat_enable | if self.lyc_eq { 4 } else { 0 } | if self.on() { self.mode } else { 0 }
    }

    /// Color hardware from revision D on, or an Advance.
    fn rev_d(&self) -> bool {
        self.cgb_hardware && self.cgb_rev != CgbRev::C
    }

    /// The STAT interrupt line after anything it looks at has changed; true when it rises, which
    /// is what asks for the interrupt.
    pub fn restat(&mut self) -> bool {
        if !self.on() {
            return false;
        }
        if self.clock.dma.on() && self.mode == 2 {
            self.mode = 0;
        }
        // While LY changes the comparison matches nothing. A Color from revision D, and any in
        // double speed, leaves STAT's bit as it was; the others clear it, but the interrupt line
        // still sees the last answer.
        if self.clock.cmp >= 0 || !(self.rev_d() || self.clock.double) {
            self.lyc_eq = self.clock.cmp == i16::from(self.lyc);
            if self.clock.cmp >= 0 {
                self.clock.lyc_line = self.lyc_eq;
            }
        }
        let was = self.stat_line;
        self.stat_line = self.asked_by_mode() || (self.stat_enable & 0x40 != 0 && self.clock.lyc_line);
        self.stat_line && !was
    }

    /// Whether a STAT interrupt asked for on this dot outlives a CPU write to IF on the same one:
    /// LY=LYC and the first line's mode 2 ask a moment later in the dot than the others. (In
    /// double speed the comparison with 153 does not.)
    pub fn asked_late(&self) -> bool {
        if self.asked_by_mode() {
            self.clock.irq_mode == 2 && self.ly == 0
        } else {
            !(self.clock.double && self.clock.cmp == 153)
        }
    }

    fn asked_by_mode(&self) -> bool {
        match self.clock.irq_mode {
            0 => self.stat_enable & 0x08 != 0,
            1 => self.stat_enable & 0x10 != 0,
            2 => self.stat_enable & 0x20 != 0,
            _ => false,
        }
    }

    /// LYC written. On a Color the line's own comparison is under way for a few dots around each
    /// change of LY and takes the new value by itself, and line 153, whose LY becomes 0 partway,
    /// is compared both ways.
    pub fn write_lyc(&mut self, v: u8) -> bool {
        let mut rise = false;
        let dot = self.dot;
        if self.cgb_hardware && self.on() && self.ly == 153 && (13..=24).contains(&dot) {
            self.clock.cmp = 153;
            rise |= self.restat();
            self.clock.cmp = 0;
        }
        self.lyc = v;
        if self.cgb_hardware && self.on() {
            if self.ly == 153 {
                let (early, late) = if self.rev_d() { (5, 12) } else { (7, 12) };
                if (early..=late).contains(&dot) {
                    return rise;
                }
                if (3..early).contains(&dot) {
                    self.clock.cmp = 153;
                    rise |= self.restat();
                    self.clock.cmp = -1;
                    return rise;
                }
            } else if (1..=2).contains(&dot) && !self.first_line {
                return rise;
            }
        }
        rise | self.restat()
    }

    /// Writes STAT. Returns true when the write itself raises the LCD interrupt.
    pub fn write_stat(&mut self, v: u8) -> bool {
        self.stat_enable = v & 0x78;
        if self.clock.double && self.on() && self.ly < 144 && self.dot == 6 && !self.first_line && v & 0x20 != 0 {
            // In double speed the object scan's interrupt is still there two dots on.
            self.clock.irq_mode = 2;
            let rise = self.restat();
            self.clock.irq_mode = NO_MODE;
            return rise;
        }
        self.restat()
    }

    /// The M-cycle of a STAT write on a Game Boy has every enable on for a dot. The scan's own is
    /// left out on the dot HBlank gives way to it, when HBlank's is already on.
    pub fn stat_glitch(&self) -> u8 {
        if self.ly < 144 && self.dot == 4 && self.stat_enable & 0x28 == 0x08 { !0x20 } else { 0xFF }
    }

    /// HBlank as an HBlank copy into video memory sees it, for a CPU going to sleep (`sleep`) or
    /// waking.
    pub fn copy_time(&self, sleep: bool) -> bool {
        if !self.on() {
            return true;
        }
        if self.dot < 5 {
            return (1..144).contains(&self.ly) && !self.first_line;
        }
        let from = if sleep { 5 } else { 3 };
        self.ly < 144 && self.clock.end != 0 && self.dot >= self.clock.end + from
    }

    pub fn write_lcdc(&mut self, v: u8) -> bool {
        let was = self.on();
        self.scan();
        self.lcdc = v;
        self.clock.wy_due = true;
        if v & 0x20 == 0 {
            self.window_cut_short();
        }
        if was && !self.on() {
            self.fifo.active = false;
            // An HBlank copy waiting for its HBlank gets it as the picture stops.
            self.clock.hdma_go |= self.mode != 0;
            self.clock.next = LINE;
            self.ly = 0;
            self.dot = 0;
            self.mode = 0;
            self.wy_hit = false;
            self.first_line = false;
            let c = &mut self.clock;
            (c.ly, c.cmp) = (0, 0);
            (c.oam_r, c.oam_w, c.vram_r, c.vram_w, c.pal) = (false, false, false, false, false);
        } else if !was && self.on() {
            // The first line is eight dots short and has no object scan: it goes from HBlank's
            // mode straight to mode 3, which is a little late, and asks for no interrupt.
            self.ly = 0;
            self.first_line = true;
            self.dot = 8;
            self.mode = 0;
            self.window_line = 0xFF;
            self.wy_hit = false;
            self.fifo.win_carry = false;
            self.skip_frame = true;
            let c = &mut self.clock;
            c.found.clear();
            (c.ly, c.cmp, c.irq_mode, c.end, c.next) = (0, 0, NO_MODE, 0, MODE_3);
            return self.restat();
        }
        false
    }

    /// The window's Y comparison. The match is sticky for the rest of the frame, but it is only
    /// made while LCDC bit 5 has the window switched on, so a game that switches the window on
    /// after the line WY names has gone by gets no window until the next frame. It runs as a line
    /// begins and again shortly after WY or LCDC is written.
    fn wy_check(&mut self) {
        let line = if self.cgb_hardware && !self.clock.double { i16::from(self.ly) } else { self.clock.cmp & 0xFF };
        if self.lcdc & 0x20 != 0 && i16::from(self.wy) == line {
            self.wy_hit = true;
        }
    }

    pub fn write_wy(&mut self, v: u8) {
        self.wy = v;
        self.clock.wy_due = true;
    }

    /// The copy into OAM is about to change, or OAM is: what the scan has read so far, it has.
    pub fn before_oam_changes(&mut self) {
        self.scan();
    }

    /// The copy into OAM is over during the object scan, whose mode shows again.
    pub fn dma_over_in_scan(&mut self) -> bool {
        if self.on() && self.ly < 144 && !self.first_line && (5..=MODE_3).contains(&self.dot) {
            self.mode |= 2;
            return self.restat();
        }
        false
    }

    /// A byte of OAM as the picture hardware gets it: while a copy is moving, the copy's own.
    fn oam_bus(&self, at: u8) -> u8 {
        let dma = self.clock.dma;
        if dma.moving() && dma.dest != 0xA0 {
            return self.oam[usize::from((dma.dest & !1) | (at & 1))];
        }
        self.oam[usize::from(at)]
    }

    /// The object scan, brought up to this dot: an object every two dots from dot 4 (a Color; 5 in
    /// double speed) or 6 (a Game Boy). Nothing can tell it is not done object by object, as long as it is up to
    /// date before anything it reads changes.
    fn scan(&mut self) {
        self.scan_to(self.dot);
    }

    fn scan_to(&mut self, dot: u16) {
        if !self.on() || self.ly >= 144 || self.first_line || self.dot < 5 {
            return;
        }
        let from = match (self.cgb_hardware, self.clock.double) {
            (true, false) => 4,
            (true, true) => 5,
            _ => 6,
        };
        let upto = ((dot + 1).saturating_sub(from) / 2).min(40) as u8;
        // A Color's scan sees LCDC as the drawer does, which in double speed is a dot early.
        let tall = if self.cgb_hardware { self.lcdc_seen() } else { self.lcdc } & 0x04 != 0;
        let limit = if self.no_sprite_limit { 40 } else { 10 };
        while self.clock.scanned < upto {
            let i = self.clock.scanned;
            self.clock.scanned += 1;
            let dma = self.clock.dma;
            if !dma.on() || dma.held {
                self.clock.scan_y = self.oam_bus(i * 4);
                self.clock.scan_x = self.oam_bus(i * 4 + 1);
            }
            // A copy held still by HALT keeps the scan out altogether, but for a CGB E's.
            if dma.on() && dma.held && self.cgb_rev != CgbRev::E {
                continue;
            }
            let (x, y) = (self.clock.scan_x, self.clock.scan_y);
            let row = i16::from(self.ly) + 16 - i16::from(y);
            if self.clock.found.len() < limit && row >= 0 && row < if tall { 16 } else { 8 } {
                // Reverse sorted by X, so the object the LCD reaches next is at the end; among
                // objects sharing an X the lower OAM index is fetched first, and so wins on a DMG.
                let at = self.clock.found.iter().position(|o| o.1 <= x).unwrap_or(self.clock.found.len());
                let extra = self.clock.found.len() >= 10;
                self.clock.found.insert(at, (i, x, y, extra));
            }
        }
    }

    /// How many dots the pipeline takes over this line, for the Standard drawer, which has none:
    /// the exact drawer's own count for a line nothing is written during (`the_object_stalls_are_
    /// mode_3s_length`). 167 dots, plus SCX's fine scroll, the window's restart and the objects.
    fn mode3_length(&self) -> u16 {
        let mut len = 167 + u16::from(self.scx & 7);
        if self.lcdc & 0x20 != 0 && self.wy_hit && self.wx <= 166 {
            len += 6;
        }
        // A DMG skips the object fetch altogether while LCDC bit 1 is clear, so it costs nothing.
        // A Color runs the fetch anyway and only drops the pixel as it leaves the FIFO.
        if self.lcdc & 0x02 == 0 && !self.cgb_hardware && !self.cgb {
            return len;
        }
        let mut paid_tile: Option<u16> = None;
        for &(_, x, _, extra) in self.clock.found.iter().rev() {
            if x >= 168 || extra {
                continue;
            }
            // An object at X=0 is fetched before the line's fine-scroll discard has run, because
            // the discard is held while one is pending, so it always waits a whole tile fetch
            // however many pixels SCX's low bits would have dropped.
            let pos = if x == 0 { 0 } else { u16::from(x) + u16::from(self.scx & 7) };
            let tile = pos / 8;
            if paid_tile != Some(tile) {
                paid_tile = Some(tile);
                len += 5u16.saturating_sub((pos % 8).min(5));
            }
            len += 6;
        }
        len
    }

    /// `n` dots with nothing landing in between.
    #[inline]
    pub fn run(&mut self, n: u16) -> PpuIrq {
        let to = self.dot + n;
        if !self.fifo.active && self.lcdc & 0x80 != 0 && to <= self.clock.next && to < LINE && !self.clock.wy_due {
            self.dot = to;
            self.landed.wx_fresh = false;
            self.landed.tile_sel_glitch = false;
            self.clock.dma.fresh = false;
            return PpuIrq { vblank: false, stat: false };
        }
        let mut irq = PpuIrq { vblank: false, stat: false };
        for _ in 0..n {
            let i = self.tick();
            irq.vblank |= i.vblank;
            irq.stat |= i.stat;
        }
        irq
    }

    /// One dot.
    pub fn tick(&mut self) -> PpuIrq {
        let mut irq = PpuIrq { vblank: false, stat: false };
        if self.lcdc & 0x80 != 0 {
            if self.dot == self.clock.next {
                self.event(&mut irq);
            }
            if self.fifo.active {
                if std::mem::take(&mut self.clock.wx_166) {
                    self.clock.irq_mode = 0;
                    irq.stat |= self.restat();
                }
                self.fifo_dot();
                self.clock.wy_fresh = false;
                if !self.fifo.active {
                    self.mode_3_over();
                }
            }
            self.dot += 1;
            if self.clock.wy_due {
                self.wy_due();
            }
            if self.dot == LINE {
                self.next_line(&mut irq);
            }
        }
        // A write's one-dot effects last for the dot after it lands, and no longer.
        self.landed.wx_fresh = false;
        self.landed.tile_sel_glitch = false;
        self.clock.dma.fresh = false;
        irq
    }

    /// The window's comparison after a write to WY or LCDC, on the dot of the M-cycle it falls on.
    fn wy_due(&mut self) {
        let at = if self.clock.double { 1 } else if self.cgb_hardware { 0 } else { 2 };
        if self.wy_hit {
            self.clock.wy_due = false;
        } else if self.dot & 3 == at {
            self.clock.wy_due = false;
            self.wy_check();
            self.clock.wy_fresh = self.fifo.active && self.cgb_hardware && !self.clock.double;
        }
    }

    fn next_line(&mut self, irq: &mut PpuIrq) {
        self.dot = 0;
        self.first_line = false;
        if self.fifo.active {
            // The line ran out before its pixels did.
            self.fifo_finish();
            self.mode = 0;
            self.clock.irq_mode = 0;
            irq.stat |= self.restat();
        }
        self.ly += 1;
        self.clock.end = 0;
        self.clock.next = 0;
        if self.ly == 144 && !self.fifo.win_carry {
            self.window_line = 0xFF;
        }
        if self.ly == 154 {
            self.ly = 0;
            self.wy_hit = false;
        }
    }

    /// The last pixel is out. STAT shows it on this dot (on the next one in double speed), and
    /// the interrupt line sees it a dot later.
    fn mode_3_over(&mut self) {
        self.clock.end = self.dot;
        self.clock.next = self.dot + 1;
        if !self.clock.double {
            self.mode = 0;
            self.clock.irq_mode = 0;
            self.clock.oam_r = self.rev_d();
            (self.clock.oam_w, self.clock.vram_r, self.clock.vram_w) = (false, false, false);
        }
    }

    /// What happens on this dot of the line, and when the next thing does.
    fn event(&mut self, irq: &mut PpuIrq) {
        let dot = self.dot;
        let (colour, double) = (self.cgb_hardware, self.clock.double);
        if self.ly < 144 {
            let c = &mut self.clock;
            if c.end != 0 {
                match dot - c.end {
                    1 => {
                        self.mode = 0;
                        c.irq_mode = 0;
                        (c.oam_r, c.oam_w, c.vram_r, c.vram_w) = (false, false, false, false);
                        c.next = c.end + 2;
                        irq.stat |= self.restat();
                    }
                    2 => {
                        c.hdma_go = true;
                        c.next = c.end + 3;
                    }
                    3 => {
                        c.pal = colour && !double;
                        c.next = c.end + 5;
                    }
                    _ => {
                        c.pal = false;
                        c.next = LINE;
                    }
                }
                if self.clock.next >= LINE {
                    self.clock.pal = false;
                    self.clock.next = LINE;
                }
                return;
            }
            match dot {
                0 => {
                    c.oam_w = colour && !double;
                    c.next = 2;
                    // The object scan's interrupt is on its way: a STAT write now can already
                    // raise it.
                    if self.ly != 0 {
                        c.irq_mode = 2;
                    }
                    self.wy_check();
                }
                2 => {
                    // LY is part old and part new on this dot. Only a Color whose picture a
                    // speed switch has put out of step with the CPU can read it.
                    if colour && self.ly != 0 {
                        c.ly = self.ly & (self.ly - 1);
                    }
                    c.oam_w = colour;
                    c.next = 3;
                }
                3 => {
                    c.ly = self.ly;
                    c.next = 4;
                    c.oam_r = !double || (colour && self.cgb_rev != CgbRev::C);
                    c.cmp = if self.ly == 0 { 0 } else { -1 };
                    if self.ly != 0 {
                        c.irq_mode = 2;
                    }
                    if self.ly != 0 || !colour {
                        self.mode = 0;
                    }
                    irq.stat |= self.restat();
                }
                4 => {
                    (c.oam_r, c.oam_w) = (true, true);
                    c.irq_mode = 2;
                    c.cmp = i16::from(self.ly);
                    c.next = 80;
                    c.scanned = 0;
                    c.found.clear();
                    self.mode = 2;
                    self.wy_check();
                    irq.stat |= self.restat();
                    self.clock.irq_mode = NO_MODE;
                    irq.stat |= self.restat();
                }
                80 => {
                    (c.vram_r, c.vram_w, c.oam_w) = (!colour, false, colour);
                    c.next = MODE_3;
                }
                MODE_3 if self.first_line => {
                    c.oam_w = true;
                    c.next = 86;
                    irq.stat |= self.restat();
                }
                MODE_3 => {
                    self.scan_to(MODE_3 + 1);
                    self.mode = 3;
                    let c = &mut self.clock;
                    c.irq_mode = NO_MODE;
                    (c.oam_r, c.oam_w, c.vram_r, c.vram_w) = (true, true, true, true);
                    c.next = 87;
                    irq.stat |= self.restat();
                }
                86 => {
                    self.mode = 3;
                    c.irq_mode = NO_MODE;
                    (c.oam_r, c.oam_w) = (true, true);
                    c.vram_r = !colour || double;
                    c.vram_w = c.vram_r;
                    c.next = 88;
                    irq.stat |= self.restat();
                }
                87 | 88 => {
                    c.pal = colour;
                    c.next = if self.first_line { DRAW_FIRST } else { DRAW };
                }
                DRAW | DRAW_FIRST => {
                    (c.vram_r, c.vram_w) = (true, true);
                    c.next = LINE;
                    if self.exact {
                        self.fifo_start();
                    } else {
                        let end = dot + self.mode3_length();
                        self.clock.next = end;
                        self.render_line();
                    }
                }
                // The Standard drawer's mode 3 is over.
                _ => self.mode_3_over(),
            }
            return;
        }
        let c = &mut self.clock;
        if self.ly < 153 {
            match dot {
                0 => {
                    c.cmp = -1;
                    c.next = 2;
                    irq.stat |= self.restat();
                }
                2 => {
                    c.ly = if colour { self.ly & (self.ly - 1) } else { self.ly };
                    c.next = if colour { 3 } else { 4 };
                    irq.stat |= self.ly == 144 && !self.stat_line && self.stat_enable & 0x20 != 0;
                }
                3 => {
                    c.ly = self.ly;
                    c.next = 4;
                    return;
                }
                4 => {
                    c.cmp = i16::from(self.ly);
                    c.next = if self.ly == 144 { 5 } else { LINE };
                    irq.stat |= self.restat();
                }
                _ => {
                    c.irq_mode = 1;
                    c.next = LINE;
                    self.mode = 1;
                    irq.vblank = true;
                    irq.stat |= !self.stat_line && self.stat_enable & 0x20 != 0;
                    irq.stat |= self.restat();
                    if self.skip_frame {
                        self.skip_frame = false;
                        self.frame.iter_mut().for_each(|p| *p = 0x00FF_FFFF);
                    }
                    self.frame_ready = true;
                }
            }
            return;
        }
        // Line 153, whose LY reads 153 for a moment and 0 for the rest of it.
        let newer = colour && self.cgb_rev != CgbRev::C;
        match dot {
            0 => {
                c.cmp = -1;
                c.next = 2;
            }
            2 => {
                c.ly = if colour { 153 & 152 } else { 153 };
                c.next = if colour { 3 } else { 6 };
                return;
            }
            3 => {
                c.ly = 153;
                c.next = if newer { 4 } else { 6 };
                return;
            }
            4 | 6 => {
                if !newer && !double {
                    c.ly = 0;
                }
                c.cmp = 153;
                c.next = 8;
            }
            8 => {
                c.ly = 0;
                c.cmp = if newer || double { 153 } else { -1 };
                c.next = 12;
            }
            _ => {
                c.cmp = 0;
                c.next = LINE;
            }
        }
        irq.stat |= self.restat();
    }

    /// BCPD/OCPD reads and writes, with the auto-increment of BCPS/OCPS.
    pub fn read_pal(&self, obj: bool) -> u8 {
        let (spec, pal) = if obj { (self.ocps, &self.obj_pal) } else { (self.bcps, &self.bg_pal) };
        if self.clock.pal {
            return 0xFF;
        }
        pal[(spec & 0x3F) as usize]
    }

    pub fn write_pal(&mut self, obj: bool, v: u8) {
        let (spec, pal) = if obj {
            (&mut self.ocps, &mut self.obj_pal)
        } else {
            (&mut self.bcps, &mut self.bg_pal)
        };
        if !self.clock.pal {
            pal[(*spec & 0x3F) as usize] = v;
        }
        if *spec & 0x80 != 0 {
            *spec = 0x80 | ((*spec + 1) & 0x3F);
        }
    }

    pub fn vram_read(&self, addr: u16) -> u8 {
        self.vram[(addr & 0x1FFF) as usize]
    }

    fn tile_row(&self, bank: usize, tile_addr: u16, row: u8) -> (u8, u8) {
        let a = bank * 0x2000 + ((tile_addr + u16::from(row) * 2) as usize & 0x1FFF);
        (self.vram[a], self.vram[a + 1])
    }

    pub fn bg_tile_addr(&self, index: u8) -> u16 {
        if self.lcdc & 0x10 != 0 {
            0x8000 + u16::from(index) * 16
        } else {
            (0x9000i32 + i32::from(index as i8) * 16) as u16
        }
    }

    /// One background or window pixel: (colour 0-3, CGB attribute byte).
    fn map_pixel(&self, map: u16, x: u8, y: u8) -> (u8, u8) {
        let at = map + u16::from(y / 8) * 32 + u16::from(x / 8);
        let tile = self.vram_read(at);
        let attr = if self.cgb { self.vram[0x2000 + (at & 0x1FFF) as usize] } else { 0 };
        let row = if attr & 0x40 != 0 { 7 - y % 8 } else { y % 8 };
        let bank = usize::from(attr & 0x08 != 0);
        let (lo, hi) = self.tile_row(bank, self.bg_tile_addr(tile), row);
        let bit = if attr & 0x20 != 0 { x % 8 } else { 7 - x % 8 };
        (((hi >> bit) & 1) << 1 | ((lo >> bit) & 1), attr)
    }

    /// The boot expands the cartridge logo into tiles 1-24 and leaves the ® mark in tile 25.
    pub(crate) fn boot_logo(&mut self, rom: &[u8]) {
        if rom.len() < 0x134 {
            return;
        }
        let mut hl = 0x10usize;
        let mut carry = false;
        let rot = |v: u8, carry: bool| -> (u8, bool) {
            (((v << 1) | u8::from(carry)), v & 0x80 != 0)
        };
        for &data in &rom[0x104..0x134] {
            let mut c = data;
            for _ in 0..2 {
                let mut a = 0u8;
                for _ in 0..4 {
                    let saved = c;
                    let (_, bit) = rot(c, carry);
                    carry = bit;
                    let (a1, abit) = rot(a, carry);
                    a = a1;
                    carry = abit;
                    c = saved;
                    let (c2, bit) = rot(c, carry);
                    c = c2;
                    carry = bit;
                    let (a2, abit) = rot(a, carry);
                    a = a2;
                    carry = abit;
                }
                self.vram[hl] = a;
                self.vram[hl + 2] = a;
                hl += 4;
            }
        }
        for b in [0x3C, 0x42, 0xB9, 0xA5, 0xB9, 0xA5, 0x42, 0x3C] {
            self.vram[hl] = b;
            hl += 2;
        }
    }

    fn cgb_colour(pal: &[u8], index: usize) -> u32 {
        let c = u16::from(pal[index * 2]) | u16::from(pal[index * 2 + 1]) << 8;
        let ch = |v: u16| -> u32 {
            let v = u32::from(v & 0x1F);
            (v << 3) | (v >> 2)
        };
        ch(c) << 16 | ch(c >> 5) << 8 | ch(c >> 10)
    }

    /// The colour of a Game Boy-mode pixel, from its shade after BGP, OBP0 or OBP1. A Game Boy
    /// shows the shade as it is. A Color in Game Boy mode still draws through its palette memory,
    /// with the shade as the colour number: the background through palette 0 and an object
    /// through palette 0 or 1 as its OBP0/OBP1 bit says, which is where its start-up code wrote
    /// the colours it picked for the game (Pan Docs, "Compatibility palettes").
    fn mono_colour(&self, obj: bool, pal: u8, shade: u8) -> u32 {
        if !self.cgb_hardware {
            return SHADES[usize::from(shade & 3)];
        }
        let memory = if obj { &self.obj_pal } else { &self.bg_pal };
        Self::cgb_colour(memory, usize::from(pal & 1) * 4 + usize::from(shade & 3))
    }

    /// The Game Boy logo's map, as a Game Boy's own start-up code leaves it: the logo's two rows
    /// of twelve tiles in the middle of the first map, with the trademark tile at the end of the
    /// top row. A Color's start-up code draws it only for the two titles that need it
    /// (`compat::draws_the_logo`).
    pub(crate) fn dmg_logo_map(&mut self) {
        for i in 0..12u8 {
            self.vram[0x1904 + usize::from(i)] = 1 + i;
            self.vram[0x1924 + usize::from(i)] = 13 + i;
        }
        self.vram[0x1910] = 0x19;
    }

    fn render_line(&mut self) {
        if self.no_render {
            // Frame skip: only the window's line counter, which later lines depend on.
            if (self.cgb || self.lcdc & 1 != 0) && self.lcdc & 0x20 != 0 && self.wy_hit && self.wx <= 166 {
                self.window_line = self.window_line.wrapping_add(1);
            }
            return;
        }
        let ly = self.ly;
        let cgb = self.cgb;
        let mut bg_index = [0u8; W];
        let mut bg_attr = [0u8; W];
        let row = &mut [0u32; W];
        // On the DMG LCDC bit 0 switches the background and window off; on the CGB it only
        // takes their priority over sprites away.
        let bg_on = cgb || self.lcdc & 1 != 0;
        if bg_on {
            let map = if self.lcdc & 0x08 != 0 { 0x9C00u16 } else { 0x9800 };
            let y = ly.wrapping_add(self.scy);
            if self.layers & 1 != 0 {
                for x in 0..W {
                    let sx = (x as u8).wrapping_add(self.scx);
                    (bg_index[x], bg_attr[x]) = self.map_pixel(map, sx, y);
                }
            }
            if self.lcdc & 0x20 != 0 && self.wy_hit && self.wx <= 166 {
                let map = if self.lcdc & 0x40 != 0 { 0x9C00u16 } else { 0x9800 };
                // The counter advances when the window starts, which here is once a line.
                self.window_line = self.window_line.wrapping_add(1);
                let wy = self.window_line;
                let start = i16::from(self.wx) - 7;
                for x in 0..W {
                    let wx = x as i16 - start;
                    if wx < 0 {
                        continue;
                    }
                    if self.layers & 2 != 0 {
                        (bg_index[x], bg_attr[x]) = self.map_pixel(map, wx as u8, wy);
                    }
                }
            }
        }
        let mut shade = [0u8; W];
        let mut source = [0u8; W];
        for x in 0..W {
            row[x] = if cgb {
                Self::cgb_colour(&self.bg_pal, usize::from(bg_attr[x] & 7) * 4 + usize::from(bg_index[x]))
            } else {
                shade[x] = (self.bgp >> (bg_index[x] * 2)) & 3;
                self.mono_colour(false, 0, shade[x])
            };
        }
        if self.lcdc & 0x02 != 0 && self.layers & 4 != 0 {
            let tall = self.lcdc & 0x04 != 0;
            let height: i16 = if tall { 16 } else { 8 };
            let mut picked: Vec<usize> = Vec::with_capacity(10);
            for i in 0..40 {
                let y = i16::from(self.oam[i * 4]) - 16;
                let line = i16::from(ly);
                if line >= y && line < y + height {
                    picked.push(i);
                    if picked.len() == 10 && !self.no_sprite_limit {
                        break;
                    }
                }
            }
            // The DMG ranks by X, then OAM index; the CGB by OAM index alone (unless OPRI says
            // DMG order). The first opaque sprite pixel owns the dot, even when it is hidden.
            if !cgb || self.opri & 1 != 0 {
                picked.sort_by_key(|&i| (self.oam[i * 4 + 1], i));
            }
            let mut owned = [false; W];
            for &i in picked.iter() {
                let y = i16::from(self.oam[i * 4]) - 16;
                let x0 = i16::from(self.oam[i * 4 + 1]) - 8;
                let mut tile = self.oam[i * 4 + 2];
                let attr = self.oam[i * 4 + 3];
                let mut r = (i16::from(ly) - y) as u8;
                if attr & 0x40 != 0 {
                    r = (height as u8 - 1) - r;
                }
                if tall {
                    tile &= 0xFE;
                }
                let bank = usize::from(cgb && attr & 0x08 != 0);
                let (lo, hi) = self.tile_row(bank, 0x8000 + u16::from(tile) * 16, r);
                for px in 0..8i16 {
                    let x = x0 + px;
                    if !(0..W as i16).contains(&x) || owned[x as usize] {
                        continue;
                    }
                    let bit = if attr & 0x20 != 0 { px } else { 7 - px } as u8;
                    let c = ((hi >> bit) & 1) << 1 | ((lo >> bit) & 1);
                    if c == 0 {
                        continue;
                    }
                    let x = x as usize;
                    owned[x] = true;
                    let behind = if cgb {
                        self.lcdc & 1 != 0
                            && bg_index[x] != 0
                            && (attr & 0x80 != 0 || bg_attr[x] & 0x80 != 0)
                    } else {
                        attr & 0x80 != 0 && bg_index[x] != 0
                    };
                    if behind {
                        continue;
                    }
                    row[x] = if cgb {
                        Self::cgb_colour(&self.obj_pal, usize::from(attr & 7) * 4 + usize::from(c))
                    } else {
                        let pal = if attr & 0x10 != 0 { self.obp1 } else { self.obp0 };
                        shade[x] = (pal >> (c * 2)) & 3;
                        source[x] = 1 + u8::from(attr & 0x10 != 0);
                        self.mono_colour(true, source[x] - 1, shade[x])
                    };
                }
            }
        }
        let base = ly as usize * W;
        self.frame[base..base + W].copy_from_slice(row);
        if self.shade.len() == W * H {
            self.shade[base..base + W].copy_from_slice(&shade);
            self.source[base..base + W].copy_from_slice(&source);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A line of dots.
    const LINE: usize = 456;

    /// The window's Y match is only made while the window is switched on, so a game that
    /// switches it on after the line WY names has gone by waits for the next frame.
    #[test]
    fn the_window_waits_for_the_next_frame_when_it_is_switched_on_late() {
        // LCD on, background on, window off.
        let mut p = Ppu { lcdc: 0x91, wy: 5, ..Ppu::default() };
        for _ in 0..LINE * 20 {
            p.tick();
        }
        assert!(!p.wy_hit, "line 5 went by with the window switched off");
        p.lcdc |= 0x20;
        for _ in 0..LINE * 100 {
            p.tick();
        }
        assert!(!p.wy_hit, "switched on at line 20, so this frame gets no window");
        while !(p.ly == 5 && p.dot > 8) {
            p.tick();
        }
        assert!(p.wy_hit, "the next frame reaches line 5 with the window on");
    }

    /// The comparison runs again on a write, so switching the window on during the line WY
    /// names still catches the match.
    #[test]
    fn switching_the_window_on_during_its_own_line_catches_the_match() {
        let mut p = Ppu { lcdc: 0x91, wy: 5, ..Ppu::default() };
        while p.ly != 5 {
            p.tick();
        }
        for _ in 0..40 {
            p.tick();
        }
        assert!(!p.wy_hit);
        p.write_lcdc(p.lcdc | 0x20);
        for _ in 0..4 {
            p.tick();
        }
        assert!(p.wy_hit, "a write to LCDC runs the comparison again");
    }

    /// A machine on the exact drawer whose background map is a tile of colour 1 and whose window
    /// map is a tile of colour 3, so every drawn pixel says which of the two it came from (and a
    /// pixel the LCD never got stays white).
    fn window_machine() -> Ppu {
        let mut p = Ppu {
            exact: true,
            // LCD on, window map $9C00, window on, tile data from $8000, background on.
            lcdc: 0x80 | 0x40 | 0x20 | 0x10 | 0x01,
            bgp: 0xE4, // colour 1 -> shade 1, colour 3 -> shade 3
            wy: 0,
            wx: 166,
            ..Ppu::default()
        };
        for row in 0..8 {
            p.vram[0x0010 + row * 2] = 0xFF; // tile 1: both bitplanes set, colour 3
            p.vram[0x0011 + row * 2] = 0xFF;
            p.vram[0x0020 + row * 2] = 0xFF; // tile 2: bitplane 0 only, colour 1
        }
        p.vram[0x1800..0x1C00].fill(2); // the background map
        p.vram[0x1C00..0x2000].fill(1); // the window map
        p
    }

    /// WX 166 on a DMG: no window pixel fits on the line itself, but the window is left running
    /// when the line ends, so the whole of the next line is window.
    #[test]
    fn wx_166_leaves_the_window_running_into_the_next_line() {
        let mut p = window_machine();
        for _ in 0..LINE * 2 {
            p.tick();
        }
        assert!(p.frame[..W].iter().all(|c| *c == SHADES[1]), "line 0 is all background");
        assert!(p.frame[W..W * 2].iter().all(|c| *c == SHADES[3]), "line 1 is all window");
    }

    /// The dot mode 3 ends on with the given objects (OAM Y, X), on the exact drawer, which ends
    /// it as the LCD takes its last pixel, and on the Standard one, which works it out
    /// (`mode3_length`). The difference between two runs is the cost of what changed between them.
    fn mode3_dots(objs: &[(u8, u8)], scx: u8, tall: bool, cgb: bool, obj_en: bool) -> (u16, u16) {
        (mode3_end(true, objs, scx, tall, cgb, obj_en), mode3_end(false, objs, scx, tall, cgb, obj_en))
    }

    /// The dot line 1's mode 3 gives way to HBlank on.
    fn mode3_end(exact: bool, objs: &[(u8, u8)], scx: u8, tall: bool, cgb: bool, obj_en: bool) -> u16 {
        let mut p = Ppu {
            exact,
            cgb,
            cgb_hardware: cgb,
            // LCD on, tile data $8000, background on, plus the objects under test.
            lcdc: 0x80 | 0x10 | 0x01 | u8::from(obj_en) << 1 | u8::from(tall) << 2,
            scx,
            ..Ppu::default()
        };
        for (i, (y, x)) in objs.iter().enumerate() {
            p.oam[i * 4] = *y;
            p.oam[i * 4 + 1] = *x;
        }
        while p.mode != 3 || p.ly != 1 {
            p.tick();
        }
        while p.mode == 3 {
            p.tick();
        }
        p.dot
    }

    /// Sprite layouts to measure: one object at every X, pairs that share a tile and pairs that
    /// do not, and the ten-object limit at every spacing (inserted in the reverse of X order, so
    /// the OAM order is not the fetch order).
    fn object_layouts() -> Vec<Vec<(u8, u8)>> {
        let mut out: Vec<Vec<(u8, u8)>> = (0..=24u8).map(|x| vec![(16, x)]).collect();
        out.extend([40u8, 83, 159, 160, 164, 167, 168, 175].map(|x| vec![(16, x)]));
        for a in 0..=16u8 {
            for b in a..=20u8 {
                out.push(vec![(16, a), (16, b)]);
            }
        }
        for step in 0..=9u8 {
            out.push((0..10u8).map(|i| (16, (9 - i) * step)).collect());
        }
        out
    }

    /// Mode 3 ends on the same dot whichever drawer is in use, for every sprite layout: the
    /// Standard drawer has no pipeline to wait for, so its length is worked out
    /// (`mode3_length`), and this is what stops the two from drifting apart.
    #[test]
    fn the_object_stalls_are_mode_3s_length() {
        // A DMG, a Color, a Color with objects switched off (which still fetches them), and
        // 8x16 objects.
        for (cgb, obj_en, tall) in [(false, true, false), (true, true, false), (true, false, false), (false, true, true)] {
            for scx in 0..8u8 {
                let (base_end, base_hb) = mode3_dots(&[], scx, tall, cgb, obj_en);
                for objs in object_layouts() {
                    let (end, hb) = mode3_dots(&objs, scx, tall, cgb, obj_en);
                    assert_eq!(
                        (base_end, end),
                        (base_hb, hb),
                        "cgb {cgb} objects on {obj_en} tall {tall} scx {scx}: the exact \
                         drawer took {} dots over the objects {objs:?} and the Standard one {}",
                        i32::from(end) - i32::from(base_end),
                        i32::from(hb) - i32::from(base_hb)
                    );
                }
            }
        }
    }

    /// An object at X=0 is fetched before the line's fine-scroll discard has run, because the
    /// discard is held while one is pending, so it always waits a whole tile fetch: five dots of
    /// background fetch and six of its own, whatever SCX's low bits say.
    #[test]
    fn an_object_at_x_0_waits_a_whole_tile_fetch_whatever_scx_says() {
        for scx in 0..8u8 {
            let (base_end, base_hb) = mode3_dots(&[], scx, false, false, true);
            let (end, hb) = mode3_dots(&[(16, 0)], scx, false, false, true);
            assert_eq!(end - base_end, 11, "scx {scx}: five dots of tile fetch, six of object");
            assert_eq!(hb - base_hb, 11, "scx {scx}: the same with no pipeline to run");
        }
    }

    /// A Color runs the object fetch even with LCDC bit 1 clear - it only drops the pixel as it
    /// leaves the FIFO - so mode 3 is just as long as with objects switched on. A DMG skips the
    /// fetch outright, and pays nothing.
    #[test]
    fn a_colour_pays_for_an_object_it_has_been_told_not_to_draw() {
        let cost = |cgb: bool, obj_en: bool| {
            let (base_end, base_hb) = mode3_dots(&[], 0, false, cgb, obj_en);
            let (end, hb) = mode3_dots(&[(16, 8)], 0, false, cgb, obj_en);
            (end - base_end, hb - base_hb)
        };
        assert_eq!(cost(true, false), cost(true, true), "a Color fetches the object either way");
        assert_eq!(cost(true, false), (11, 11), "and mode 3 is eleven dots longer for it");
        assert_eq!(cost(false, false), (0, 0), "a DMG skips the fetch, so it costs nothing");
        assert_eq!(cost(false, true), (11, 11));
    }

    /// WX 167 never starts the window at all: it would need a position of 161.
    #[test]
    fn wx_167_never_starts_the_window() {
        let mut p = window_machine();
        p.wx = 167;
        for _ in 0..LINE * 3 {
            p.tick();
        }
        assert!(p.frame[..W * 3].iter().all(|c| *c == SHADES[1]), "every line is background");
    }

    /// Line 144's mode 2 STAT interrupt against VBlank: the scan that will not happen is still
    /// asked for as the line starts, three dots ahead of VBlank and so in the M-cycle before it,
    /// and again with VBlank itself, long before the CPU could have answered the first. Nothing
    /// else asks for it from line 143's own to the end of line 144. (Mooneye's vblank_stat_intr-GS
    /// and -C time the same thing from the CPU's side.)
    #[test]
    fn line_144s_mode_2_interrupt_comes_just_before_vblank_and_only_there() {
        for cgb_hardware in [false, true] {
            let mut p = Ppu { lcdc: 0x80, cgb_hardware, ..Ppu::default() };
            p.write_stat(0x20); // STAT bit 5: mode 2 only
            while !(p.ly == 143 && p.dot == 8) {
                p.tick();
            }
            let (mut stat, mut vblank) = (Vec::new(), Vec::new());
            for _ in 0..LINE * 2 - 8 {
                let at = (p.ly, p.dot);
                let irq = p.tick();
                if irq.stat {
                    stat.push(at);
                }
                if irq.vblank {
                    vblank.push(at);
                }
            }
            assert_eq!(stat, [(144, 2), (144, 5)], "Color {cgb_hardware}");
            assert_eq!(vblank, [(144, 5)], "Color {cgb_hardware}");
        }
    }

    /// A PPU with two rows written, for the OAM corruption formulas.
    fn oam_two_rows() -> Ppu {
        let mut p = Ppu::default();
        // Row 4: word0 0x5678, word1 0x1111, word2 0x9ABC, word3 0x2222.
        // Row 5: word0 0x1234, word1 0x3333, word2 0x4444, word3 0x5555.
        for (row, words) in [(4, [0x5678u16, 0x1111, 0x9ABC, 0x2222]), (5, [0x1234, 0x3333, 0x4444, 0x5555])] {
            for (w, v) in words.into_iter().enumerate() {
                p.set_oam_word(row, w, v);
            }
        }
        p
    }

    fn row_words(p: &Ppu, row: usize) -> [u16; 4] {
        [p.oam_word(row, 0), p.oam_word(row, 1), p.oam_word(row, 2), p.oam_word(row, 3)]
    }

    /// The DMG Mode-2 OAM corruption bug's own formulas (Pan Docs, "OAM Corruption Bug").
    #[test]
    fn oam_corruption_write_and_read_follow_their_formulas() {
        let mut p = oam_two_rows();
        p.corrupt_oam(5, false, true);
        // Write: ((a ^ c) & (b ^ c)) ^ c = 0x123C; the last three words copy down from row 4.
        assert_eq!(row_words(&p, 5), [0x123C, 0x1111, 0x9ABC, 0x2222]);
        assert_eq!(row_words(&p, 4), [0x5678, 0x1111, 0x9ABC, 0x2222], "the preceding row is untouched");

        let mut p = oam_two_rows();
        p.corrupt_oam(5, true, false);
        // Read: b | (a & c) = 0x567C; the last three words copy down, as for a write.
        assert_eq!(row_words(&p, 5), [0x567C, 0x1111, 0x9ABC, 0x2222]);
    }

    #[test]
    fn oam_corruption_never_touches_the_first_row() {
        let mut p = oam_two_rows();
        p.corrupt_oam(0, true, true);
        p.corrupt_oam(0, true, false);
        p.corrupt_oam(0, false, true);
        assert_eq!(row_words(&p, 4), [0x5678, 0x1111, 0x9ABC, 0x2222]);
        assert_eq!(row_words(&p, 5), [0x1234, 0x3333, 0x4444, 0x5555]);
    }

    #[test]
    fn oam_corruption_read_and_write_copies_the_preceding_row() {
        let mut p = Ppu::default();
        // Row 3 word0 0x0F0F, row 4 [0x3333, 0x1111, 0x5555, 0x2222], row 5 [0x00FF, ...].
        p.set_oam_word(3, 0, 0x0F0F);
        for (w, v) in [0x3333u16, 0x1111, 0x5555, 0x2222].into_iter().enumerate() {
            p.set_oam_word(4, w, v);
        }
        for (w, v) in [0x00FFu16, 0x4444, 0x6666, 0x7777].into_iter().enumerate() {
            p.set_oam_word(5, w, v);
        }
        p.corrupt_oam(5, true, true);
        // The complex pattern: row 4's word0 becomes (b & (a | c | d)) | (a & c & d) = 0x1337,
        // then row 4 is copied to rows 5 and 3, and the read corruption after it changes nothing.
        let expect = [0x1337u16, 0x1111, 0x5555, 0x2222];
        assert_eq!(row_words(&p, 4), expect);
        assert_eq!(row_words(&p, 5), expect);
        assert_eq!(row_words(&p, 3), expect);
    }

    #[test]
    fn oam_corruption_read_and_write_falls_back_to_a_read_outside_rows_4_to_18() {
        // Row 19: the complex pattern does not happen, but the read corruption still does.
        let mut p = Ppu::default();
        for (w, v) in [0x5678u16, 0x1111, 0x9ABC, 0x2222].into_iter().enumerate() {
            p.set_oam_word(18, w, v);
        }
        for (w, v) in [0x1234u16, 0x3333, 0x4444, 0x5555].into_iter().enumerate() {
            p.set_oam_word(19, w, v);
        }
        p.corrupt_oam(19, true, true);
        assert_eq!(row_words(&p, 19), [0x567C, 0x1111, 0x9ABC, 0x2222], "a plain read corruption");
        assert_eq!(row_words(&p, 17), [0, 0, 0, 0], "two rows before is untouched");
    }
}

