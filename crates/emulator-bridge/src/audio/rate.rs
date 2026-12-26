//! Keeping the device's queue at one depth by stretching the sound very slightly.
//!
//! The game's clock and the phone's sound hardware never agree exactly, and a heavy moment makes
//! the game late. Left alone the queue then drifts until it runs dry (a crackle) or fills up
//! (late sound, then a jump). So the sound is resampled a hair longer or shorter depending on how
//! much is queued.
//!
//! The figures are the TV app's (`tv/webos/src/audio.rs`), settled there by ear: a nudge of up to
//! 0.5% that nobody hears, up to 2% when the queue is really short, and a glide of about a second
//! towards either, because a sudden change of speed is what is heard and not the speed itself.
//! Here the queue can also be too full after a late burst of frames, so it works the same way in
//! that direction, where the TV throws the extra away.

/// The nudge around the target depth.
const NUDGE: f64 = 0.005;
/// What is added to it when the queue is below half its target, or above twice.
const PUSH: f64 = 0.015;
/// How much of the way to the wanted stretch each tick goes.
const GLIDE: f64 = 0.04;

#[derive(Debug, Default)]
pub struct RateControl {
    stretch: f64,
    /// The device has banked its first sound. Until then an empty queue means "not started".
    playing: bool,
}

impl RateControl {
    /// One tick: `queued` and `target` in the same unit. Returns how much longer to make the
    /// sound, as a fraction (0.01 is one percent).
    pub fn update(&mut self, queued: f64, target: f64) -> f64 {
        if !(target > 0.0 && queued.is_finite()) {
            return self.stretch;
        }
        let fill = (queued / target).max(0.0);
        if !self.playing {
            if fill < 0.5 {
                return self.stretch;
            }
            self.playing = true;
        }
        let mut want = (1.0 - fill).clamp(-1.0, 1.0) * NUDGE;
        if fill < 0.5 {
            want += PUSH * (0.5 - fill) / 0.5;
        } else if fill > 2.0 {
            want -= PUSH * (fill - 2.0).min(1.0);
        }
        self.stretch += (want - self.stretch) * GLIDE;
        // Nearly empty: no time to be gentle.
        if fill < 0.2 {
            self.stretch = self.stretch.max(want);
        }
        self.stretch
    }

    /// The queue was emptied, or the game is paused: what it says next means nothing.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn stretch(&self) -> f64 {
        self.stretch
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A queue in seconds, fed 1/60 s a tick by a game running at `speed` and emptied in
    /// real time. Returns the lowest and highest depth after settling, and the largest stretch.
    fn play(speed: f64, control: bool, hitch: impl Fn(usize) -> bool) -> (f64, f64, f64, f64) {
        let (mut rc, target, tick) = (RateControl::default(), 0.033, 1.0 / 60.0);
        let (mut queued, mut low, mut high, mut most, mut gaps) = (target, f64::MAX, 0.0f64, 0.0f64, 0.0);
        for i in 0..60 * 120 {
            let stretch = if control { rc.update(queued, target) } else { 0.0 };
            most = most.max(stretch.abs());
            if !hitch(i) {
                queued += tick * speed * (1.0 + stretch);
            }
            queued -= tick;
            if queued < 0.0 {
                gaps -= queued;
                queued = 0.0;
            }
            if i > 600 {
                low = low.min(queued);
                high = high.max(queued);
            }
        }
        (low, high, most, gaps)
    }

    #[test]
    fn a_game_a_little_slow_or_fast_settles_instead_of_drifting() {
        for speed in [0.998, 1.002] {
            let (low, high, most, gaps) = play(speed, true, |_| false);
            assert!(low > 0.015 && high < 0.055, "{speed}: {low}..{high}");
            assert!(most < 0.0045, "{speed}: {most}");
            assert_eq!(gaps, 0.0);
        }
        assert!(play(0.998, false, |_| false).3 > 0.1, "without it the queue runs dry");
        assert!(play(1.002, false, |_| false).1 > 0.2, "or grows without end");
    }

    #[test]
    fn a_missed_frame_now_and_then_is_made_up_for() {
        let every = |i: usize| i % 120 == 0;
        let with = play(1.0, true, every);
        let without = play(1.0, false, every);
        assert!(with.3 < without.3 / 10.0, "{} against {}", with.3, without.3);
    }

    #[test]
    fn the_pitch_glides_and_never_leaves_two_percent() {
        let mut rc = RateControl::default();
        rc.update(1.0, 1.0);
        let mut last = 0.0;
        for _ in 0..600 {
            let s = rc.update(0.45, 1.0);
            assert!((s - last).abs() < 0.0006, "{last} to {s}");
            last = s;
        }
        for q in [0.0, 100.0] {
            for _ in 0..600 {
                assert!(rc.update(q, 1.0).abs() <= NUDGE + PUSH + 1e-12);
            }
        }
    }

    #[test]
    fn nothing_moves_until_the_device_has_started() {
        let mut rc = RateControl::default();
        for _ in 0..100 {
            assert_eq!(rc.update(0.0, 0.033), 0.0);
        }
    }
}
