//! What the two recorded-sound channels (FIFO A and B) put out, at the output rate.
//!
//! The console holds each sample until the timer brings the next, so the sound is a staircase
//! whose edges fall on exact cycles. Reading that staircase once per output sample moves every
//! edge to the nearest output sample and folds everything above the output's range back down into
//! it: a hiss and false tones that follow the music about. Here each edge is put in at its own
//! time, already limited to what the output can carry (the band-limited step synthesis of Blargg's
//! blip_buf): same staircase, same level, nothing folded.
//!
//! With `smooth` each edge becomes a ramp to the next sample, through the same filter.

use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

/// Output samples one edge is spread over. The output is half of these late, about half a
/// thousandth of a second.
const TAPS: usize = 48;
const PHASES: usize = 128;
/// Weights are parts of this.
const ONE: i32 = 1 << 20;
/// Edges still to come out, a ring.
const RING: usize = 128;
/// Edges a smoothed step is split into, and the longest it is spread over, in output samples.
const RAMP: u64 = 8;
const RAMP_MAX: u64 = 60;
/// The top of what is let through, as for the four tone channels.
const TOP_HZ: f64 = 20_000.0;
const CPU_BITS: u32 = 24;

#[derive(Clone, Serialize, Deserialize)]
struct Lane {
    /// Changes of level by output sample, in parts of `ONE`; the slot at `head` is next.
    #[serde(serialize_with = "ser_ring", deserialize_with = "de_ring")]
    edges: [i32; RING],
    level: i32,
    /// The sample the channel holds now, and the cycle it came.
    sample: i32,
    since: u64,
}

impl Default for Lane {
    fn default() -> Lane {
        Lane { edges: [0; RING], level: 0, sample: 0, since: 0 }
    }
}

fn ser_ring<S: serde::Serializer>(v: &[i32; RING], s: S) -> Result<S::Ok, S::Error> {
    use serde::ser::SerializeTuple;
    let mut t = s.serialize_tuple(RING)?;
    for x in v {
        t.serialize_element(x)?;
    }
    t.end()
}

fn de_ring<'de, D: serde::Deserializer<'de>>(d: D) -> Result<[i32; RING], D::Error> {
    struct V;
    impl<'de> serde::de::Visitor<'de> for V {
        type Value = [i32; RING];
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            write!(f, "{RING} levels")
        }
        fn visit_seq<A: serde::de::SeqAccess<'de>>(self, mut a: A) -> Result<Self::Value, A::Error> {
            let mut out = [0; RING];
            for (i, x) in out.iter_mut().enumerate() {
                *x = a.next_element()?.ok_or_else(|| serde::de::Error::invalid_length(i, &self))?;
            }
            Ok(out)
        }
    }
    d.deserialize_tuple(RING, V)
}

/// It is in the save state (after everything older), because run-ahead loads one every frame.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct FifoFilter {
    lanes: [Lane; 2],
    head: u32,
    /// Output samples are counted from this cycle, and `read` of them have been taken.
    origin: u64,
    read: u64,
    hz: u32,
}

/// The weights for an edge at each of `PHASES + 1` places between two output samples.
fn weights(hz: u32) -> &'static [[i32; TAPS]] {
    // One table for each output rate the core offers.
    static TABLES: [OnceLock<Vec<[i32; TAPS]>>; 3] = [const { OnceLock::new() }; 3];
    let slot = match hz {
        0..=38_000 => 0,
        38_001..=46_000 => 1,
        _ => 2,
    };
    TABLES[slot].get_or_init(|| {
        let cutoff = (TOP_HZ / f64::from(hz)).min(0.42);
        (0..=PHASES)
            .map(|p| {
                let mid = (TAPS / 2) as f64 - 1.0 + p as f64 / PHASES as f64;
                let shape = |x: f64| {
                    let w = std::f64::consts::PI * x / (TAPS / 2) as f64;
                    if w.abs() >= std::f64::consts::PI {
                        return 0.0;
                    }
                    let sinc = if x.abs() < 1e-9 { 2.0 * cutoff } else { (std::f64::consts::TAU * cutoff * x).sin() / (std::f64::consts::PI * x) };
                    sinc * (0.42 + 0.5 * w.cos() + 0.08 * (2.0 * w).cos())
                };
                // The level is the running total of these, so each is what the edge has risen by
                // during one whole output sample, not its slope at one point of it.
                const PARTS: usize = 16;
                let raw: Vec<f64> = (0..TAPS)
                    .map(|k| (0..PARTS).map(|i| shape(k as f64 - mid - 0.5 + (i as f64 + 0.5) / PARTS as f64)).sum())
                    .collect();
                let sum: f64 = raw.iter().sum();
                std::array::from_fn(|k| (raw[k] / sum * f64::from(ONE)).round() as i32)
            })
            .collect()
    })
}

