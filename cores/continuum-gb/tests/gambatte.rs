//! The Gambatte test suite (sinamas and the pokemon-speedrunning fork, GPL-2.0), prebuilt in
//! c-sp/game-boy-test-roms v7.0: some 3,500 small programs whose right answers were read off a
//! real Game Boy (DMG-08) and a real Color (CPU CGB C). Each one times one thing to the cycle and
//! the file name says what the console showed: `_out<hex>` a number in the top left corner,
//! `_outaudio0`/`_outaudio1` silence or sound, or a picture next to the ROM.
//!
//! The suite is measured, folder by folder, against the counts in `FLOOR`: a folder may only ever
//! pass more. `GAMBATTE=<part of a name>[,<another>]` runs just those and prints each one that is wrong.

mod common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use continuum_gb::gb::{GameBoy, FRAME_CYCLES};

/// The hexadecimal digits the programs draw, one byte a row, leftmost pixel in bit 7.
const DIGITS: [[u8; 8]; 16] = [
    [0x00, 0x7F, 0x41, 0x41, 0x41, 0x41, 0x41, 0x7F],
    [0x00, 0x08, 0x08, 0x08, 0x08, 0x08, 0x08, 0x08],
    [0x00, 0x7F, 0x01, 0x01, 0x7F, 0x40, 0x40, 0x7F],
    [0x00, 0x7F, 0x01, 0x01, 0x3F, 0x01, 0x01, 0x7F],
    [0x00, 0x41, 0x41, 0x41, 0x7F, 0x01, 0x01, 0x01],
    [0x00, 0x7F, 0x40, 0x40, 0x7E, 0x01, 0x01, 0x7E],
    [0x00, 0x7F, 0x40, 0x40, 0x7F, 0x41, 0x41, 0x7F],
    [0x00, 0x7F, 0x01, 0x02, 0x04, 0x08, 0x10, 0x10],
    [0x00, 0x3E, 0x41, 0x41, 0x3E, 0x41, 0x41, 0x3E],
    [0x00, 0x7F, 0x41, 0x41, 0x7F, 0x01, 0x01, 0x7F],
    [0x00, 0x08, 0x22, 0x41, 0x7F, 0x41, 0x41, 0x41],
    [0x00, 0x7E, 0x41, 0x41, 0x7E, 0x41, 0x41, 0x7E],
    [0x00, 0x3E, 0x41, 0x40, 0x40, 0x40, 0x41, 0x3E],
    [0x00, 0x7E, 0x41, 0x41, 0x41, 0x41, 0x41, 0x7E],
    [0x00, 0x7F, 0x40, 0x40, 0x7F, 0x40, 0x40, 0x7F],
    [0x00, 0x7F, 0x40, 0x40, 0x7F, 0x40, 0x40, 0x40],
];

enum Want {
    Digits(String),
    Sound(bool),
    Picture(PathBuf),
}

struct Case {
    rom: PathBuf,
    name: String,
    folder: String,
    cgb: bool,
    want: Want,
}

fn roms(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            roms(&p, out);
        } else if p.extension().is_some_and(|x| x == "gb" || x == "gbc") {
            out.push(p);
        }
    }
}

/// What follows `tag` in the file name, as the suite's own runner reads it.
fn want_after(stem: &str, tag: &str) -> Want {
    let rest = &stem[stem.find(tag).unwrap() + tag.len()..];
    match rest {
        r if r.starts_with("audio0") => Want::Sound(false),
        r if r.starts_with("audio1") => Want::Sound(true),
        r => Want::Digits(r.chars().take_while(char::is_ascii_hexdigit).collect()),
    }
}

