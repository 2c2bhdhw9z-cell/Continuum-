//! The TIA's sound against Stella's, clock for clock. Two lists of writes are played: the ones
//! test-programs/sound.asm makes (every AUDC mode, many pitches and volumes), and 60,000 made here
//! at random moments, so sounds change in the middle of each other in every way. The answers are
//! hashes of what Stella's own sound channel plays for the same lists
//! (tests/stella/tia_harness.cpp, which says how to make them again; TIA_LISTS=<dir> writes the
//! lists out for it).

use continuum_atari::cart::Cart;
use continuum_atari::machine::{Atari7800, Region};
use continuum_atari::tia::TiaSound;
use std::fmt::Write;

fn fnv(data: &[u8]) -> u64 {
    data.iter().fold(0xCBF2_9CE4_8422_2325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x0100_0000_01B3))
}

/// Plays `writes` (clocks before each, register, value) for `clocks` clocks.
fn play(writes: &[(u64, u8, u8)], clocks: u64) -> Vec<u8> {
    let mut tia = TiaSound::default();
    let mut next = writes.iter().peekable();
    (0..clocks)
        .map(|at| {
            while let Some(&(_, reg, v)) = next.next_if(|w| w.0 <= at) {
                tia.write(reg, v);
            }
            tia.clock()
        })
        .collect()
}

fn check(name: &str, writes: &[(u64, u8, u8)], clocks: u64) {
    if let Ok(dir) = std::env::var("TIA_LISTS") {
        let mut text = String::new();
        for (at, reg, v) in writes {
            writeln!(text, "{at} {reg} {v}").unwrap();
        }
        writeln!(text, "{clocks} end").unwrap();
        std::fs::write(format!("{dir}/{name}.txt"), text).unwrap();
        return;
    }
    let refs = std::fs::read_to_string(format!("{}/tests/references/tia-stella.txt", env!("CARGO_MANIFEST_DIR"))).unwrap();
    let want: Vec<u64> = refs
        .lines()
        .filter_map(|l| l.strip_prefix(name)?.trim().strip_prefix("block "))
        .map(|h| u64::from_str_radix(h, 16).unwrap())
        .collect();
    assert_eq!(want.len() as u64, clocks / 4096, "{name}: the reference is for another list");
    let ours = play(writes, clocks);
    for (k, (got, want)) in ours.chunks_exact(4096).zip(&want).enumerate() {
        assert_eq!(fnv(got), *want, "{name}: clocks {} to {} differ from Stella's", k * 4096, (k + 1) * 4096);
    }
}

#[test]
fn random_writes_sound_as_on_stella() {
    let mut x = 0x2545_F491u32;
    let mut random = |n: u32| {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        (x >> 8) % n
    };
    let (mut at, mut writes) = (0u64, Vec::new());
    for _ in 0..60_000 {
        // Mostly a few clocks apart, now and then long enough to hear a 511-step noise go round.
        at += if random(50) == 0 { random(3000) } else { random(24) } as u64;
        writes.push((at, 0x15 + random(6) as u8, random(32) as u8));
    }
    check("schedule", &writes, (at / 4096 + 1) * 4096);
}

#[test]
fn the_sound_program_sounds_as_on_stella() {
    let dir = env!("CARGO_MANIFEST_DIR");
    let rom = std::fs::read(format!("{dir}/test-programs/sound.bin")).unwrap();
    let mut h = vec![0u8; 128];
    h[1..10].copy_from_slice(b"ATARI7800");
    h[49..53].copy_from_slice(&(rom.len() as u32).to_be_bytes());
    h.extend(rom);
    let bios = std::fs::read(format!("{dir}/test-programs/bios.bin")).unwrap();
    let mut m = Atari7800::new(Cart::load(&h).unwrap(), Region::Ntsc, Some(bios));
    m.sys.set_tia_period(7_159_090, 31_399, 197);
    m.sys.tia_writes = Some(Vec::new());
    m.sys.tia_log = Some(Vec::new());
    for _ in 0..400 {
        m.run_frame();
    }
    let log = m.sys.tia_log.take().unwrap();
    let clocks = log.len() as u64 / 4096 * 4096;
    let writes = m.sys.tia_writes.take().unwrap();
    // The machine plays each write at the clock it says it does.
    assert!(play(&writes, clocks) == log[..clocks as usize], "the console and its sound chip alone disagree");
    check("program", &writes, clocks);
}

#[test]
fn a_new_volume_is_heard_at_once() {
    let mut tia = TiaSound::default();
    // AUDC 4 is a square wave; at AUDF 31 each half of it lasts 32 clocks.
    for (reg, v) in [(0x15, 4), (0x17, 31), (0x19, 10)] {
        tia.write(reg, v);
    }
    while tia.clock() != 10 {}
    tia.write(0x19, 3);
    assert_eq!(tia.level(), 3);
    assert_eq!(tia.clock(), 3);
}
