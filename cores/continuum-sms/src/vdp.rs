//! The Master System's picture chip (the 315-5124 VDP and its successors): for now its ports,
//! registers, memory, counters and interrupts, which is everything a program can see of it
//! without looking at the screen. Drawing comes next.
//!
//! Written from Charles MacDonald's "Sega Master System VDP documentation" (SMS Power,
//! Development: "VDP documentation") and the SMS Power pages on the V counter and the line
//! interrupt.

use serde::{Deserialize, Serialize};

/// CPU cycles in a line (the Z80 runs at the picture chip's clock divided by 3, and a line is 342
/// of the chip's pixel clocks, so 228 CPU cycles).
pub const LINE_CYCLES: u32 = 228;
/// Lines in a frame: 262 on a 60 Hz console, 313 on a 50 Hz one.
pub const LINES_NTSC: u16 = 262;
pub const LINES_PAL: u16 = 313;
/// Pixels in a line of the picture.
pub const WIDTH: usize = 256;

/// The TMS9918's sixteen colours (0 is see-through, shown as black), as commonly measured from
/// its video output (the values MAME and openMSX use for the TMS9918A).
fn yes() -> bool {
    true
}

/// The H counter, one value a CPU cycle through a line, as FluBBa's VDP test lists it from a
/// Master System (testmain.asm, HCounterValues).
const H_COUNTER: [u8; 228] = [
    0x00, 0x01, 0x02, 0x02, 0x03, 0x04, 0x05, 0x05, 0x06, 0x07, 0x08, 0x08, 0x09, 0x0A, 0x0B, 0x0B, 0x0C, 0x0D, 0x0E,
    0x0E, 0x0F, 0x10, 0x11, 0x11, 0x12, 0x13, 0x14, 0x14, 0x15, 0x16, 0x17, 0x17, 0x18, 0x19, 0x1A, 0x1A, 0x1B, 0x1C,
    0x1D, 0x1D, 0x1E, 0x1F, 0x20, 0x20, 0x21, 0x22, 0x23, 0x23, 0x24, 0x25, 0x26, 0x26, 0x27, 0x28, 0x29, 0x29, 0x2A,
    0x2B, 0x2C, 0x2C, 0x2D, 0x2E, 0x2F, 0x2F, 0x30, 0x31, 0x32, 0x32, 0x33, 0x34, 0x35, 0x35, 0x36, 0x37, 0x38, 0x38,
    0x39, 0x3A, 0x3B, 0x3B, 0x3C, 0x3D, 0x3E, 0x3E, 0x3F, 0x40, 0x41, 0x41, 0x42, 0x43, 0x44, 0x44, 0x45, 0x46, 0x47,
    0x47, 0x48, 0x49, 0x4A, 0x4A, 0x4B, 0x4C, 0x4D, 0x4D, 0x4E, 0x4F, 0x50, 0x50, 0x51, 0x52, 0x53, 0x53, 0x54, 0x55,
    0x56, 0x56, 0x57, 0x58, 0x59, 0x59, 0x5A, 0x5B, 0x5C, 0x5C, 0x5D, 0x5E, 0x5F, 0x5F, 0x60, 0x61, 0x62, 0x62, 0x63,
    0x64, 0x65, 0x65, 0x66, 0x67, 0x68, 0x68, 0x69, 0x6A, 0x6B, 0x6B, 0x6C, 0x6D, 0x6E, 0x6E, 0x6F, 0x70, 0x71, 0x71,
    0x72, 0x73, 0x74, 0x74, 0x75, 0x76, 0x77, 0x77, 0x78, 0x79, 0x7A, 0x7A, 0x7B, 0x7C, 0x7D, 0x7D, 0x7E, 0x7F, 0x80,
    0x80, 0x81, 0x82, 0x83, 0x83, 0x84, 0x85, 0x86, 0x86, 0x87, 0x88, 0x89, 0x89, 0x8A, 0x8B, 0x8C, 0x8C, 0x8D, 0x8E,
    0x8F, 0x8F, 0x90, 0x91, 0x92, 0x92, 0x93, 0xE9, 0xEA, 0xEA, 0xEB, 0xEC, 0xED, 0xED, 0xEE, 0xEF, 0xF0, 0xF0, 0xF1,
    0xF2, 0xF3, 0xF3, 0xF4, 0xF5, 0xF6, 0xF6, 0xF7, 0xF8, 0xF9, 0xF9, 0xFA, 0xFB, 0xFC, 0xFC, 0xFD, 0xFE, 0xFF, 0xFF,
];
/// Where in `H_COUNTER` a line starts.
const H_AT_LINE_START: usize = 212;

pub const TMS_RGB: [u32; 16] = [
    0x000000, 0x000000, 0x21C842, 0x5EDC78, 0x5455ED, 0x7D76FC, 0xD4524D, 0x42EBF5,
    0xFC5554, 0xFF7978, 0xD4C154, 0xE6CE80, 0x21B03B, 0xC95BBA, 0xCCCCCC, 0xFFFFFF,
];

/// What a Master System's own picture chip shows for the sixteen TMS9918 colours, as entries of
/// its six-bit palette (two bits each of blue, green, red): it has no TMS colour table of its own
/// and uses these fixed ones, so SG-1000 games look different on it (SMS Power, "Palette").
const SMS_TMS: [u8; 16] = [0x00, 0x00, 0x08, 0x0C, 0x10, 0x30, 0x01, 0x3C, 0x02, 0x03, 0x05, 0x0F, 0x04, 0x33, 0x15, 0x3F];