fn cases(dir: &Path) -> Vec<Case> {
    let mut files = Vec::new();
    roms(dir, &mut files);
    files.sort();
    let mut out = Vec::new();
    for rom in files {
        let name = rom.strip_prefix(dir).unwrap().to_string_lossy().to_string();
        let folder = name.split_once('/').map_or("(top)", |(f, _)| f).to_string();
        let stem = rom.file_stem().unwrap().to_string_lossy().to_string();
        let mut add = |cgb, want| {
            out.push(Case { rom: rom.clone(), name: name.clone(), folder: folder.clone(), cgb, want });
        };
        if stem.contains("dmg08_cgb04c_out") {
            add(false, want_after(&stem, "dmg08_cgb04c_out"));
            add(true, want_after(&stem, "dmg08_cgb04c_out"));
        } else if stem.contains("dmg08_out") {
            add(false, want_after(&stem, "dmg08_out"));
            if stem.contains("cgb04c_out") {
                add(true, want_after(&stem, "cgb04c_out"));
            }
        } else if stem.contains("_out") {
            add(true, want_after(&stem, "_out"));
        }
        let png = |tag: &str| Some(rom.with_file_name(format!("{stem}_{tag}.png"))).filter(|p| p.exists());
        if let Some(p) = png("dmg08_cgb04c") {
            add(false, Want::Picture(p.clone()));
            add(true, Want::Picture(p));
        } else {
            if let Some(p) = png("cgb04c") {
                add(true, Want::Picture(p));
            }
            if let Some(p) = png("dmg08") {
                add(false, Want::Picture(p));
            }
        }
    }
    out
}

/// A Color's colour the way the suite's pictures were made from it.
fn suite_colour(rgb: u32) -> u32 {
    let (r, g, b) = (rgb >> 19 & 31, rgb >> 11 & 31, rgb >> 3 & 31);
    ((r * 13 + g * 2 + b) >> 1) << 16 | ((g * 3 + b) << 1) << 8 | (r * 3 + g * 2 + b * 11) >> 1
}

fn png_rgb(path: &Path) -> Vec<u32> {
    let mut d = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(path).unwrap()));
    d.set_transformations(png::Transformations::normalize_to_color8());
    let mut r = d.read_info().unwrap();
    let mut buf = vec![0; r.output_buffer_size()];
    let info = r.next_frame(&mut buf).unwrap();
    let n = info.color_type.samples();
    buf[..info.buffer_size()]
        .chunks(n)
        .map(|p| if n < 3 { u32::from(p[0]) * 0x01_0101 } else { u32::from(p[0]) << 16 | u32::from(p[1]) << 8 | u32::from(p[2]) })
        .collect()
}

/// The digits on the top row of the screen, `?` for anything else, as many as were asked for.
fn digits(frame: &[u32], n: usize) -> String {
    (0..n)
        .map(|i| {
            let mut rows = [0u8; 8];
            for (y, row) in rows.iter_mut().enumerate() {
                for x in 0..8 {
                    match frame[y * 160 + i * 8 + x] & 0xF8_F8F8 {
                        0 => *row |= 0x80 >> x,
                        0xF8_F8F8 => {}
                        _ => return '?',
                    }
                }
            }
            DIGITS.iter().position(|d| *d == rows).map_or('?', |d| char::from_digit(d as u32, 16).unwrap().to_ascii_uppercase())
        })
        .collect()
}

