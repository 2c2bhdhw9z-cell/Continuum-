//! What Radar Scope's board (TRS-02) puts behind its tiles and sprites, as MAME 0.289's dkong_v.cpp
//! describes it: the blue glow that swells and fades down the screen, the radar grid that zooms
//! towards the player, and the blinking stars.
//!
//! - **The timing** comes from an analogue circuit: the vertical counter's 128V line drives a chain
//!   of capacitors and CD4049 inverters used as amplifiers, stepped here once a raster line. One
//!   point of it is the glow's level; another, against a capacitor the grid's switch charges, says
//!   on which lines the grid shows, which is what makes it move.
//! - **The places** come from a 2 KB ROM: each byte is a position along the line (in steps of four
//!   dots) and, in its top bit, whether it is a star or a point of the grid. A counter walks
//!   through it down the screen; two halves of it hold the grid the right way up and turned round.
//! - Latch 6H bit 2 mixes noise in (a shift register at 30 Hz; MAME, and so cArcade, draws a
//!   random bit instead, set three times in four).
//! - 7C80h picks the grid's colour, 7D81h switches the grid on (with the 8035's port 2 bit 5).

use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

const LINES: i32 = 264;
/// Dots on a raster line, the blank part included.
const WIDTH: i32 = 384;
/// The visible lines; the counter through the table starts at the first.
const FIRST_LINE: i32 = 16;
const LAST_LINE: i32 = 239;
pub const TABLE: usize = 0x800;

/// The star oscillator's half period, in dots: a little over a line, so the stars twinkle.
const STAR_HALF_PERIOD: i32 = (6_144_000i64 * (33 * 68) / 10_000_000 / 3) as i32;

/// The circuit's time constants, in seconds, and its step: a line (MAME takes 60 frames a second).
const DT: f64 = 1.0 / 60.0 / LINES as f64;
const RC1: f64 = 2.2e3 * 22e-6;
const RC2: f64 = 10e3 * 33e-6;
const RC_GRID_OFF: f64 = 18e3 * 33e-6;
const RC_GRID_ON: f64 = (18e3 + 68e3) * 33e-6;
const RC4: f64 = 90e3 * 0.47e-6;
const RC17: f64 = 33e-6 * 1e3 * (1.0 / (1.0 / 10.0 + 1.0 / 20.0));

/// The curve of a CD4049 inverter in its linear range, exp(-a x^b): `b` from the datasheet's
/// points (0.99 out at 0.3 in, 0.01 out at 0.7 in, on 0 to 1), and `a` as MAME takes it (the
/// logarithm of the one that would go through them; the rest of its circuit is tuned to that).
static CURVE: LazyLock<(f64, f64)> = LazyLock::new(|| {
    let low: f64 = 0.01;
    let (rise, fall): (f64, f64) = (1.5 / 5.0, 3.5 / 5.0);
    let b = ((-low.ln()).ln() - (-(1.0 - low).ln()).ln()) / (fall / rise).ln();
    ((-low.ln()).ln() - b * fall.ln(), b)
});

fn inverter(x: f64) -> f64 {
    let (a, b) = *CURVE;
    if x > 0.0 { (-a * x.powf(b)).exp() } else { 1.0 }
}

/// A capacitor charging towards `target` through `rc` for one line.
fn charge(v: &mut f64, target: f64, rc: f64) {
    let d = target - *v;
    *v += d - d * (-(1.0 / rc * DT)).exp();
}

/// What a dot of the background shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dot {
    /// The glow, at the line's level.
    Glow,
    Star,
    Grid,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Radar {
    /// 7D81h bit 0, and the grid's colour (7C80h, its three bits inverted).
    pub grid_on: bool,
    pub grid_colour: u8,
    /// The glow's level on the current line.
    pub level: u8,
    half: bool,
    noise: bool,
    random: u32,
    flip_noise: bool,
    cv1: f64,
    cv2: f64,
    cv3: f64,
    cv4: f64,
    vg1: f64,
    vg2: f64,
    vg3: f64,
    vc17: f64,
    grid: bool,
    star: bool,
    star_dots: i32,
    counter: usize,
}

impl Default for Radar {
    fn default() -> Radar {
        Radar {
            grid_on: false,
            grid_colour: 0,
            level: 0,
            half: false,
            noise: false,
            random: 0x9D14_ABD7,
            flip_noise: false,
            cv1: 0.0,
            cv2: 0.0,
            cv3: 0.0,
            cv4: 0.0,
            vg1: 0.0,
            vg2: 0.0,
            vg3: 0.0,
            vc17: 0.0,
            grid: false,
            star: false,
            star_dots: 0,
            counter: 0,
        }
    }
}

