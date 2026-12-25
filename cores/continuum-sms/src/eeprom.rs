//! The 93C46 save chip in a few Game Gear baseball cartridges: 64 words of 16 bits, read and
//! written one bit at a time over three lines (chip select, clock, data in) and one back.
//!
//! From the chip's data sheet (Microchip 93C46B, 16-bit organisation): with the chip selected, a
//! start bit (1), two bits of command and six of address, on the clock's rising edges. Writing and
//! erasing are locked until the "write enable" command. Its memory is the cartridge's save (the low
//! byte of each word first), which the bus owns and passes in.

use serde::{Deserialize, Serialize};

/// Bytes the chip holds.
pub const SIZE: usize = 128;

const DATA: u8 = 1;
const CLOCK: u8 = 2;
const SELECT: u8 = 4;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
enum Step {
    /// Waiting for the start bit.
    #[default]
    Idle,
    /// Taking the command and address: the bits so far and how many.
    Command(u8, u8),
    /// Sending words out from this address: the next bit's place.
    Reading(u8, u8),
    /// Taking a word: where it goes (none: every word), the bits so far and how many.
    Writing(Option<u8>, u16, u8),
    /// A whole word taken, stored when the chip is let go (chip select falling).
    Ready(Option<u8>, u16),
    /// The command is done: nothing more until the chip is let go.
    Done,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Eeprom {
    /// The cartridge has the chip switched in at $8000 (bit 3 of $FFFC).
    pub on: bool,
    lines: u8,
    out: bool,
    unlocked: bool,
    step: Step,
}

impl Default for Eeprom {
    fn default() -> Eeprom {
        Eeprom { on: false, lines: 0, out: true, unlocked: false, step: Step::Idle }
    }
}

fn store(mem: &mut [u8], at: Option<u8>, v: u16) {
    for (i, w) in mem[..SIZE].chunks_exact_mut(2).enumerate() {
        if at.is_none_or(|a| usize::from(a) == i) {
            w.copy_from_slice(&v.to_le_bytes());
        }
    }
}

impl Eeprom {
    /// $FFFC: bit 7 resets the chip, bit 3 switches it in at $8000.
    pub fn control(&mut self, v: u8) {
        if v & 0x80 != 0 {
            *self = Eeprom::default();
        }
        self.on = v & 0x08 != 0;
    }

    /// What $8000 reads: the lines as last driven, the data line showing the chip's answer.
    pub fn read(&self) -> u8 {
        (self.lines & SELECT) | CLOCK | u8::from(self.out)
    }