impl FifoFilter {
    /// Channel `n` changes to `sample` at cycle `at`.
    pub fn step(&mut self, n: usize, at: u64, sample: i8, hz: u32, smooth: bool) {
        let sample = i32::from(sample);
        let lane = &self.lanes[n];
        let (delta, gap) = (sample - lane.sample, at.saturating_sub(lane.since));
        self.lanes[n].since = at;
        if delta == 0 {
            return;
        }
        self.lanes[n].sample = sample;
        if hz == 0 {
            self.lanes[n].level += delta * ONE;
            return;
        }
        if self.hz != hz {
            self.hz = hz;
            self.origin = at;
            self.read = 0;
        }
        if smooth && gap > 0 && gap * u64::from(hz) >> CPU_BITS <= RAMP_MAX {
            let mut left = delta;
            for i in 0..RAMP {
                let part = left / (RAMP - i) as i32;
                left -= part;
                self.edge(n, at + gap * i / RAMP, part);
            }
        } else {
            self.edge(n, at, delta);
        }
    }

    fn edge(&mut self, n: usize, at: u64, delta: i32) {
        if delta == 0 {
            return;
        }
        let mut place = at.saturating_sub(self.origin) * u64::from(self.hz);
        let mut ahead = (place >> CPU_BITS) as i64 - self.read as i64;
        // Output samples come out in step with the cycles, a little late. Anything else means
        // the count was broken off (a state from another moment): count again from here.
        if at < self.origin || !(0..(RING - TAPS) as i64).contains(&ahead) {
            self.origin = at;
            self.read = 0;
            (place, ahead) = (0, 0);
        }
        let frac = (place & ((1 << CPU_BITS) - 1)) as f32 * (PHASES as f32 / (1u32 << CPU_BITS) as f32);
        let phase = (frac as usize).min(PHASES - 1);
        let blend = frac - phase as f32;
        let table = weights(self.hz);
        let (a, b) = (&table[phase], &table[phase + 1]);
        let first = self.head as usize + ahead as usize;
        let edges = &mut self.lanes[n].edges;
        let mut left = delta * ONE;
        for k in 0..TAPS {
            let w = a[k] + ((b[k] - a[k]) as f32 * blend) as i32;
            edges[(first + k) % RING] += delta * w;
            left -= delta * w;
        }
        // To the last part, so the level never drifts.
        edges[(first + TAPS / 2) % RING] += left;
    }

    /// The next output sample of both channels, in 1/256 of a FIFO sample's step.
    pub fn next(&mut self) -> [i32; 2] {
        let head = self.head as usize % RING;
        self.head = ((head + 1) % RING) as u32;
        self.read += 1;
        std::array::from_fn(|n| {
            let lane = &mut self.lanes[n];
            lane.level += std::mem::take(&mut lane.edges[head]);
            (lane.level + (ONE >> 9)) >> 12
        })
    }