#[derive(Clone, Serialize, Deserialize)]
pub struct Vdp {
    pub vram: Vec<u8>,
    pub cram: Vec<u8>,
    pub regs: [u8; 16],
    /// The control port's address and code, and whether its first byte has come.
    pub addr: u16,
    pub code: u8,
    latch: bool,
    first: u8,
    /// What a data-port read returns: the byte read ahead of it.
    buffer: u8,
    /// Status: frame interrupt pending (bit 7), sprite overflow (6), sprite collision (5).
    pub status: u8,
    /// The line interrupt is pending.
    pub line_irq: bool,
    /// A sprite collision on this line, which the status register shows from this cycle of the
    /// line on (when the beam reaches it).
    #[serde(default)]
    col_at: Option<u32>,
    /// Flags of the next line's start already read (and so cleared) by a read that came in the
    /// last cycles of this line (see `read_status_at`).
    #[serde(default)]
    taken_next: u8,
    /// The line counter, reloaded from register 10.
    counter: u8,
    /// The line being drawn, 0 at the top of the picture.
    pub line: u16,
    pub pal: bool,
    /// A Game Gear's: 64 bytes of colour memory, two to a colour (4 bits each of red, green and
    /// blue), written a pair at a time, and a 160x144 window of the picture on its screen.
    #[serde(default)]
    /// A Game Gear's picture is handed over whole, not as its screen's window (a setting).
    #[serde(skip)]
    pub gg_full: bool,
    pub gg: bool,
    /// An SG-1000's TMS9918: none of the Master System's mode 4, taller modes or line interrupt.
    #[serde(default)]
    pub tms: bool,
    /// The TMS9918 modes show the Master System chip's fixed colours rather than the TMS9918's
    /// own (a setting; Auto has them on a Master System, as the real one).
    #[serde(skip)]
    pub sms_tms_colours: bool,
    /// A Game Gear in the TMS9918 modes: each colour number is a colour memory entry, which the
    /// game has to set itself (black otherwise), as on the real one (SMS Power, "Palette").
    #[serde(skip)]
    pub tms_from_cram: bool,
    /// The first Master System's picture chip (315-5124), with its differences from the Master
    /// System II's (SMS Power, "VDP differences"): no 224- or 240-line picture, bit 0 of register
    /// 2 masking the name table's address bit 10, and only the first four sprites on a line
    /// stretched sideways when sprites are zoomed.
    #[serde(default)]
    pub sms1: bool,
    /// The border a TV shows round the picture, in the colour of register 7 (a setting): 0 none,
    /// 1 above and below, 2 all round.
    #[serde(skip)]
    pub borders: u8,
    /// The border colour at the start of each line of the frame, for `borders`.
    #[serde(skip)]
    border_rows: Vec<u32>,
    /// Draw only as many sprites a line as the console can (a setting; not saved).
    #[serde(skip, default = "yes")]
    pub sprite_limit: bool,
    #[serde(default)]
    cram_latch: u8,
    /// The vertical scroll, taken from register 9 once a frame, at its top.
    #[serde(default)]
    vscroll: u8,
    /// The picture, 256 pixels a line, XRGB8888, as many lines as the mode shows.
    #[serde(skip)]
    pub frame: Vec<u32>,
    /// The line of the Master System's own mode being drawn (`draw_up_to`). Never part-way at the
    /// end of a frame, so not in a save state.
    #[serde(skip)]
    beam: Option<Box<Beam>>,
}

/// A line part-way through being drawn: what the chip takes at its start, and how far it is.
#[derive(Clone)]
struct Beam {
    line: u16,
    /// The picture is on for this line, and its sideways scroll.
    on: bool,
    hscroll: u8,
    /// The sprites, looked up as the line starts: each pixel's colour and whether one is there.
    sprites: ([u8; WIDTH], [bool; WIDTH]),
    /// Pixels drawn so far.
    x: usize,
}

/// The CPU cycle of a line at which its first pixel is drawn, by where the beam is when sprites
/// meet (`sprite_line`): pixel x at H count x / 2 + 6, and H count 0 at cycle 16. Three pixels
/// every two cycles from there.
const FIRST_PIXEL: u32 = 24;

impl Default for Vdp {
    fn default() -> Vdp {
        Vdp {
            vram: vec![0; 0x4000],
            cram: vec![0; 32],
            regs: [0x36, 0x80, 0xFF, 0xFF, 0xFF, 0xFF, 0xFB, 0x00, 0x00, 0x00, 0xFF, 0, 0, 0, 0, 0],
            addr: 0,
            code: 0,
            latch: false,
            first: 0,
            buffer: 0,
            status: 0,
            line_irq: false,
            col_at: None,
            taken_next: 0,
            counter: 0xFF,
            line: 0,
            pal: false,
            gg: false,
            gg_full: false,
            sms_tms_colours: false,
            tms_from_cram: false,
            sms1: false,
            borders: 0,
            border_rows: Vec::new(),
            tms: false,
            sprite_limit: true,
            cram_latch: 0,
            vscroll: 0,
            frame: vec![0; WIDTH * 240],
            beam: None,
        }
    }
}

impl Vdp {
    /// The H counter `cycle` CPU cycles into the line: three of the chip's pixel clocks for every
    /// two CPU cycles, halved, so it counts $00 to $93 and jumps to $E9 to $FF (`H_COUNTER`), and
    /// it reads $F4 where the line starts and the V counter changes (FluBBa's VDP test read-me).
    pub fn h_counter(&self, cycle: u32) -> u8 {
        H_COUNTER[(cycle as usize + H_AT_LINE_START) % H_COUNTER.len()]
    }

    /// Makes this a Game Gear's picture chip.
    pub fn set_game_gear(&mut self) {
        self.gg = true;
        self.cram = vec![0; 64];
    }

    /// The picture as the screen shows it: all of it on a Master System, the middle 160x144 on a
    /// Game Gear. Returns (width, height).
    pub fn shown(&self, out: &mut Vec<u32>) -> (usize, usize) {
        out.clear();
        if self.gg && !self.gg_full {
            for y in 24..168 {
                out.extend_from_slice(&self.frame[y * WIDTH + 48..y * WIDTH + 208]);
            }
            return (160, 144);
        }
        let h = usize::from(self.height());
        if self.borders == 0 || self.gg {
            out.extend_from_slice(&self.frame[..h * WIDTH]);
            return (WIDTH, h);
        }
        let (top, bottom) = self.border_lines();
        let (left, right) = if self.borders == 2 { Self::SIDE_BORDERS } else { (0, 0) };
        let n = usize::from(self.lines());
        let at = |l: usize| self.border_rows.get(l % n.max(1)).copied().unwrap_or(0);
        let w = left + WIDTH + right;
        // The top border is the end of the frame before (the lines just before line 0).
        for i in 0..top {
            out.extend(std::iter::repeat_n(at(n + i - top), w));
        }
        for y in 0..h {
            let c = at(y);
            out.extend(std::iter::repeat_n(c, left));
            out.extend_from_slice(&self.frame[y * WIDTH..(y + 1) * WIDTH]);
            out.extend(std::iter::repeat_n(c, right));
        }
        for i in 0..bottom {
            out.extend(std::iter::repeat_n(at(h + i), w));
        }
        (w, top + h + bottom)
    }

    /// Lines in a frame.
    pub fn lines(&self) -> u16 {
        if self.pal { LINES_PAL } else { LINES_NTSC }
    }

