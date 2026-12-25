//! The TIA as the 7800 uses it: its two sound channels, and its input ports (the joystick
//! buttons). The 7800 never shows the TIA's own picture; MARIA draws everything.
//!
//! The sound is the TIA's own circuit, clocked twice a line (31.4 kHz on NTSC). Each channel is a
//! divider that comes round every AUDF+1 clocks, and two shift registers it steps: a 5-bit one that
//! makes the noise and a 4-bit one whose last bit is the output. AUDC picks what each register
//! feeds back into itself (its high two bits for the 4-bit one, whose bits go round inverted) and
//! when the 4-bit one is allowed to step (its low two bits), and every one of the TIA's sixteen
//! sounds comes out of those two choices. The output bit switches AUDV on and off directly, so a new
//! volume is heard at once, also in the middle of a long low note, and a change of sound carries on
//! from where the registers stand. This is what the chip's schematics show; Stella, which is checked
//! against real consoles, plays the same (tests/tia_stella.rs).

use serde::{Deserialize, Serialize};

/// `Channel::latches`: the divider came round on the clock before.
const STEP: u16 = 1;
/// The bit the 5-bit register takes in on its next step.
const NOISE_IN: u16 = 2;
/// The 5-bit register's last bit, as it was when the feedback was latched.
const NOISE_BIT: u16 = 4;
/// The 4-bit register sits its next step out.
const HOLD: u16 = 8;

/// One channel. The fields keep the order and sizes save states have had from the start.
#[derive(Clone, Default, Serialize, Deserialize)]
struct Channel {
    audc: u8,
    audf: u8,
    audv: u8,
    /// The level now: AUDV while the output bit is high.
    out: u8,
    /// The 4-bit register, its last bit the output.
    pulse: u8,
    /// The 5-bit register.
    noise: u8,
    unused: u16,
    divider: u16,
    latches: u16,
    unused2: u8,
}

impl Channel {
    /// What a write to one of its registers changes at once: only the volume is heard straight away.
    fn changed(&mut self) {
        self.out = if self.pulse & 1 != 0 { self.audv } else { 0 };
    }

    /// One TIA sound clock.
    fn clock(&mut self) {
        // On the clock after a step, the circuit works out what the next one will do.
        if self.latches & STEP != 0 {
            self.latches = self.next_step();
        }
        self.divider &= 0x1F;
        let round = self.divider == self.audf as u16;
        // The divider is five bits: with AUDF lowered under it, it runs on to the end first.
        self.divider = if round { 0 } else { (self.divider + 1) & 0x1F };
        if !round {
            self.latches &= !STEP;
            return;
        }
        self.latches |= STEP;
        let pulse = self.pulse;
        let low3 = pulse & 7;
        // The 4-bit register's new top bit.
        let high = match self.audc >> 2 {
            // Its own noise: the last two bits differ, except in the one state it could stick in.
            // With the low bits of AUDC zero it fills with ones instead: a steady output.
            0 => self.audc & 3 != 0 && pulse != 0b1010 && (low3 & 3 == 1 || low3 & 3 == 2),
            // Divide by two: the top bit's complement.
            1 => pulse < 8,
            // The 5-bit register's noise.
            2 => self.latches & NOISE_BIT == 0,
            // Divide by six.
            _ => pulse & 2 == 0 && pulse & 0b1100 != 0,
        };
        self.noise = (self.noise >> 1) | if self.latches & NOISE_IN != 0 { 0x10 } else { 0 };
        if self.latches & HOLD == 0 {
            self.pulse = ((high as u8) << 3) | (7 ^ (pulse >> 1));
        }
        self.changed();
    }

    /// The latches for the next step, from where the two registers stand now.
    fn next_step(&self) -> u16 {
        let bit = self.noise & 1 != 0;
        let (hold, noise_in) = match self.audc & 3 {
            // The 4-bit register steps every time, and the two together make the 9-bit noise
            // (which the first sound of all, AUDC 0, never lets run: it fills with ones).
            0 => {
                let both_stuck = self.noise == 0 && self.pulse == 0b1010;
                (false, self.audc == 0 || both_stuck || (self.pulse & 1 != 0) != bit)
            }
            low => {
                let hold = match low {
                    1 => false,
                    // Twice in the 5-bit register's 31 steps.
                    2 => self.noise >> 1 != 1,
                    // Only while its last bit is high.
                    _ => !bit,
                };
                (hold, self.noise == 0 || (self.noise & 4 != 0) != bit)
            }
        };
        STEP | if noise_in { NOISE_IN } else { 0 } | if bit { NOISE_BIT } else { 0 } | if hold { HOLD } else { 0 }
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct TiaSound {
    ch: [Channel; 2],
}

impl TiaSound {
    /// A write to one of the TIA's registers (offset 0..$1F); only the six sound ones matter.
    pub fn write(&mut self, offset: u8, v: u8) {
        let (c, what) = match offset & 0x1F {
            0x15 => (0, 0),
            0x16 => (1, 0),
            0x17 => (0, 1),
            0x18 => (1, 1),
            0x19 => (0, 2),
            0x1A => (1, 2),
            _ => return,
        };
        let ch = &mut self.ch[c];
        match what {
            0 => ch.audc = v & 0x0F,
            1 => ch.audf = v & 0x1F,
            _ => ch.audv = v & 0x0F,
        }
        ch.changed();
    }

    /// One sound clock; returns the two channels' levels added (0 to 30).
    pub fn clock(&mut self) -> u8 {
        self.ch[0].clock();
        self.ch[1].clock();
        self.level()
    }

    /// The two channels' levels added, as they are now.
    pub fn level(&self) -> u8 {
        self.ch[0].out + self.ch[1].out
    }

    /// The level each channel shows now (for the per-channel volume settings).
    pub fn levels(&self) -> (u8, u8) {
        (self.ch[0].out, self.ch[1].out)
    }
}