    /// Picks up a machine whose state had nothing of this in it: the channels hold `samples`.
    pub fn hold(&mut self, samples: [i8; 2]) {
        *self = FifoFilter::default();
        for (lane, s) in self.lanes.iter_mut().zip(samples) {
            lane.sample = i32::from(s);
            lane.level = lane.sample * ONE;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const CPU: f64 = 16_777_216.0;

    /// A 1 kHz tone the way a game plays one, `period` cycles a sample. Returns the output, and
    /// the plain staircase read once per output sample.
    fn play(period: u64, hz: u32, smooth: bool) -> (Vec<f64>, Vec<f64>) {
        let (mut f, mut out, mut held) = (FifoFilter::default(), Vec::new(), Vec::new());
        let (mut next, mut current) = (0u64, 0i8);
        for i in 0..u64::from(hz) {
            let now = (i << CPU_BITS) / u64::from(hz);
            while next <= now {
                current = ((std::f64::consts::TAU * 1000.0 * next as f64 / CPU).sin() * 100.0).round() as i8;
                f.step(0, next, current, hz, smooth);
                next += period;
            }
            out.push(f64::from(f.next()[0]) / 256.0);
            held.push(f64::from(current));
        }
        (out, held)
    }

    /// How strong `freq` is in `v`.
    fn at(v: &[f64], hz: u32, freq: f64) -> f64 {
        let n = (hz / 2) as usize;
        let (mut s, mut c) = (0.0, 0.0);
        for (i, x) in v[1000..1000 + n].iter().enumerate() {
            let t = i as f64 / n as f64;
            let w = 0.5 - 0.5 * (std::f64::consts::TAU * t).cos();
            let (a, b) = (std::f64::consts::TAU * freq * i as f64 / f64::from(hz)).sin_cos();
            s += x * a * w;
            c += x * b * w;
        }
        s.hypot(c) * 4.0 / n as f64
    }

    #[test]
    fn false_tones_go_and_the_tone_stays() {
        // 13,379 Hz, the music engine's usual rate.
        let (rate, hz) = (CPU / 1254.0, 48_000);
        let (new, old) = play(1254, hz, false);
        let tone = at(&old, hz, 1000.0);
        assert!((at(&new, hz, 1000.0) / tone - 1.0).abs() < 0.005);
        // The console's own copy of the tone below its sample rate is part of its sound.
        assert!((at(&new, hz, rate - 1000.0) / at(&old, hz, rate - 1000.0) - 1.0).abs() < 0.05);
        // The copies above the output's range come back down at 48,000 less themselves.
        for folded in [48_000.0 - (3.0 * rate - 1000.0), 48_000.0 - (3.0 * rate + 1000.0)] {
            let (was, is) = (at(&old, hz, folded) / tone, at(&new, hz, folded) / tone);
            assert!(was > 0.02, "{folded}: {was}");
            assert!(is < 0.0005, "{folded}: {is}");
        }
        // Smoothed, the console's own copies go down as well.
        let (soft, _) = play(1254, hz, true);
        assert!(at(&soft, hz, rate - 1000.0) < at(&new, hz, rate - 1000.0) / 5.0);
        assert!(at(&soft, hz, 1000.0) / tone > 0.95);
    }

    #[test]
    fn a_steady_level_comes_out_exact_at_every_rate() {
        for hz in [32_768, 44_100, 48_000] {
            for smooth in [false, true] {
                let mut f = FifoFilter::default();
                let mut at = 12_345;
                for i in 0..20_000i64 {
                    f.step(1, at, (i * 37 % 255 - 127) as i8, hz, smooth);
                    at += 511;
                    let due = at * u64::from(hz) >> CPU_BITS;
                    while f.read + (f.origin * u64::from(hz) >> CPU_BITS) + 2 < due {
                        f.next();
                    }
                }
                f.step(1, at, -77, hz, smooth);
                for _ in 0..200 {
                    f.next();
                }
                assert_eq!(f.next(), [0, -77 * 256], "{hz} {smooth}");
            }
        }
    }

    #[test]
    fn a_loaded_state_goes_on_exactly_and_an_old_one_holds_its_level() {
        let mut f = FifoFilter::default();
        for i in 0..50u64 {
            f.step(0, i * 1000, (i * 5) as i8, 48_000, false);
            for _ in 0..2 + i % 2 {
                f.next();
            }
        }
        let bytes = bincode::serialize(&f).unwrap();
        let mut g: FifoFilter = bincode::deserialize(&bytes).unwrap();
        for _ in 0..100 {
            assert_eq!(f.next(), g.next());
        }
        g.hold([-128, 5]);
        assert_eq!(g.next(), [-128 * 256, 5 * 256]);
    }
}