    /// The picture's height: 192 lines, or 224 or 240 in the Master System II's taller modes.
    pub fn height(&self) -> u16 {
        if self.tms || self.sms1 {
            return 192;
        }
        let m = (self.regs[0] & 0x06) | (self.regs[1] & 0x18);
        match m {
            0x16 => 224,
            0x0E => 240,
            _ => 192,
        }
    }

    /// The V counter as a program reads it (port $7E): the line, folded back where the count
    /// skips, so it never passes $FF (the jumps are the documented ones for each height).
    pub fn v_counter(&self) -> u8 {
        self.v_counter_of(self.line)
    }

    /// The V counter on line `l`.
    pub fn v_counter_of(&self, l: u16) -> u8 {
        let (top, jump_to) = match (self.pal, self.height()) {
            (false, 224) => (0xEA, 0xE5),
            (false, 240) => (0xFF, 0x00),
            (false, _) => (0xDA, 0xD5),
            (true, 224) => (0x102, 0xCA),
            (true, 240) => (0x10A, 0xD2),
            (true, _) => (0xF2, 0xBA),
        };
        if l <= top {
            l as u8
        } else {
            (jump_to + (l - top - 1)) as u8
        }
    }

    pub fn write_control(&mut self, v: u8) {
        if !self.latch {
            self.first = v;
            self.addr = (self.addr & 0x3F00) | u16::from(v);
            self.latch = true;
            return;
        }
        self.latch = false;
        self.addr = u16::from(v & 0x3F) << 8 | u16::from(self.first);
        self.code = v >> 6;
        match self.code {
            0 => {
                // A read: the first byte is fetched straight away.
                self.buffer = self.vram[usize::from(self.addr)];
                self.addr = (self.addr + 1) & 0x3FFF;
            }
            2 => {
                let r = usize::from(v & 0x0F);
                self.regs[r] = self.first;
            }
            _ => {}
        }
    }

    pub fn write_data(&mut self, v: u8) {
        self.latch = false;
        if self.code == 3 && self.gg {
            // The even byte waits; the odd one writes the pair.
            let a = usize::from(self.addr) & 0x3F;
            if a & 1 == 0 {
                self.cram_latch = v;
            } else {
                self.cram[a - 1] = self.cram_latch;
                self.cram[a] = v & 0x0F;
            }
        } else if self.code == 3 {
            let n = self.cram.len();
            self.cram[usize::from(self.addr) % n] = v;
        } else {
            self.vram[usize::from(self.addr)] = v;
        }
        // Writing the data port also leaves the byte in the read buffer.
        self.buffer = v;
        self.addr = (self.addr + 1) & 0x3FFF;
    }

    pub fn read_data(&mut self) -> u8 {
        self.latch = false;
        let v = self.buffer;
        self.buffer = self.vram[usize::from(self.addr)];
        self.addr = (self.addr + 1) & 0x3FFF;
        v
    }

    /// Reading the status port clears it and the interrupts it raised.
    pub fn read_status(&mut self) -> u8 {
        self.read_status_at(LINE_CYCLES - 1)
    }

    /// The status register read `t` cycles into the line (`t` may run into the next line: an IN
    /// that starts at the end of a line reads at the start of the next). Flags appear when the
    /// beam makes them, as FluBBa's VDP test measures: a collision where the sprites meet, and
    /// the frame flag and the next line's sprite overflow as the V counter moves on (a read
    /// whose I/O cycle lands there sees them).
    pub fn read_status_at(&mut self, t: u32) -> u8 {
        let mut v = self.status;
        if let Some(c) = self.col_at {
            if t >= c {
                v |= 0x20;
                self.col_at = None;
            }
        }
        if t >= LINE_CYCLES {
            let next = self.next_line_flags() & !self.taken_next;
            v |= next;
            self.taken_next |= next;
        }
        self.latch = false;
        self.status = 0;
        self.line_irq = false;
        v | 0x1F
    }

    /// The flags the start of the next line sets: the frame flag after the picture's last line,
    /// and the overflow of nine sprites on the next line of the picture.
    fn next_line_flags(&self) -> u8 {
        let next = (self.line + 1) % self.lines();
        let h = self.height();
        let mut f = 0;
        if next == h + 1 {
            f |= 0x80;
        }
        if next < h && !self.tms && self.regs[0] & 0x04 != 0 && self.sprites_on(next as u8) > 8 {
            f |= 0x40;
        }
        f
    }

    /// How many sprites (up to nine) the Master System's mode lists for the line whose V counter
    /// is `vc`: sprites are looked for on every line of the picture, the screen on or off.
    fn sprites_on(&self, vc: u8) -> usize {
        let tall = self.height() > 192;
        let sat = usize::from(self.regs[5] & 0x7E) << 7;
        let size: u16 = if self.regs[1] & 0x02 != 0 { 16 } else { 8 };
        let zoom: u16 = if self.regs[1] & 0x01 != 0 { 2 } else { 1 };
        let mut n = 0;
        for i in 0..64 {
            let y = self.vram[sat + i];
            if y == 0xD0 && !tall {
                break;
            }
            if u16::from(vc.wrapping_sub(y.wrapping_add(1))) < size * zoom {
                n += 1;
                if n > 8 {
                    break;
                }
            }
        }
        n
    }

    /// The interrupt line to the Z80: a frame interrupt with register 1 bit 5 on, or a line
    /// interrupt with register 0 bit 4 on.
    /// The interrupt line `cycle` cycles into the line: the line interrupt reaches the Z80 one
    /// cycle after the line starts (FluBBa's "Line IRQ HCount", which a HALT's four-cycle steps
    /// make exact: it passes at one cycle and at no other from 0 to 4).
    pub fn irq_at(&self, cycle: u32) -> bool {
        (self.status & 0x80 != 0 && self.regs[1] & 0x20 != 0)
            || (cycle >= 1 && !self.tms && self.line_irq && self.regs[0] & 0x10 != 0)
    }

    pub fn irq(&self) -> bool {
        (self.status & 0x80 != 0 && self.regs[1] & 0x20 != 0) || (!self.tms && self.line_irq && self.regs[0] & 0x10 != 0)
    }

