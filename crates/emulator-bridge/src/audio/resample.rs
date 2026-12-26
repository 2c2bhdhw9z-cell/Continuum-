//! Sample-rate conversion between a core's clock and the output device.
//!
//! Cores run at whatever rate their hardware did — 32040 Hz (SNES), 44100 Hz
//! (PS1), 48000 Hz (modern) — while the output rate is decided by the OS audio
//! session (44100 or 48000 on iOS, depending on the route). Something must reconcile
//! the two, and doing it in Rust keeps it out of every platform's UI code.
//!
//! It is a windowed-sinc filter: every output sample is a weighted sum of the input around it, so
//! nothing is dulled going up and nothing folds back going down. The weights are worked out once
//! per pair of rates and kept in a table of [`PHASES`] positions between two input samples.
//!
//! [`Resampler::set_stretch`] makes the output a fraction longer or shorter without touching the
//! table, which is what the queue control in `rate.rs` moves every tick.

use super::CHANNELS;

/// Input samples each output sample is made from at equal rates, half on each side.
const TAPS: usize = 32;
/// The most, when many input samples go into one output sample (fast-forward).
const MAX_TAPS: usize = 256;
/// Positions between two input samples the weights are worked out for; between those they are
/// interpolated.
const PHASES: usize = 128;
/// Where the filter starts closing, as a part of the lower rate's half.
const PASS: f64 = 0.94;

#[derive(Debug)]
pub struct Resampler {
    source_rate: f64,
    output_rate: f64,
    /// Input frames consumed per output frame, before the stretch.
    ratio: f64,
    stretch: f64,
    /// Somebody moves the stretch: the filter then stays in even when it is momentarily zero and
    /// the rates are equal, because switching it in and out would be heard.
    stretchy: bool,
    taps: usize,
    /// `PHASES + 1` rows of `taps` weights.
    table: Vec<f32>,
    /// The end of the previous batch, then the current one, interleaved.
    buf: Vec<f32>,
    /// Where the next output sample falls, in frames of `buf`.
    position: f64,
}

impl Resampler {
    pub fn new(source_rate: u32, output_rate: u32) -> Self {
        let or = |rate: u32| f64::from(if rate == 0 { 48_000 } else { rate });
        let mut r = Self {
            source_rate: or(source_rate),
            output_rate: or(output_rate),
            ratio: 1.0,
            stretch: 0.0,
            stretchy: false,
            taps: 0,
            table: Vec::new(),
            buf: Vec::new(),
            position: 0.0,
        };
        r.retune();
        r.reset();
        r
    }

    pub fn source_rate(&self) -> u32 {
        self.source_rate as u32
    }

    pub fn output_rate(&self) -> u32 {
        self.output_rate as u32
    }

    /// True when input and output rates match closely enough to bypass conversion.
    pub fn is_passthrough(&self) -> bool {
        !self.stretchy && (self.ratio - 1.0).abs() < 1e-9
    }

    pub fn set_output_rate(&mut self, output_rate: u32) {
        if output_rate > 0 {
            self.output_rate = f64::from(output_rate);
            self.retune();
        }
    }

    pub fn set_source_rate(&mut self, source_rate: u32) {
        if source_rate > 0 {
            self.source_rate = f64::from(source_rate);
            self.retune();
        }
    }

    /// Makes the output this fraction longer from here on (0.01 is one percent, negative is
    /// shorter).
    pub fn set_stretch(&mut self, stretch: f64) {
        self.stretch = stretch.clamp(-0.05, 0.05);
        self.stretchy = true;
    }

    pub fn reset(&mut self) {
        // As if silence had come before, so the first batch gives its full share of output.
        self.buf.clear();
        self.buf.resize((self.taps - 1) * CHANNELS, 0.0);
        self.position = (self.taps / 2 - 1) as f64;
    }

    fn step(&self) -> f64 {
        self.ratio / (1.0 + self.stretch)
    }

    /// Works the weights out for the two rates.
    fn retune(&mut self) {
        self.ratio = self.source_rate / self.output_rate;
        let squeeze = self.ratio.max(1.0);
        let taps = ((TAPS as f64 * squeeze).ceil() as usize).next_multiple_of(2).min(MAX_TAPS);
        let half = (taps / 2) as f64;
        // Cycles per input sample, short of the lower rate's half.
        let cutoff = 0.5 * PASS / squeeze;
        self.table.clear();
        for phase in 0..=PHASES {
            let row = self.table.len();
            let frac = phase as f64 / PHASES as f64;
            let mut sum = 0.0;
            for k in 0..taps {
                // Distance from the output sample to this input sample.
                let x = k as f64 - (half - 1.0) - frac;
                let sinc = if x == 0.0 {
                    2.0 * cutoff
                } else {
                    (std::f64::consts::TAU * cutoff * x).sin() / (std::f64::consts::PI * x)
                };
                let w = std::f64::consts::PI * (x / half).clamp(-1.0, 1.0);
                let window = 0.42 + 0.5 * w.cos() + 0.08 * (2.0 * w).cos();
                self.table.push((sinc * window) as f32);
                sum += sinc * window;
            }
            for w in &mut self.table[row..] {
                *w /= sum as f32;
            }
        }
        // More input on each side than before: put silence in front, so the next output sample
        // still has everything it is made from.
        let missing = (taps / 2 - 1).saturating_sub(self.position as usize);
        if self.taps != 0 && missing > 0 {
            self.buf.splice(0..0, std::iter::repeat_n(0.0, missing * CHANNELS));
            self.position += missing as f64;
        }
        self.taps = taps;
    }