/// Runs one case; `Err` says what came out instead.
fn run(c: &Case, exact: bool) -> Result<(), String> {
    let data = std::fs::read(&c.rom).unwrap();
    let mut gb = GameBoy::new_mode(data, c.cgb).map_err(|e| e.to_string())?;
    // The Color the answers were read off is a CPU CGB C.
    gb.set_cgb_revision(continuum_gb::ppu::CgbRev::C);
    gb.bus.ppu.exact = exact;
    // The suite's own runner looks at the sixteenth frame's worth of picture and sound.
    let run_to = |gb: &mut GameBoy, frames: u64| {
        while gb.bus.dots < frames * FRAME_CYCLES {
            gb.cpu.step(&mut gb.bus);
        }
    };
    run_to(&mut gb, 15);
    gb.bus.apu.samples.clear();
    run_to(&mut gb, 16);
    let screen = &gb.bus.ppu.frame;
    match &c.want {
        Want::Digits(d) => {
            let got = digits(screen, d.len());
            if got.eq_ignore_ascii_case(d) { Ok(()) } else { Err(format!("want {d} got {got}")) }
        }
        Want::Sound(on) => {
            let s = &gb.bus.apu.samples;
            let moved = s.iter().any(|v| v.abs_diff(s[0]) > 8);
            if moved == *on { Ok(()) } else { Err(format!("want sound {on} got {moved}")) }
        }
        Want::Picture(p) => {
            let want = png_rgb(p);
            let wrong = screen
                .iter()
                .zip(&want)
                .filter(|(g, w)| {
                    let g = if c.cgb { suite_colour(**g) } else { **g };
                    (g ^ **w) & 0xF8_F8F8 != 0
                })
                .count();
            if wrong == 0 { Ok(()) } else { Err(format!("{wrong} pixels differ")) }
        }
    }
}

/// How many of each console's folder pass. These only ever go up.
const FLOOR: &[(&str, usize)] = &[
    ("cgb:bgen", 1), // of 2
    ("cgb:bgtiledata", 18), // of 18
    ("cgb:bgtilemap", 24), // of 24
    ("cgb:cgbpal_m3", 40), // of 44
    ("cgb:display_startstate", 10), // of 10
    ("cgb:div", 6), // of 6
    ("cgb:dma", 217), // of 229
    ("cgb:enable_display", 115), // of 116
    ("cgb:halt", 83), // of 83
    ("cgb:irq_precedence", 44), // of 44
    ("cgb:lcd_offset", 42), // of 62
    ("cgb:lcdirq_precedence", 31), // of 31
    ("cgb:ly0", 58), // of 63
    ("cgb:lyc0int_m0irq", 4), // of 4
    ("cgb:lyc153int_m2irq", 8), // of 10
    ("cgb:lycEnable", 133), // of 147
    ("cgb:lycint_ly", 4), // of 4
    ("cgb:lycint_lycflag", 8), // of 8
    ("cgb:lycint_lycirq", 2), // of 2
    ("cgb:lycint_m0stat", 4), // of 4
    ("cgb:lycm2int", 9), // of 9
    ("cgb:lywrite", 4), // of 4
    ("cgb:m0enable", 87), // of 98
    ("cgb:m0int_m0irq", 2), // of 2
    ("cgb:m0int_m0stat", 8), // of 8
    ("cgb:m0int_m3stat", 4), // of 4
    ("cgb:m1", 92), // of 109
    ("cgb:m2enable", 67), // of 78
    ("cgb:m2int_m0irq", 40), // of 40
    ("cgb:m2int_m0stat", 4), // of 4
    ("cgb:m2int_m2irq", 12), // of 12
    ("cgb:m2int_m2stat", 6), // of 6
    ("cgb:m2int_m3stat", 34), // of 34
    ("cgb:miscmstatirq", 137), // of 140
    ("cgb:oam_access", 43), // of 45
    ("cgb:oamdma", 406), // of 418
    ("cgb:scx_during_m3", 94), // of 97
    ("cgb:scy", 43), // of 43
    ("cgb:serial", 44), // of 46
    ("cgb:sound", 146), // of 161
    ("cgb:speedchange", 230), // of 242
    ("cgb:sprites", 377), // of 380
    ("cgb:tima", 117), // of 119
    ("cgb:undef_ops", 10), // of 10
    ("cgb:vram_m3", 33), // of 35
    ("cgb:vramw_m3end", 24), // of 24
    ("cgb:window", 260), // of 273
    ("dmg:bgtiledata", 16), // of 16
    ("dmg:bgtilemap", 16), // of 16
    ("dmg:display_startstate", 4), // of 4
    ("dmg:div", 2), // of 2
    ("dmg:dmgpalette_during_m3", 9), // of 17
    ("dmg:enable_display", 67), // of 68
    ("dmg:halt", 75), // of 75
    ("dmg:irq_precedence", 20), // of 20
    ("dmg:lcdirq_precedence", 31), // of 31
    ("dmg:ly0", 32), // of 33
    ("dmg:lyc0int_m0irq", 2), // of 2
    ("dmg:lyc153int_m2irq", 6), // of 6
    ("dmg:lycEnable", 74), // of 78
    ("dmg:lycint_ly", 2), // of 2
    ("dmg:lycint_lycflag", 4), // of 4
    ("dmg:lycint_lycirq", 2), // of 2
    ("dmg:lycint_m0stat", 2), // of 2
    ("dmg:lycm2int", 9), // of 9
    ("dmg:lywrite", 4), // of 4
    ("dmg:m0enable", 65), // of 69
    ("dmg:m0int_m0irq", 2), // of 2
    ("dmg:m0int_m0stat", 4), // of 4
    ("dmg:m0int_m3stat", 2), // of 2
    ("dmg:m1", 56), // of 61
    ("dmg:m2enable", 35), // of 42
    ("dmg:m2int_m0irq", 32), // of 32
    ("dmg:m2int_m0stat", 2), // of 2
    ("dmg:m2int_m2irq", 6), // of 6
    ("dmg:m2int_m2stat", 2), // of 2
    ("dmg:m2int_m3stat", 10), // of 10
    ("dmg:miscmstatirq", 137), // of 139
    ("dmg:oam_access", 24), // of 24
    ("dmg:oamdma", 380), // of 393
    ("dmg:scx_during_m3", 41), // of 44
    ("dmg:scy", 24), // of 24
    ("dmg:serial", 36), // of 36
    ("dmg:sound", 125), // of 139
    ("dmg:speedchange", 2), // of 2
    ("dmg:sprites", 95), // of 96
    ("dmg:tima", 113), // of 113
    ("dmg:undef_ops", 10), // of 10
    ("dmg:vram_m3", 15), // of 15
    ("dmg:vramw_m3end", 12), // of 12
    ("dmg:window", 191), // of 203
];