    /// The start of a line: the line counter counts down through the picture and the line after
    /// it, and is reloaded from register 10 everywhere else; the frame interrupt comes on the
    /// line after the last of the picture.
    pub fn start_line(&mut self, line: u16) {
        self.draw_up_to(LINE_CYCLES);
        self.line = line;
        let h = self.height();
        if line <= h {
            let (c, under) = self.counter.overflowing_sub(1);
            self.counter = c;
            if under {
                self.counter = self.regs[10];
                self.line_irq = true;
            }
        } else {
            self.counter = self.regs[10];
        }
        // A collision seen by this line's reads, and the next-line flags a late read did not
        // already take.
        if self.col_at.take().is_some() {
            self.status |= 0x20;
        }
        let taken = std::mem::take(&mut self.taken_next);
        if line == h + 1 && taken & 0x80 == 0 {
            self.status |= 0x80;
        }
        if line < h && !self.tms && self.regs[0] & 0x04 != 0 && taken & 0x40 == 0 && self.sprites_on(line as u8) > 8 {
            self.status |= 0x40;
        }
        if line == 0 {
            self.vscroll = self.regs[9];
        }
        if line < h {
            self.draw_line(line);
        } else if !self.tms && self.regs[0] & 0x04 != 0 && self.regs[1] & 0x40 != 0 {
            // The border below and above the picture: sprites are still drawn there, unseen,
            // and still collide (FluBBa's test: "Offscreen Y, col" on a Master System).
            let vc = self.v_counter_of(line);
            self.sprite_line(vc);
        }
        if self.borders > 0 {
            let n = usize::from(self.lines());
            if self.border_rows.len() != n {
                self.border_rows = vec![0; n];
            }
            self.border_rows[usize::from(line) % n] = self.backdrop();
        }
    }

    /// The border colour, register 7's low four bits in whichever mode is on.
    fn backdrop(&self) -> u32 {
        let i = usize::from(self.regs[7] & 15);
        if !self.tms && self.regs[0] & 0x04 != 0 {
            return self.colour(16 + i);
        }
        if self.tms_from_cram {
            self.colour(i)
        } else if self.sms_tms_colours {
            let level = |v: u8| u32::from(v & 3) * 85;
            let c = SMS_TMS[i];
            level(c) << 16 | level(c >> 2) << 8 | level(c >> 4)
        } else {
            TMS_RGB[i]
        }
    }

    /// Lines of border above and below the picture on a TV (Charles MacDonald's VDP document:
    /// the NTSC and PAL breakdown of each mode). The picture with them is 243 lines at 60 Hz and
    /// 294 at 50 Hz in every mode, except 240 lines at 60 Hz, which has none.
    pub fn border_lines(&self) -> (usize, usize) {
        match (self.pal, self.height()) {
            (false, 224) => (11, 8),
            (false, 240) => (0, 0),
            (true, 224) => (38, 32),
            (true, 240) => (30, 24),
            (true, _) => (54, 48),
            _ => (27, 24),
        }
    }

    /// Dots of border left and right of the picture.
    pub const SIDE_BORDERS: (usize, usize) = (13, 15);

    /// A colour from colour memory: the Master System's six bits, two each of blue, green and red.
    fn colour(&self, index: usize) -> u32 {
        if self.gg {
            let i = (index & 31) * 2;
            let (lo, hi) = (self.cram[i], self.cram[i + 1]);
            let level = |v: u8| u32::from(v & 15) * 17;
            return level(lo) << 16 | level(lo >> 4) << 8 | level(hi);
        }
        let c = self.cram[index & 31];
        let level = |v: u8| u32::from(v & 3) * 85;
        level(c) << 16 | level(c >> 2) << 8 | level(c >> 4)
    }

    /// Starts a line of the picture. The Master System's own mode (mode 4) is drawn as the beam
    /// goes (`draw_up_to`), so a colour or scroll table changed part-way along shows from there on;
    /// whether the picture is on, the sideways scroll and the sprites are taken as the line starts.
    fn draw_line(&mut self, line: u16) {
        if self.tms || self.regs[0] & 0x04 == 0 {
            self.draw_tms_line(line);
            return;
        }
        let on = self.regs[1] & 0x40 != 0;
        let sprites = if on { self.sprite_line(line as u8) } else { ([0; WIDTH], [false; WIDTH]) };
        self.beam = Some(Box::new(Beam { line, on, hscroll: self.regs[8], sprites, x: 0 }));
    }

    /// Draws the line now running as far as the beam has come `cycle` cycles into it. Called
    /// before anything a game can change mid-line changes.
    pub fn draw_up_to(&mut self, cycle: u32) {
        let Some(mut beam) = self.beam.take() else { return };
        let to = if cycle >= LINE_CYCLES { WIDTH } else { (cycle.saturating_sub(FIRST_PIXEL) as usize * 3 / 2).min(WIDTH) };
        if to > beam.x {
            self.draw_pixels(&beam, to);
            beam.x = to;
        }
        if beam.x < WIDTH {
            self.beam = Some(beam);
        }
    }

    /// Pixels `beam.x` to `to` of a line: the background with its scrolling, flips, second palette
    /// and priority, and the sprites. From Charles MacDonald's VDP documentation, "Mode 4".
    fn draw_pixels(&mut self, beam: &Beam, to: usize) {
        let (line, at) = (beam.line, usize::from(beam.line) * WIDTH);
        if self.frame.len() < WIDTH * 240 {
            self.frame.resize(WIDTH * 240, 0);
        }
        let backdrop = self.colour(16 + usize::from(self.regs[7] & 15));
        if !beam.on {
            self.frame[at + beam.x..at + to].fill(backdrop);
            return;
        }
        let tall = self.height() > 192;
        let names = if tall {
            (usize::from(self.regs[2] & 0x0C) << 10) | 0x0700
        } else {
            usize::from(self.regs[2] & 0x0E) << 10
        };
        let rows = if tall { 256 } else { 224 };
        let hs = if self.regs[0] & 0x40 != 0 && line < 16 { 0 } else { usize::from(beam.hscroll) };
        // The first model's address lines, masked by registers its successors ignore (SMS Power,
        // "VDP differences"): register 3 for a tile's first two bitplanes, register 4 for the rest.
        let masks = if self.sms1 {
            (usize::from(self.regs[3]) << 1 | 1, usize::from(self.regs[4] & 7) << 6 | 0x3F)
        } else {
            (0x1FF, 0x1FF)
        };
        // The chip fetches 32 columns of tiles, the first one's left edge `fine` pixels in.
        let fine = hs & 7;
        let mut col = usize::MAX;
        let (mut planes, mut second, mut in_front) = ([0u8; 4], 0u8, false);
        for x in beam.x..to {
            let (c, front) = if x < fine {
                // Ahead of the first column there is no tile: colour 0, of the palette that a bit
                // of tile $100 happens to pick (SMS Power, "leftmost pixels when scrolling").
                (if self.leftmost_bit(line) { 16 } else { 0 }, false)
            } else {
                let px = (x - fine) % 8;
                if col != (x - fine) / 8 {
                    col = (x - fine) / 8;
                    let (entry, sy) = self.name_entry(names, rows, line, hs, col);
                    let tile = usize::from(entry & 0x1FF);
                    let ty = usize::from(if entry & 0x400 != 0 { 7 - sy % 8 } else { sy % 8 });
                    for (p, byte) in planes.iter_mut().enumerate() {
                        let mask = if p < 2 { masks.0 } else { masks.1 };
                        *byte = self.vram[((tile & mask) * 32 + ty * 4 + p) & 0x3FFF];
                        if entry & 0x200 != 0 {
                            *byte = byte.reverse_bits();
                        }
                    }
                    second = if entry & 0x800 != 0 { 16 } else { 0 };
                    in_front = entry & 0x1000 != 0;
                }
                let c = planes.iter().enumerate().fold(0, |c, (p, b)| c | (b >> (7 - px) & 1) << p);
                (c | second, in_front && c != 0)
            };
            self.frame[at + x] = if x < 8 && self.regs[0] & 0x20 != 0 {
                // The leftmost eight pixels in the backdrop colour.
                backdrop
            } else if beam.sprites.1[x] && !front {
                self.colour(usize::from(beam.sprites.0[x]))
            } else {
                self.colour(usize::from(c))
            };
        }
    }