    /// $8000 written: drives the three lines. True when the memory changed.
    pub fn write(&mut self, v: u8, mem: &mut [u8]) -> bool {
        let before = std::mem::replace(&mut self.lines, v & (DATA | CLOCK | SELECT));
        if v & SELECT == 0 {
            // Let go: a word fully taken is stored now, and the chip answers "ready" from here on
            // (a real one takes a few milliseconds).
            let step = std::mem::take(&mut self.step);
            self.out = true;
            if let (Step::Ready(at, word), true) = (step, self.unlocked) {
                store(mem, at, word);
                return true;
            }
            return false;
        }
        if v & CLOCK == 0 || before & CLOCK != 0 {
            return false;
        }
        let bit = v & DATA;
        self.step = match std::mem::take(&mut self.step) {
            Step::Idle if bit == 0 => Step::Idle,
            Step::Idle => Step::Command(0, 0),
            Step::Command(bits, n) if n < 7 => Step::Command(bits << 1 | bit, n + 1),
            Step::Command(bits, _) => {
                let (command, at) = ((bits << 1 | bit) >> 6, (bits << 1 | bit) & 0x3F);
                match (command, at >> 4) {
                    (2, _) => {
                        // A 0 comes out ahead of the word's first bit.
                        self.out = false;
                        Step::Reading(at, 0)
                    }
                    (1, _) => Step::Writing(Some(at), 0, 0),
                    (3, _) => Step::Ready(Some(at), 0xFFFF),
                    (_, 1) => Step::Writing(None, 0, 0),
                    (_, 2) => Step::Ready(None, 0xFFFF),
                    (_, lock) => {
                        self.unlocked = lock == 3;
                        Step::Done
                    }
                }
            }
            Step::Reading(at, n) => {
                let i = usize::from(at) * 2;
                let word = u16::from_le_bytes([mem[i], mem[i + 1]]);
                self.out = word & (0x8000 >> n) != 0;
                // Clocked on, it runs into the next word.
                if n == 15 { Step::Reading((at + 1) & 0x3F, 0) } else { Step::Reading(at, n + 1) }
            }
            Step::Writing(at, word, 15) => Step::Ready(at, word << 1 | u16::from(bit)),
            Step::Writing(at, word, n) => Step::Writing(at, word << 1 | u16::from(bit), n + 1),
            done => done,
        };
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Selects the chip, sends `n` bits of `v`, first the start bit, and leaves it selected.
    fn send(e: &mut Eeprom, mem: &mut [u8], v: u32, n: u32) {
        for i in (0..n).rev() {
            let d = (v >> i & 1) as u8;
            e.write(SELECT | d, mem);
            e.write(SELECT | CLOCK | d, mem);
        }
    }

    fn word(e: &mut Eeprom, mem: &mut [u8], at: u32) -> u16 {
        send(e, mem, 0b110 << 6 | at, 9);
        assert_eq!(e.read() & 1, 0, "a 0 first");
        let mut v = 0;
        for _ in 0..16 {
            send(e, mem, 0, 1);
            v = v << 1 | u16::from(e.read() & 1);
        }
        e.write(0, mem);
        v
    }

    #[test]
    fn a_word_is_kept_only_once_writing_is_switched_on() {
        let (mut e, mut mem) = (Eeprom::default(), vec![0xFF; SIZE]);
        let write = |e: &mut Eeprom, mem: &mut [u8]| {
            send(e, mem, 0b101 << 6 | 5, 9);
            send(e, mem, 0xBEEF, 16);
            e.write(0, mem)
        };
        assert!(!write(&mut e, &mut mem), "locked at power-on");
        assert_eq!(word(&mut e, &mut mem, 5), 0xFFFF);
        send(&mut e, &mut mem, 0b100_11_0000, 9);
        e.write(0, &mut mem);
        assert!(write(&mut e, &mut mem));
        assert_eq!(word(&mut e, &mut mem, 5), 0xBEEF);
        assert_eq!(mem[10..12], [0xEF, 0xBE], "the low byte first in the save");
        send(&mut e, &mut mem, 0b111 << 6 | 5, 9); // erase it
        e.write(0, &mut mem);
        assert_eq!(word(&mut e, &mut mem, 5), 0xFFFF);
        send(&mut e, &mut mem, 0b100_01_0000, 9); // every word
        send(&mut e, &mut mem, 0x1234, 16);
        e.write(0, &mut mem);
        assert_eq!((word(&mut e, &mut mem, 0), word(&mut e, &mut mem, 63)), (0x1234, 0x1234));
        send(&mut e, &mut mem, 0b100_00_0000, 9); // locked again
        e.write(0, &mut mem);
        assert!(!write(&mut e, &mut mem));
    }

    #[test]
    fn a_read_runs_on_into_the_next_word() {
        let (mut e, mut mem) = (Eeprom::default(), vec![0; SIZE]);
        mem[126..].copy_from_slice(&[0x01, 0x80]);
        mem[..2].copy_from_slice(&[0x34, 0x12]);
        send(&mut e, &mut mem, 0b110 << 6 | 63, 9);
        let mut v = 0u32;
        for _ in 0..32 {
            send(&mut e, &mut mem, 0, 1);
            v = v << 1 | u32::from(e.read() & 1);
        }
        assert_eq!(v, 0x8001_1234);
    }
}