    /// Upper bound on output samples for a given input length. Lets callers size a
    /// scratch buffer once instead of growing it mid-stream.
    pub fn max_output_samples(&self, input_samples: usize) -> usize {
        let in_frames = input_samples / CHANNELS;
        // Room for the largest stretch.
        ((in_frames as f64 * 1.05 / self.ratio).ceil() as usize + 2) * CHANNELS
    }

    /// Resamples `input` (interleaved stereo) into `out`, appending to it.
    ///
    /// `out` is caller-owned and reused across frames; it is only ever extended up
    /// to its existing capacity in steady state, so this does not allocate once the
    /// session has warmed up.
    pub fn process(&mut self, input: &[f32], out: &mut Vec<f32>) {
        let input = &input[..input.len() / CHANNELS * CHANNELS];
        if input.is_empty() {
            return;
        }
        if self.is_passthrough() {
            out.extend_from_slice(input);
            return;
        }
        self.buf.extend_from_slice(input);
        let frames = self.buf.len() / CHANNELS;
        let (half, taps, step) = (self.taps / 2, self.taps, self.step());
        while (self.position as usize) + half < frames {
            let at = self.position as usize;
            let phase = (self.position - at as f64) * PHASES as f64;
            let row = (phase as usize).min(PHASES - 1);
            let blend = (phase - row as f64) as f32;
            let (a, b) = self.table[row * taps..(row + 2) * taps].split_at(taps);
            let first = (at + 1 - half) * CHANNELS;
            let (mut left, mut right) = (0.0f32, 0.0f32);
            for ((frame, a), b) in self.buf[first..first + taps * CHANNELS].chunks_exact(CHANNELS).zip(a).zip(b) {
                let w = a + (b - a) * blend;
                left += frame[0] * w;
                right += frame[1] * w;
            }
            out.push(left);
            out.push(right);
            self.position += step;
        }
        // Keep what the next output sample reaches back to.
        let done = (self.position as usize + 1).saturating_sub(half).min(frames);
        self.buf.drain(..done * CHANNELS);
        self.position -= done as f64;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passthrough_is_bit_exact() {
        let mut r = Resampler::new(48_000, 48_000);
        assert!(r.is_passthrough());
        let input = [0.1, 0.2, 0.3, 0.4];
        let mut out = Vec::new();
        r.process(&input, &mut out);
        assert_eq!(out, input);
    }

    #[test]
    fn upsampling_roughly_doubles_frame_count() {
        let mut r = Resampler::new(24_000, 48_000);
        let input: Vec<f32> = (0..200).map(|i| i as f32).collect(); // 100 frames
        let mut out = Vec::new();
        r.process(&input, &mut out);
        let out_frames = out.len() / CHANNELS;
        assert!((198..=202).contains(&out_frames), "got {out_frames} frames");
    }

    #[test]
    fn downsampling_roughly_halves_frame_count() {
        let mut r = Resampler::new(48_000, 24_000);
        let input: Vec<f32> = (0..200).map(|i| i as f32).collect();
        let mut out = Vec::new();
        r.process(&input, &mut out);
        let out_frames = out.len() / CHANNELS;
        assert!((49..=51).contains(&out_frames), "got {out_frames} frames");
    }

    #[test]
    fn output_stays_within_max_estimate() {
        let mut r = Resampler::new(32_040, 48_000);
        let input: Vec<f32> = (0..1068).map(|i| (i % 7) as f32).collect();
        let budget = r.max_output_samples(input.len());
        let mut out = Vec::new();
        r.process(&input, &mut out);
        assert!(out.len() <= budget, "{} > {budget}", out.len());
    }

    #[test]
    fn streaming_matches_ratio_over_many_batches() {
        // Drift is the real risk: fractional position must carry across calls.
        let mut r = Resampler::new(32_040, 48_000);
        let batch: Vec<f32> = vec![0.25; 534 * CHANNELS];
        let mut total_out = 0usize;
        let mut out = Vec::new();
        for _ in 0..100 {
            out.clear();
            r.process(&batch, &mut out);
            total_out += out.len() / CHANNELS;
        }
        let expected = (534.0 * 100.0 * 48_000.0 / 32_040.0) as usize;
        let drift = (total_out as isize - expected as isize).abs();
        assert!(drift <= 2, "drifted {drift} frames over 100 batches");
    }

    /// A tone through the resampler in uneven batches, and how it comes out: its level, and
    /// everything that is not the tone, both against the input's level.
    fn tone(from: u32, to: u32, hz: f64, stretch: f64) -> (f64, f64) {
        let mut r = Resampler::new(from, to);
        if stretch != 0.0 {
            r.set_stretch(stretch);
        }
        let mut input = Vec::new();
        for i in 0..from as usize / 2 {
            let v = (std::f64::consts::TAU * hz * i as f64 / f64::from(from)).sin() as f32 * 0.5;
            input.extend([v, v]);
        }
        let mut out = Vec::new();
        for (i, c) in input.chunks(738).enumerate() {
            let cut = (i * 34) % c.len();
            r.process(&c[..cut], &mut out);
            r.process(&c[cut..], &mut out);
        }
        // Fit the tone at the frequency it should come out at.
        let y: Vec<f64> = out.chunks(2).skip(2000).take(16_000).map(|f| f64::from(f[0])).collect();
        let w = std::f64::consts::TAU * hz / (f64::from(to) * (1.0 + stretch));
        let (mut ss, mut cc, mut sc, mut ys, mut yc) = (0.0, 0.0, 0.0, 0.0, 0.0);
        for (i, v) in y.iter().enumerate() {
            let (s, c) = (w * i as f64).sin_cos();
            ss += s * s;
            cc += c * c;
            sc += s * c;
            ys += v * s;
            yc += v * c;
        }
        let det = ss * cc - sc * sc;
        let (a, b) = ((ys * cc - yc * sc) / det, (yc * ss - ys * sc) / det);
        let rest = y.iter().enumerate().map(|(i, v)| {
            let (s, c) = (w * i as f64).sin_cos();
            (v - a * s - b * c).powi(2)
        }).sum::<f64>() / y.len() as f64;
        (a.hypot(b) / 0.5, rest.sqrt() / (0.5 / 2f64.sqrt()))
    }

    #[test]
    fn a_tone_keeps_its_level_and_nothing_is_added() {
        for (from, to, stretch) in [(48_000, 48_000, 0.004), (32_040, 48_000, 0.0), (32_040, 48_000, -0.01),
                                    (65_536, 48_000, 0.0), (44_100, 48_000, 0.0), (48_000, 44_100, 0.0)] {
            for hz in [440.0, 6_000.0, 12_000.0] {
                let (level, rest) = tone(from, to, hz, stretch);
                assert!((level - 1.0).abs() < 0.01, "{from}->{to} {hz} Hz: level {level}");
                assert!(rest < 0.001, "{from}->{to} {hz} Hz: {rest} of something else");
            }
        }
    }

    #[test]
    fn what_the_device_cannot_play_does_not_fold_back() {
        let mut r = Resampler::new(96_000, 32_000);
        let mut input = Vec::new();
        for i in 0..48_000 {
            let v = (std::f64::consts::TAU * 20_000.0 * f64::from(i) / 96_000.0).sin() as f32;
            input.extend([v, v]);
        }
        let mut out = Vec::new();
        r.process(&input, &mut out);
        let loudest = out[2000..out.len() - 2000].iter().fold(0.0f32, |a, b| a.max(b.abs()));
        assert!(loudest < 0.001, "{loudest}");
    }

    #[test]
    fn a_stretch_makes_it_that_much_longer() {
        for stretch in [0.02, -0.02] {
            let mut r = Resampler::new(48_000, 48_000);
            r.set_stretch(stretch);
            let mut out = Vec::new();
            for _ in 0..100 {
                r.process(&[0.25; 800 * CHANNELS], &mut out);
            }
            let want = 80_000.0 * (1.0 + stretch);
            assert!((out.len() as f64 / 2.0 - want).abs() <= 2.0, "{} for {want}", out.len() / 2);
            assert!(out[200..].iter().all(|v| (v - 0.25).abs() < 1e-4));
        }
    }

    /// Fast-forward on and off in the middle of a note.
    #[test]
    fn a_change_of_speed_does_not_break_the_sound() {
        let mut r = Resampler::new(48_000, 48_000);
        r.set_stretch(0.0);
        let mut out = Vec::new();
        for i in 0..40 {
            r.set_source_rate([48_000, 192_000, 24_000, 768_000][i / 4 % 4]);
            r.process(&[0.25; 800 * CHANNELS], &mut out);
        }
        assert!(out.iter().all(|v| v.is_finite() && v.abs() < 0.4));
        // Only the silence put in front of a longer filter may dip, and briefly.
        let low = out[400..].iter().filter(|v| **v < 0.2).count();
        assert!(low < 600, "{low}");
    }
}