    /// The name table's entry for column `col` of the 32 fetched on `line`, and the row of the
    /// scrolled picture it is on. The last eight columns stay put when register 0 bit 7 asks.
    fn name_entry(&self, names: usize, rows: u16, line: u16, hs: usize, col: usize) -> (u16, u16) {
        let vs = if self.regs[0] & 0x80 != 0 && col >= 24 { 0 } else { self.vscroll };
        let sy = (line + u16::from(vs)) % rows;
        let mut at = names + (usize::from(sy / 8) * 32 + ((col + 32 - hs / 8) & 31)) * 2;
        if self.sms1 && self.regs[2] & 1 == 0 {
            at &= !0x400;
        }
        (u16::from(self.vram[at & 0x3FFF]) | u16::from(self.vram[(at + 1) & 0x3FFF]) << 8, sy)
    }

    /// Whether the pixels ahead of the first column use the second palette: the fifth pixel of
    /// tile $100's second bitplane, on the row before this line's.
    fn leftmost_bit(&self, line: u16) -> bool {
        let row = usize::from(line.wrapping_add(u16::from(self.vscroll)).wrapping_sub(1) & 7);
        self.vram[0x2000 + row * 4 + 1] & 0x08 != 0
    }

    /// The sprites on the line whose V counter is `vc`: the first eight in table order (all of
    /// them with the limit off), the first drawn winning a pixel. Returns each pixel's sprite
    /// colour (16-31) and whether a sprite is there; a collision is noted with the cycle of the
    /// line at which the beam reaches it, six H counts past the pixel (FluBBa's VDP test).
    fn sprite_line(&mut self, vc: u8) -> ([u8; WIDTH], [bool; WIDTH]) {
        let tall = self.height() > 192;
        let sat = usize::from(self.regs[5] & 0x7E) << 7;
        let size = if self.regs[1] & 0x02 != 0 { 16 } else { 8 };
        let zoom = if self.regs[1] & 0x01 != 0 { 2 } else { 1 };
        let mut spr = [0u8; WIDTH];
        let mut taken = [false; WIDTH];
        let mut found = 0;
        let mut first_hit: Option<usize> = None;
        for n in 0..64 {
            let y = self.vram[sat + n];
            if y == 0xD0 && !tall {
                break;
            }
            let dy = i32::from(vc.wrapping_sub(y.wrapping_add(1)));
            if dy >= size * zoom {
                continue;
            }
            if found == 8 && self.sprite_limit {
                break;
            }
            found += 1;
            // The first model stretches only the first four sideways (all of them down).
            let wide = if self.sms1 && found > 4 { 1 } else { zoom };
            // The first model's table address and tile numbers are masked by registers 5 and 6.
            let table = if self.sms1 && self.regs[5] & 1 == 0 { sat } else { sat + 0x80 };
            let tiles = if self.sms1 { self.regs[6] << 6 | 0x3F } else { 0xFF };
            let x0 = i32::from(self.vram[table + n * 2]) - if self.regs[0] & 0x08 != 0 { 8 } else { 0 };
            let mut tile = usize::from(self.vram[table + 1 + n * 2] & tiles) | usize::from(self.regs[6] & 0x04) << 6;
            if size == 16 {
                tile &= !1;
            }
            let ty = (dy / zoom) as usize;
            let tile = tile + ty / 8;
            for px in 0..8 * wide {
                let x = x0 + px;
                if !(0..WIDTH as i32).contains(&x) {
                    continue;
                }
                let c = self.tile_pixel(tile, ty % 8, (px / wide) as usize);
                if c == 0 {
                    continue;
                }
                let x = x as usize;
                if taken[x] {
                    // Not under the masked left column.
                    if x < 8 && self.regs[0] & 0x20 != 0 {
                        continue;
                    }
                    first_hit = Some(first_hit.map_or(x, |f| f.min(x)));
                    continue;
                }
                taken[x] = true;
                spr[x] = 16 + c;
            }
        }
        if let Some(x) = first_hit {
            // Seen from the second cycle of H count x / 2 + 6: FluBBa's test has sprites meet at
            // x 131 and reads $47 twice, the flag clear the first time and set the second.
            let target = (x / 2 + 6) as u8;
            let at = (0..LINE_CYCLES).find(|c| {
                let h = self.h_counter(*c);
                h >= target && h <= 0x93
            });
            self.col_at = Some(at.map_or(0, |c| c + 1));
        }
        (spr, taken)
    }