#[test]
fn gambatte_report() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("test-roms/gambatte");
    let only = std::env::var("GAMBATTE").ok();
    let mut all = cases(&dir);
    if all.is_empty() {
        common::skipped("Gambatte's tests not fetched");
        return;
    }
    if let Some(o) = &only {
        all.retain(|c| o.split(',').any(|part| c.name.contains(part)));
    }
    let next = AtomicUsize::new(0);
    let results = Mutex::new(vec![None; all.len()]);
    std::thread::scope(|s| {
        for _ in 0..std::thread::available_parallelism().map_or(4, usize::from) {
            s.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some(c) = all.get(i) else { break };
                let r = run(c, true);
                results.lock().unwrap()[i] = Some(r);
            });
        }
    });
    let results = results.into_inner().unwrap();
    let mut tally: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    for (c, r) in all.iter().zip(&results) {
        let console = if c.cgb { "cgb" } else { "dmg" };
        let t = tally.entry(format!("{console}:{}", c.folder)).or_default();
        t.1 += 1;
        match r.as_ref().unwrap() {
            Ok(()) => t.0 += 1,
            Err(e) if only.is_some() || std::env::var_os("GAMBATTE_FAILS").is_some() => eprintln!("FAIL {console}:{} {e}", c.name),
            Err(_) => {}
        }
    }
    let (pass, total) = tally.values().fold((0, 0), |a, t| (a.0 + t.0, a.1 + t.1));
    for (k, (p, n)) in &tally {
        eprintln!("GAMBATTE {k} {p}/{n}");
    }
    eprintln!("GAMBATTE total {pass}/{total}");
    if only.is_none() {
        for (folder, least) in FLOOR {
            let got = tally.get(*folder).map_or(0, |t| t.0);
            assert!(got >= *least, "Gambatte {folder} regressed: {got} pass, {least} did");
        }
    }
}
