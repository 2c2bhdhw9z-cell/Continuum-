//! The Game Boy Printer from the setting to the picture file: a small game sends a real print
//! over the link port, and a PNG of it lands in the save folder. With the setting off nothing is
//! plugged in.

use continuum_gb::libretro::*;
use std::ffi::{c_char, c_void, CStr, CString};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

static APP: Mutex<Option<(CString, bool, bool)>> = Mutex::new(None);
static TURN: Mutex<()> = Mutex::new(());

#[repr(C)]
struct Variable {
    key: *const c_char,
    value: *const c_char,
}

unsafe extern "C" fn env(cmd: u32, data: *mut c_void) -> bool {
    let app = APP.lock().unwrap();
    let (dir, printer, ahead) = app.as_ref().unwrap();
    match cmd {
        10 => true,
        31 => {
            *(data as *mut *const c_char) = dir.as_ptr();
            true
        }
        15 => {
            let v = &mut *(data as *mut Variable);
            let key = CStr::from_ptr(v.key);
            v.value = if key == c"cboy_printer" && *printer {
                c"on".as_ptr()
            } else if key == c"cboy_run_ahead" && *ahead {
                c"2".as_ptr()
            } else {
                return false;
            };
            true
        }
        _ => false,
    }
}
unsafe extern "C" fn video(_d: *const c_void, _w: u32, _h: u32, _p: usize) {}
unsafe extern "C" fn audio(_d: *const i16, n: usize) -> usize {
    n
}
unsafe extern "C" fn poll() {}
unsafe extern "C" fn input(_p: u32, _d: u32, _i: u32, _id: u32) -> i16 {
    0
}

fn packet(command: u8, data: &[u8]) -> Vec<u8> {
    let mut p = vec![0x88, 0x33, command, 0, data.len() as u8, (data.len() >> 8) as u8];
    p.extend(data);
    let sum: u16 = p[2..].iter().map(|b| u16::from(*b)).sum();
    p.extend(sum.to_le_bytes());
    p.extend([0, 0]); // the answer: $81, then the status
    p
}

/// Sends one page of 32 lines, white above and black below, and leaves the last answer at $C000.
fn game() -> Vec<u8> {
    let mut sent = packet(0x01, &[]);
    sent.extend(packet(0x04, &[0x00; 640]));
    sent.extend(packet(0x04, &[0xFF; 640]));
    sent.extend(packet(0x04, &[]));
    sent.extend(packet(0x02, &[1, 0x13, 0xE4, 0x40]));
    let end = 0x1000 + sent.len();
    let mut rom = vec![0u8; 0x8000];
    rom[0x100..0x104].copy_from_slice(&[0x00, 0xC3, 0x50, 0x01]);
    rom[0x134..0x139].copy_from_slice(b"PRINT");
    #[rustfmt::skip]
    let code = [
        0x21, 0x00, 0x10,             // LD HL,$1000
        0x2A, 0xE0, 0x01,             // next: LD A,(HL+) / LDH ($01),A
        0x3E, 0x81, 0xE0, 0x02,       // start the transfer
        0xF0, 0x02, 0x87, 0x38, 0xFB, // wait for bit 7 of $FF02 to fall
        0xF0, 0x01, 0xEA, 0x00, 0xC0, // what came back
        0x7C, 0xFE, (end >> 8) as u8, 0x20, 0xEA, // HL at the end?
        0x7D, 0xFE, end as u8, 0x20, 0xE5,
        0x18, 0xFE,
    ];
    rom[0x150..0x150 + code.len()].copy_from_slice(&code);
    rom[0x1000..end].copy_from_slice(&sent);
    rom[0x14D] = rom[0x134..=0x14C].iter().fold(0u8, |a, b| a.wrapping_sub(*b).wrapping_sub(1));
    rom
}

/// Plays the game for ten seconds and returns the pictures it left, and its last answer.
fn play(dir: &Path, printer: bool, ahead: bool) -> (Vec<PathBuf>, u8) {
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir).unwrap();
    *APP.lock().unwrap() = Some((CString::new(dir.to_str().unwrap()).unwrap(), printer, ahead));
    let rom = game();
    let answer;
    unsafe {
        retro_set_environment(env);
        retro_set_video_refresh(video);
        retro_set_audio_sample_batch(audio);
        retro_set_input_poll(poll);
        retro_set_input_state(input);
        retro_init();
        let info = RetroGameInfo { path: std::ptr::null(), data: rom.as_ptr() as *const c_void, size: rom.len(), meta: std::ptr::null() };
        assert!(retro_load_game(&info));
        for _ in 0..600 {
            retro_run();
        }
        answer = *(retro_get_memory_data(2) as *const u8);
        retro_unload_game();
        retro_deinit();
    }
    let files = std::fs::read_dir(dir.join("Game Boy Printer")).map(|d| d.map(|f| f.unwrap().path()).collect()).unwrap_or_default();
    (files, answer)
}

#[test]
fn what_a_game_prints_is_saved_as_a_picture() {
    let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::env::temp_dir().join(format!("cboy-printer-{}", std::process::id()));
    // Run-ahead plays frames and takes them back: the printer must not hear those.
    for ahead in [false, true] {
        let (files, status) = play(&dir, true, ahead);
        assert_eq!(status, 0x08, "the printer answered that it had a picture to print");
        assert_eq!(files.len(), 1, "{files:?}");
        let name = files[0].file_name().unwrap().to_str().unwrap();
        assert!(name.starts_with("PRINT 20") && name.ends_with(".png"), "{name}");
        let png = std::fs::read(&files[0]).unwrap();
        assert_eq!(png[16..24], [0, 0, 2, 128, 0, 0, 0, 128], "160 by 32, four times the size");
        // One uncompressed block follows the headers: 161 bytes a row, top row white, last black.
        let rows = &png[33 + 8 + 2 + 5..];
        assert!(rows[1..161].iter().all(|b| *b == 0xFF));
        assert!(rows[127 * 161 + 1..128 * 161].iter().all(|b| *b == 0));
    }
    let (files, status) = play(&dir, false, false);
    assert_eq!((files.len(), status), (0, 0xFF), "off: nothing is plugged in");
    let _ = std::fs::remove_dir_all(&dir);
}
