//! mGBA's own test suite (https://github.com/mgba-emu/suite), the ROM its author builds and
//! publishes (`scripts/fetch-test-roms.sh` gets it). Drives its menu with key presses, reads each
//! part's own `passes` and `totalResults`, and takes the failing lines from the log it keeps in
//! the cartridge's save memory.
//!
//! The published ROM and not one built here: the expected values were measured on a console with
//! that ROM, and they count the cycles of its own interrupt handler and library code. One built
//! with another compiler and a stand-in library misses hundreds of them on a real console too.
//!
//! `MGBA_SUITE=<part of a name>` runs some of it and prints every failing line.

mod common;

use continuum_gb::gba::Gba;
use std::path::PathBuf;

const KEY_A: u16 = 0x0001;
const KEY_START: u16 = 0x0008;
const KEY_RIGHT: u16 = 0x0010;
const KEY_DOWN: u16 = 0x0080;

/// The parts in menu order, and how many of each have to pass.
const FLOOR: [(&str, u32); 13] = [
    ("Memory tests", 1552),
    ("I/O read tests", 130),
    ("Timing tests", 2020),
    ("Timer count-up tests", 936),
    ("Timer IRQ tests", 90),
    ("Shifter tests", 140),
    ("Carry tests", 93),
    ("Multiply long tests", 72),
    ("BIOS math tests", 615),
    ("DMA tests", 1244),
    ("SIO register R/W tests", 90),
    ("SIO timing tests", 8),
    // The two that fail beside "Hblank" and "Break" at each end can come and go by luck: "Flip"
    // counts passes of an eight-cycle loop, and the console's figures (135 cycles from the timer
    // read before it) are not ones that this ROM's loop can give from where it starts, so they
    // were noted with another build of it. Its cycles are the ones the SIO tests need.
    ("Misc. edge case tests", 5),
];

fn rom() -> Option<Vec<u8>> {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("test-roms/mgba-suite-rom/suite.gba");
    std::fs::read(p).ok()
}

/// Where a part keeps its two counters: `struct TestSuite` in ROM starts with a pointer to the
/// part's name and has pointers to `passes` and `totalResults` at $14 and $18.
fn counters(rom: &[u8], name: &str) -> (u32, u32) {
    let text: Vec<u8> = name.bytes().chain([0]).collect();
    let word = |o: usize| u32::from_le_bytes(rom[o..o + 4].try_into().unwrap());
    for at in rom.windows(text.len()).enumerate().filter(|(_, w)| *w == &text[..]).map(|(i, _)| i) {
        let ptr = 0x0800_0000 + at as u32;
        for o in (0..rom.len() - 0x1C).step_by(4) {
            let (passes, total) = (word(o + 0x14), word(o + 0x18));
            if word(o) == ptr && [passes, total].iter().all(|a| (0x0200_0000..0x0400_0000).contains(a)) {
                return (passes, total);
            }
        }
    }
    panic!("{name}: not in the ROM");
}

fn frames(gba: &mut Gba, n: usize) {
    for _ in 0..n {
        gba.run_frame();
    }
}

fn press(gba: &mut Gba, key: u16) {
    gba.set_keys(key);
    frames(gba, 3);
    gba.set_keys(0);
    frames(gba, 3);
}

/// The failing lines of the log, each with the test it belongs to.
fn failures(gba: &Gba) -> Vec<String> {
    let mut header = String::new();
    let mut out = Vec::new();
    for l in gba.bus.save.data.split(|b| *b == b'\n' || *b == 0) {
        if l.is_empty() || !l.iter().all(|c| (0x20..0x7F).contains(c)) {
            continue;
        }
        let l = String::from_utf8_lossy(l).into_owned();
        if l.contains("FAIL") {
            out.push(format!("{l} [{header}]"));
        } else if l.contains(" test: ") {
            header = l;
        }
    }
    out
}