impl Radar {
    /// The circuits' step at the start of raster line `line`: `sound2` is latch 6H bit 2, `grid_sound`
    /// the 8035's port 2 bit 5.
    fn step(&mut self, line: i32, sound2: bool, grid_sound: bool) {
        if line == 0 {
            // Every other frame the noise takes a new bit.
            self.half = !self.half;
            if self.half {
                self.random = self.random.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                self.noise = self.random.rotate_left(16) > 0x3FFF_FFFF;
            }
        }
        self.flip_noise = sound2 && self.noise;

        // The vertical counter as the circuit sees it, eight lines late.
        let mut v = line + 256 - 8 + 1;
        if v > 511 {
            v -= LINES;
        }
        let low = self.flip_noise ^ (v & 0x80 != 0);
        charge(&mut self.cv1, if low { 0.0 } else { 4.8 }, RC1);
        let across = self.cv1 - self.vg1;
        charge(&mut self.cv2, across, RC2);
        // Two inverters with resistors round them, settled by going round a few times.
        for j in 1..=11 {
            let f = f64::from(j) / 100.0;
            self.vg1 = (self.cv1 - self.cv2) * (1.0 - f) + f * self.vg2;
            self.vg2 = 5.0 * inverter(self.vg1 / 5.0);
        }
        for j in 10..=20 {
            let f = f64::from(j) / 40.0;
            let input = (1.0 - f) * self.vg2 + f * self.vg3;
            self.vg3 = 5.0 * inverter(input / 5.0);
        }
        charge(&mut self.vc17, self.vg3, RC17);
        let out = self.vg3 - self.vc17 + 20.0 / (20.0 + 10.0) * 5.0;
        self.level = (out / 5.0 * 255.0) as i32 as u8;

        if self.grid_on && grid_sound {
            charge(&mut self.cv3, 0.0, RC_GRID_ON);
        } else {
            charge(&mut self.cv3, 5.0, RC_GRID_OFF);
        }
        let target = self.vg2 - 0.8 * self.cv3;
        charge(&mut self.cv4, target, RC4);
        self.grid = inverter(inverter((self.vg2 - self.cv4) / 5.0)) <= 2.4 / 5.0;

        self.star_dots += WIDTH;
        if self.star_dots > STAR_HALF_PERIOD {
            self.star = !self.star;
            self.star_dots -= STAR_HALF_PERIOD;
        }
    }

    /// Raster line `line`: steps the circuits and puts what its first dots show in `out`.
    pub fn line(&mut self, table: &[u8], line: usize, flip: bool, sound2: bool, grid_sound: bool, out: &mut [Dot]) {
        let y = line as i32;
        self.step(y, sound2, grid_sound);
        if !(FIRST_LINE + 1..=LAST_LINE).contains(&y) {
            self.counter = 0;
        }
        let half = if flip ^ self.flip_noise { 0 } else { 0x400 };
        out.fill(Dot::Glow);
        // The table's places are in steps of four dots.
        for x in 0..WIDTH / 4 {
            if self.counter >= TABLE {
                return;
            }
            let entry = table[self.counter | half];
            if i32::from(entry & 0x7F) != x {
                continue;
            }
            let star = entry & 0x80 != 0;
            if let Some(dot) = out.get_mut(4 * x as usize) {
                if star && self.star {
                    *dot = Dot::Star;
                } else if !star && self.grid {
                    *dot = Dot::Grid;
                }
            }
            self.counter += 1;
        }
        // Places past the line's end close it.
        while self.counter < TABLE && i32::from(table[self.counter | half] & 0x7F) > WIDTH / 4 {
            self.counter += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs `frames` whole frames and returns the dots of every line of each.
    fn run(r: &mut Radar, table: &[u8], frames: usize, sound2: bool) -> Vec<Vec<Dot>> {
        (0..frames)
            .map(|_| {
                let mut all = Vec::new();
                for line in 0..LINES as usize {
                    let mut out = [Dot::Glow; 256];
                    r.line(table, line, false, sound2, true, &mut out);
                    all.extend(out);
                }
                all
            })
            .collect()
    }

    /// A table with one place a line: grid points at dot 40 in one half, at dot 200 in the other.
    fn table() -> Vec<u8> {
        let half = |place: u8| [place, 0x7F].repeat(0x200);
        [half(50), half(10)].concat()
    }

    #[test]
    fn the_grid_shows_only_while_it_is_on_and_moves() {
        let mut r = Radar::default();
        let shown = |f: &Vec<Dot>| f.iter().filter(|&&d| d == Dot::Grid).count();
        // Off long enough for the circuit to settle.
        let off = run(&mut r, &table(), 300, false);
        assert_eq!(shown(&off[299]), 0);
        r.grid_on = true;
        let on = run(&mut r, &table(), 300, false);
        assert!(on.iter().any(|f| shown(f) > 0), "the grid never shows");
        assert!(on.windows(2).any(|w| w[0] != w[1]), "the grid never moves");
        assert!(on.iter().flat_map(|f| f.iter().enumerate()).all(|(i, &d)| d != Dot::Grid || i % 256 == 40));
    }

    #[test]
    fn noise_turns_the_grid_round_some_of_the_time() {
        let mut r = Radar { grid_on: true, ..Radar::default() };
        let frames = run(&mut r, &table(), 600, true);
        let at = |x: usize| frames.iter().filter(|f| f.iter().enumerate().any(|(i, &d)| d == Dot::Grid && i % 256 == x)).count();
        assert!(at(40) > 0 && at(200) > 0, "{} and {}", at(40), at(200));
    }
}