    /// One line of the TMS9918's modes, which the SG-1000 has and the Master System keeps:
    /// graphics I and II, text and multicolour, with up to four sprites a line (the fifth one's
    /// number goes in the status register). From Texas Instruments' TMS9918A data manual
    /// (section 2) and Sean Young's "TMS9918 VDP documentation".
    fn draw_tms_line(&mut self, line: u16) {
        let r = &self.regs;
        let backdrop = usize::from(r[7] & 15);
        let mut idx = [backdrop as u8; WIDTH];
        let (m1, m2, m3) = (r[1] & 0x10 != 0, r[0] & 0x02 != 0, r[1] & 0x08 != 0);
        let names = usize::from(r[2] & 0x0F) << 10;
        let y = usize::from(line);
        if r[1] & 0x40 != 0 {
            if m1 {
                // Text: 40 characters of 6 pixels, inside an 8-pixel border each side.
                let (fg, bg) = (r[7] >> 4, r[7] & 15);
                for col in 0..40 {
                    let name = self.vram[(names + (y / 8) * 40 + col) & 0x3FFF];
                    let bits = self.vram[((usize::from(r[4] & 7) << 11) + usize::from(name) * 8 + y % 8) & 0x3FFF];
                    for px in 0..6 {
                        idx[8 + col * 6 + px] = if bits & (0x80 >> px) != 0 { fg } else { bg };
                    }
                }
            } else {
                for col in 0..32 {
                    let name = usize::from(self.vram[(names + (y / 8) * 32 + col) & 0x3FFF]);
                    let (bits, colours) = if m3 {
                        // Multicolour: each name is a 4x4-pixel pair of colours per two rows.
                        let at = (usize::from(r[4] & 7) << 11) + name * 8 + ((y / 8) & 3) * 2 + (y % 8) / 4;
                        (0xF0u8, self.vram[at & 0x3FFF])
                    } else if m2 {
                        // Graphics II: a pattern and colour table each for every third of the screen.
                        let n = (y / 64) * 256 + name;
                        let pat = (usize::from(r[4] & 4) << 11) + (n & (usize::from(r[4] & 3) << 8 | 0xFF)) * 8 + y % 8;
                        let col_at = (usize::from(r[3] & 0x80) << 6) + (n & (usize::from(r[3] & 0x7F) << 3 | 7)) * 8 + y % 8;
                        (self.vram[pat & 0x3FFF], self.vram[col_at & 0x3FFF])
                    } else {
                        // Graphics I: one colour byte for each eight names.
                        let pat = (usize::from(r[4] & 7) << 11) + name * 8 + y % 8;
                        (self.vram[pat & 0x3FFF], self.vram[((usize::from(r[3]) << 6) + name / 8) & 0x3FFF])
                    };
                    for px in 0..8 {
                        let c = if bits & (0x80 >> px) != 0 { colours >> 4 } else { colours & 15 };
                        if c != 0 {
                            idx[col * 8 + px] = c;
                        }
                    }
                }
                self.tms_sprites(line, &mut idx);
            }
        }
        let mut row = [0u32; WIDTH];
        for x in 0..WIDTH {
            let i = usize::from(idx[x] & 15);
            row[x] = if self.tms_from_cram {
                self.colour(i)
            } else if self.sms_tms_colours {
                let level = |v: u8| u32::from(v & 3) * 85;
                let c = SMS_TMS[i];
                level(c) << 16 | level(c >> 2) << 8 | level(c >> 4)
            } else {
                TMS_RGB[i]
            };
        }
        self.put_row(line, &row);
    }

    fn tms_sprites(&mut self, line: u16, idx: &mut [u8; WIDTH]) {
        let sat = usize::from(self.regs[5] & 0x7F) << 7;
        let pats = usize::from(self.regs[6] & 7) << 11;
        let size = if self.regs[1] & 0x02 != 0 { 16 } else { 8 };
        let mag = if self.regs[1] & 0x01 != 0 { 2 } else { 1 };
        let mut taken = [false; WIDTH];
        let mut found = 0;
        for n in 0..32 {
            let at = sat + n * 4;
            let y = self.vram[at & 0x3FFF];
            if y == 0xD0 {
                break;
            }
            let top = if y > 0xD0 { i32::from(y) - 255 } else { i32::from(y) + 1 };
            let dy = i32::from(line) - top;
            if dy < 0 || dy >= size * mag {
                continue;
            }
            if found == 4 {
                if self.status & 0x40 == 0 {
                    self.status = (self.status & 0xE0) | 0x40 | n as u8;
                }
                if self.sprite_limit {
                    break;
                }
            }
            found += 1;
            let attr = self.vram[(at + 3) & 0x3FFF];
            let x0 = i32::from(self.vram[(at + 1) & 0x3FFF]) - if attr & 0x80 != 0 { 32 } else { 0 };
            let mut name = usize::from(self.vram[(at + 2) & 0x3FFF]);
            if size == 16 {
                name &= 0xFC;
            }
            let ry = (dy / mag) as usize;
            for px in 0..size * mag {
                let x = x0 + px;
                if !(0..WIDTH as i32).contains(&x) {
                    continue;
                }
                let cx = (px / mag) as usize;
                // 16x16: four 8x8 patterns, top-left, bottom-left, top-right, bottom-right.
                let byte = pats + name * 8 + (cx / 8) * 16 + ry;
                if self.vram[byte & 0x3FFF] & (0x80 >> (cx % 8)) == 0 {
                    continue;
                }
                let x = x as usize;
                if taken[x] {
                    self.status |= 0x20;
                    continue;
                }
                taken[x] = true;
                if attr & 15 != 0 {
                    idx[x] = attr & 15;
                }
            }
        }
    }

    /// Colour 0-15 of one pixel of a tile: four bitplanes, one byte each per row.
    fn tile_pixel(&self, tile: usize, y: usize, x: usize) -> u8 {
        let at = (tile * 32 + y * 4) & 0x3FFF;
        let bit = 7 - x;
        (0..4).fold(0, |c, p| c | ((self.vram[(at + p) & 0x3FFF] >> bit) & 1) << p)
    }