fn run_part(rom: &[u8], i: usize) -> (u32, u32, Vec<String>) {
    let (passes, total) = counters(rom, FLOOR[i].0);
    let mut gba = Gba::new(rom.to_vec());
    frames(&mut gba, 60);
    for _ in 0..i {
        press(&mut gba, KEY_DOWN);
    }
    press(&mut gba, KEY_A);
    // Done once the counters have stood still for half a second.
    let (mut last, mut still) = ((0, 0), 0);
    for _ in 0..1800 {
        frames(&mut gba, 10);
        let now = (gba.bus.peek32(passes), gba.bus.peek32(total));
        still = if now.1 > 0 && now == last { still + 1 } else { 0 };
        last = now;
        if still == 3 {
            break;
        }
    }
    (last.0, last.1, failures(&gba))
}

#[test]
fn mgba_suite() {
    let Some(rom) = rom() else {
        common::skipped("test-roms/mgba-suite-rom/suite.gba not found");
        return;
    };
    let only = std::env::var("MGBA_SUITE").ok();
    let rom = &rom;
    let only_ref = &only;
    let results: Vec<_> = std::thread::scope(|s| {
        let runs: Vec<_> = (0..FLOOR.len())
            .filter(|i| only_ref.as_ref().is_none_or(|o| FLOOR[*i].0.contains(o.as_str())))
            .map(|i| (i, s.spawn(move || run_part(rom, i))))
            .collect();
        runs.into_iter().map(|(i, r)| (i, r.join().unwrap())).collect()
    });
    let (mut p, mut t, mut low) = (0, 0, Vec::new());
    for (i, (passes, total, fails)) in &results {
        let (name, floor) = FLOOR[*i];
        println!("MGBA {name}: {passes}/{total}");
        for f in fails {
            println!("  FAIL {f}");
        }
        p += passes;
        t += total;
        if passes < &floor {
            low.push(format!("{name}: {passes}, was {floor}"));
        }
    }
    println!("MGBA total: {p}/{t}");
    assert!(low.is_empty(), "fewer pass than before: {low:?}");
}

/// The Video part has no counters: each test draws a picture and, one press to the right, the
/// same picture as a console shows it. The second number is how many of its 38,400 dots may
/// differ.
///
/// "Layer toggle 2" is 14 dots off, the first eight on lines 65 and 146: a background switched
/// on as the line starts shows a tile left over from the last line it was on.
const PICTURES: [(&str, usize); 7] = [
    ("Basic Mode 3", 0),
    ("Basic Mode 4", 0),
    ("Degenerate OBJ transforms", 0),
    ("Layer toggle", 0),
    ("Layer toggle 2", 14),
    ("OAM Update Delay", 0),
    ("Window offscreen reset", 0),
];

fn picture_differs(rom: &[u8], i: usize) -> usize {
    let mut gba = Gba::new(rom.to_vec());
    gba.bus.ppu.obj_limit = true;
    frames(&mut gba, 60);
    for _ in 0..FLOOR.len() {
        press(&mut gba, KEY_DOWN);
    }
    press(&mut gba, KEY_A);
    for _ in 0..i {
        press(&mut gba, KEY_DOWN);
    }
    press(&mut gba, KEY_A);
    press(&mut gba, KEY_START); // hides the label that says which of the two this is
    frames(&mut gba, 10);
    let ours = gba.bus.ppu.frame.clone();
    assert!(ours.iter().any(|p| *p != ours[0]), "{}: nothing drawn", PICTURES[i].0);
    press(&mut gba, KEY_RIGHT);
    frames(&mut gba, 10);
    ours.iter().zip(&gba.bus.ppu.frame).filter(|(a, b)| a != b).count()
}

#[test]
fn mgba_suite_pictures() {
    let Some(rom) = rom() else {
        common::skipped("test-roms/mgba-suite-rom/suite.gba not found");
        return;
    };
    let mut worse = Vec::new();
    for (i, (name, allowed)) in PICTURES.iter().enumerate() {
        let n = picture_differs(&rom, i);
        println!("MGBA Video {name}: {}", if n == 0 { "PASS".into() } else { format!("FAIL {n} dots differ") });
        if n > *allowed {
            worse.push(format!("{name}: {n} dots, was {allowed}"));
        }
    }
    assert!(worse.is_empty(), "{worse:?}");
}