    fn put_row(&mut self, line: u16, row: &[u32; WIDTH]) {
        let at = usize::from(line) * WIDTH;
        if self.frame.len() < WIDTH * 240 {
            self.frame.resize(WIDTH * 240, 0);
        }
        self.frame[at..at + WIDTH].copy_from_slice(row);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_v_counter_jumps_back_where_the_documents_say() {
        let mut v = Vdp::default();
        let seen: Vec<u8> = (0..LINES_NTSC).map(|l| { v.line = l; v.v_counter() }).collect();
        assert_eq!(seen[0xDA], 0xDA);
        assert_eq!(seen[0xDB], 0xD5);
        assert_eq!(seen[261], 0xFF, "the frame ends on $FF");
    }

    #[test]
    fn a_register_write_and_vram_round_trip() {
        let mut v = Vdp::default();
        v.write_control(0x20);
        v.write_control(0x81);
        assert_eq!(v.regs[1], 0x20);
        v.write_control(0x00);
        v.write_control(0x40 | 0x12);
        v.write_data(0xAB);
        v.write_control(0x00);
        v.write_control(0x12);
        assert_eq!(v.read_data(), 0xAB);
    }

    /// A screen with tile 1 everywhere, tile 1 a single colour-3 dot in its top-left corner,
    /// palette entry 3 bright red.
    fn dotted() -> Vdp {
        let mut v = Vdp::default();
        v.regs[0] = 0x04; // mode 4, the left column not masked
        v.regs[1] = 0x40;
        v.regs[2] = 0xFF; // names at $3800
        v.regs[5] = 0xFF; // sprites at $3F00
        for n in 0..32 * 28 {
            v.vram[0x3800 + n * 2] = 1;
        }
        v.vram[32] = 0x80; // tile 1, row 0, bitplane 0
        v.vram[33] = 0x80; // bitplane 1: colour 3
        v.cram[3] = 0x03;
        v.vram[0x3F00] = 0xD0; // no sprites
        v
    }

    fn px(v: &Vdp, x: usize, y: usize) -> u32 {
        v.frame[y * WIDTH + x]
    }

    /// Runs a whole line.
    fn line(v: &mut Vdp, l: u16) {
        v.start_line(l);
        v.draw_up_to(LINE_CYCLES);
    }

    #[test]
    fn the_background_draws_and_scrolls() {
        let mut v = dotted();
        line(&mut v, 0);
        line(&mut v, 1);
        assert_eq!((px(&v, 0, 0), px(&v, 1, 0), px(&v, 8, 0), px(&v, 0, 1)), (0xFF0000, 0, 0xFF0000, 0));
        v.regs[8] = 3;
        line(&mut v, 0);
        assert_eq!((px(&v, 3, 0), px(&v, 0, 0)), (0xFF0000, 0), "scrolled three pixels right");
        v.regs[9] = 1;
        line(&mut v, 0);
        line(&mut v, 7);
        assert_eq!(px(&v, 3, 7), 0xFF0000, "and a line up (the next row's dot)");
    }

    #[test]
    fn a_sprite_draws_over_the_background_and_flags_overflow_and_collision() {
        let mut v = dotted();
        v.cram[16 + 3] = 0x30; // sprite palette entry 3: blue
        for n in 0..9 {
            v.vram[0x3F00 + n] = 9; // all on line 10
            v.vram[0x3F80 + n * 2] = 100; // all at x = 100
            v.vram[0x3F81 + n * 2] = 1;
        }
        v.vram[0x3F09] = 0xD0;
        line(&mut v, 10);
        assert_eq!(px(&v, 100, 10), 0x0000FF);
        v.regs[0] = 0x24;
        line(&mut v, 0);
        assert_eq!((px(&v, 0, 0), px(&v, 8, 0)), (v.colour(16), 0xFF0000), "the left column masked");
        assert_eq!(v.status & 0x60, 0x60, "nine on one line: overflow; overlapping: collision");
    }

    #[test]
    fn a_game_gear_writes_colours_a_pair_at_a_time_and_shows_the_middle() {
        let mut v = dotted();
        v.set_game_gear();
        v.write_control(0x06);
        v.write_control(0xC0); // colour 3
        v.write_data(0x0F); // red 15, green 0
        assert_eq!(v.cram[6], 0, "nothing until the odd byte");
        v.write_data(0x0F); // blue 15
        assert_eq!((v.cram[6], v.cram[7]), (0x0F, 0x0F));
        for l in 0..192 {
            line(&mut v, l);
        }
        let mut out = Vec::new();
        assert_eq!(v.shown(&mut out), (160, 144));
        // Screen (0, 0) is picture (48, 24): a tile's top-left dot (48 is a multiple of 8).
        assert_eq!(out[0], 0xFF00FF);
        assert_eq!(out[1], 0);
    }

    #[test]
    fn graphics_ii_draws_each_third_from_its_own_tables_and_text_mode_has_a_border() {
        let mut v = Vdp::default();
        v.regs = [0x02, 0x40, 0x0E, 0xFF, 0x03, 0x76, 0x03, 0x01, 0, 0, 0, 0, 0, 0, 0, 0];
        // Names at $3800 all 0; patterns at $0000, colours at $2000, sprites none.
        v.vram[0x3B00] = 0xD0;
        v.vram[0x0000] = 0x80; // third 0, name 0, row 0: one dot
        v.vram[0x2000] = 0xF4; // white on dark blue
        v.vram[0x0800] = 0xFF; // third 1, name 0, row 0: a full row
        v.vram[0x2800] = 0x6F; // dark red on white
        line(&mut v, 0);
        assert_eq!((px(&v, 0, 0), px(&v, 1, 0)), (0xFFFFFF, 0x5455ED));
        line(&mut v, 64);
        assert_eq!((px(&v, 0, 64), px(&v, 7, 64)), (0xD4524D, 0xD4524D));
        // Text: the border is the backdrop (register 7's low half), the first column starts at 8.
        v.regs = [0x00, 0x50, 0x0E, 0, 0x00, 0, 0, 0xF4, 0, 0, 0, 0, 0, 0, 0, 0];
        v.vram[0x3800] = 1;
        v.vram[8] = 0x80;
        line(&mut v, 0);
        assert_eq!((px(&v, 7, 0), px(&v, 8, 0), px(&v, 9, 0)), (0x5455ED, 0xFFFFFF, 0x5455ED));
    }

    #[test]
    fn a_master_system_shows_the_tms_colours_in_its_own_palette() {
        let mut v = Vdp { tms: true, ..Vdp::default() };
        v.regs[1] = 0x40; // graphics I, screen on, nothing drawn: the backdrop
        v.regs[7] = 0x04; // dark blue
        line(&mut v, 0);
        assert_eq!(px(&v, 0, 0), 0x5455ED, "the TMS9918's own dark blue");
        v.sms_tms_colours = true;
        line(&mut v, 0);
        assert_eq!(px(&v, 0, 0), 0x000055, "the Master System's: palette entry $10, blue at level 1 of 3");
    }

    #[test]
    fn the_borders_a_tv_shows_are_the_border_colour_round_the_picture() {
        let mut v = dotted();
        v.borders = 2;
        v.regs[7] = 0x01;
        v.cram[17] = 0x30; // border colour: sprite palette entry 1, blue
        for l in 0..v.lines() {
            line(&mut v, l);
        }
        let mut out = Vec::new();
        let (w, h) = v.shown(&mut out);
        assert_eq!((w, h), (13 + 256 + 15, 27 + 192 + 24), "60 Hz, 192 lines");
        assert_eq!((out[0], out[w * h - 1]), (0x0000FF, 0x0000FF), "corners");
        assert_eq!(out[27 * w + 13], 0xFF0000, "the picture's first dot where it belongs");
        v.borders = 1;
        let (w, h) = v.shown(&mut out);
        assert_eq!((w, h), (256, 243));
        v.pal = true;
        v.border_rows.clear();
        for l in 0..v.lines() {
            line(&mut v, l);
        }
        assert_eq!(v.shown(&mut out), (256, 294), "50 Hz: 54 above, 48 below");
    }

    #[test]
    fn the_first_model_has_no_tall_picture_and_masks_the_name_table() {
        let mut v = Vdp::default();
        v.regs[0] = 0x06;
        v.regs[1] = 0x50; // the 224-line mode
        assert_eq!(v.height(), 224);
        v.sms1 = true;
        assert_eq!(v.height(), 192, "the 315-5124 has none");
        // Name table at $3800 with bit 0 of register 2 clear: address bit 10 is held at 0, so
        // rows 16-23 read rows 0-7's entries.
        let mut v = dotted();
        v.sms1 = true;
        v.regs[2] = 0x0E;
        v.vram[0x3800 + 16 * 64] = 0x05; // a blank tile in row 16's first entry
        line(&mut v, 128);
        assert_eq!(px(&v, 0, 128), 0xFF0000, "row 0's tile");
        v.regs[2] = 0x0F;
        line(&mut v, 128);
        assert_eq!(px(&v, 0, 128), 0, "with bit 0 set, row 16 is its own");
    }

    #[test]
    fn a_fifth_sprite_on_a_line_sets_the_flag_with_its_number() {
        let mut v = Vdp::default();
        v.regs = [0x00, 0x40, 0x0E, 0xFF, 0x03, 0x76, 0x03, 0x01, 0, 0, 0, 0, 0, 0, 0, 0];
        for n in 0..6 {
            let at = 0x3B00 + n * 4;
            v.vram[at] = 9;
            v.vram[at + 1] = (n * 20) as u8;
            v.vram[at + 3] = 15;
        }
        v.vram[0x3B00 + 24] = 0xD0;
        v.vram[0x1800] = 0xFF; // sprite pattern 0, row 0
        line(&mut v, 10);
        assert_eq!(v.status & 0x5F, 0x40 | 4, "the fifth sprite is number 4");
        assert_eq!((px(&v, 0, 10), px(&v, 80, 10)), (0xFFFFFF, 0x000000), "four drawn, the fifth not");
    }

    #[test]
    fn the_frame_interrupt_comes_after_the_picture_and_reading_status_clears_it() {
        let mut v = Vdp::default();
        v.regs[1] = 0x20;
        for l in 0..=192 {
            v.start_line(l);
            assert!(!v.irq(), "line {l}");
        }
        v.start_line(193);
        assert!(v.irq());
        assert_eq!(v.read_status() & 0x80, 0x80);
        assert!(!v.irq());
    }

    #[test]
    fn a_colour_changed_part_way_along_a_line_shows_from_there_on() {
        let mut v = dotted();
        v.start_line(0);
        v.draw_up_to(FIRST_PIXEL + 80); // the beam at pixel 120
        v.cram[3] = 0x0C;
        v.draw_up_to(LINE_CYCLES);
        assert_eq!((px(&v, 112, 0), px(&v, 120, 0), px(&v, 248, 0)), (0xFF0000, 0x00FF00, 0x00FF00));
        // The sideways scroll is taken as the line starts.
        v.start_line(8);
        v.draw_up_to(FIRST_PIXEL);
        v.regs[8] = 4;
        v.draw_up_to(LINE_CYCLES);
        assert_eq!((px(&v, 0, 8), px(&v, 4, 8)), (0x00FF00, 0));
        line(&mut v, 16);
        assert_eq!((px(&v, 0, 16), px(&v, 4, 16)), (0, 0x00FF00));
    }

    #[test]
    fn scrolled_part_of_a_tile_the_fixed_columns_move_with_it_and_nothing_is_ahead_of_the_first() {
        let mut v = dotted();
        v.regs[0] = 0x84; // the last eight columns don't scroll down
        v.regs[8] = 3;
        v.regs[9] = 1; // so row 0 shows the tiles' second row, but in those columns
        line(&mut v, 0);
        assert_eq!((px(&v, 187, 0), px(&v, 195, 0)), (0, 0xFF0000), "column 24 starts at 195, not 192");
        // Tile 1 a full first row: it does not come round into the three pixels at the left, which
        // show colour 0, or 16 by a bit of tile $100.
        v.regs[9] = 0;
        v.vram[32] = 0xFF;
        v.cram[16] = 0x30;
        line(&mut v, 0);
        assert_eq!((px(&v, 2, 0), px(&v, 3, 0)), (0, 0xFF0000));
        v.vram[0x2000 + 7 * 4 + 1] = 0x08;
        line(&mut v, 0);
        assert_eq!((px(&v, 2, 0), px(&v, 3, 0)), (0x0000FF, 0xFF0000));
    }

    #[test]
    fn sprites_meeting_under_the_masked_left_column_do_not_collide() {
        let mut v = dotted();
        for n in 0..2 {
            v.vram[0x3F00 + n] = 9;
            v.vram[0x3F81 + n * 2] = 1;
        }
        v.vram[0x3F02] = 0xD0;
        v.regs[0] = 0x24;
        line(&mut v, 10);
        line(&mut v, 11);
        assert_eq!(v.status & 0x20, 0);
        v.regs[0] = 0x04;
        line(&mut v, 10);
        line(&mut v, 11);
        assert_eq!(v.status & 0x20, 0x20);
    }

    #[test]
    fn the_first_model_masks_tiles_and_sprites_by_registers_its_successors_ignore() {
        let mut v = dotted();
        v.regs[3] = 0x00; // tile 1's own bit only: tile 1 still reads as 1
        v.regs[4] = 0x00;
        v.vram[0x3800] = 0x41; // tile $41, blank
        line(&mut v, 0);
        assert_eq!(px(&v, 0, 0), 0);
        v.sms1 = true;
        line(&mut v, 0);
        assert_eq!(px(&v, 0, 0), 0xFF0000, "read as tile 1");
        v.cram[19] = 0x30;
        v.vram[0x3F00] = 9;
        v.vram[0x3F01] = 0xD0;
        v.vram[0x3F80] = 100;
        v.vram[0x3F81] = 0x41;
        v.regs[6] = 0xF8;
        line(&mut v, 10);
        assert_eq!(px(&v, 100, 10), 0x0000FF, "tile $41 read as 1");
    }
}
