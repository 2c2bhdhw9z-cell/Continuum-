//! The memory table achievements, RAM search and RAM cheats read through: right addresses, and
//! the same buffers after a state is loaded or the console restarts (the frontend keeps the
//! pointers it was given).

use continuum_gb::libretro::*;
use continuum_gb::memory_map::{Descriptor, Map, ENV_SET_MEMORY_MAPS};
use std::ffi::c_void;
use std::sync::Mutex;

struct Table(Vec<Descriptor>);
unsafe impl Send for Table {}
static TABLE: Mutex<Table> = Mutex::new(Table(Vec::new()));
static TURN: Mutex<()> = Mutex::new(());

unsafe extern "C" fn env(cmd: u32, data: *mut c_void) -> bool {
    if cmd == ENV_SET_MEMORY_MAPS {
        let m = &*(data as *const Map);
        TABLE.lock().unwrap().0 = std::slice::from_raw_parts(m.descriptors, m.num_descriptors as usize).to_vec();
        return true;
    }
    cmd == 10
}
unsafe extern "C" fn video(_d: *const c_void, _w: u32, _h: u32, _p: usize) {}
unsafe extern "C" fn audio(_d: *const i16, n: usize) -> usize {
    n
}
unsafe extern "C" fn poll() {}
unsafe extern "C" fn input(_p: u32, _d: u32, _i: u32, _id: u32) -> i16 {
    0
}

unsafe fn open(rom: &[u8]) {
    retro_set_environment(env);
    retro_set_video_refresh(video);
    retro_set_audio_sample_batch(audio);
    retro_set_input_poll(poll);
    retro_set_input_state(input);
    retro_init();
    let info = RetroGameInfo { path: std::ptr::null(), data: rom.as_ptr() as *const c_void, size: rom.len(), meta: std::ptr::null() };
    assert!(retro_load_game(&info));
}

unsafe fn close() {
    retro_unload_game();
    retro_deinit();
}

/// The byte the console would find at `address`.
unsafe fn peek(address: usize) -> Option<u8> {
    let t = TABLE.lock().unwrap();
    let d = t.0.iter().find(|d| (d.start..d.start + d.len).contains(&address))?;
    Some(*(d.ptr as *const u8).add(address - d.start))
}

/// Runs, saves, runs on, then loads and restarts: what `counter` names must keep counting, seen
/// through the table given out once at the start.
unsafe fn follows(counter: usize) {
    let table = |()| TABLE.lock().unwrap().0.iter().map(|d| d.ptr as usize).collect::<Vec<_>>();
    let given = table(());
    for _ in 0..5 {
        retro_run();
    }
    let then = peek(counter).unwrap();
    let mut state = vec![0u8; retro_serialize_size()];
    assert!(retro_serialize(state.as_mut_ptr() as *mut c_void, state.len()));
    for _ in 0..7 {
        retro_run();
    }
    let later = peek(counter).unwrap();
    assert_ne!(then, later, "the game counts");
    assert!(retro_unserialize(state.as_ptr() as *const c_void, state.len()));
    assert_eq!(peek(counter), Some(then), "a loaded state is seen through the same table");
    for _ in 0..7 {
        retro_run();
    }
    assert_eq!(peek(counter), Some(later), "and so is what the game does next");
    retro_reset();
    for _ in 0..5 {
        retro_run();
    }
    assert_eq!(peek(counter), Some(then), "and a restart");
    assert_eq!(table(()), given, "nothing was republished");
}

#[test]
fn a_game_boy_games_memory_is_at_its_own_addresses() {
    let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let mut rom = vec![0u8; 0x8000];
    // MBC5 with 32 KB of battery RAM, Color.
    (rom[0x143], rom[0x147], rom[0x149]) = (0x80, 0x1B, 0x03);
    rom[0x100..0x103].copy_from_slice(&[0xC3, 0x50, 0x01]);
    #[rustfmt::skip]
    let code = [
        0x3E, 0x0A, 0xEA, 0x00, 0x00,             // cartridge RAM on
        0x3E, 0x5A, 0xEA, 0x04, 0xA0,             // bank 0, $A004 = $5A
        0x3E, 0x02, 0xEA, 0x00, 0x40,             // bank 2
        0x3E, 0x5B, 0xEA, 0x04, 0xA0,             // $A004 = $5B
        0x3E, 0x03, 0xE0, 0x70,                   // work RAM bank 3
        0x3E, 0x33, 0xEA, 0x07, 0xD0,             // $D007 = $33
        0x3E, 0x01, 0xE0, 0x70,                   // work RAM bank 1
        0x3E, 0x11, 0xEA, 0x07, 0xD0,             // $D007 = $11
        0x3E, 0x44, 0xE0, 0x85,                   // $FF85 = $44
        0xAF, 0xEA, 0x23, 0xC1,                   // $C123 = 0
        0xF0, 0x44, 0xFE, 0x90, 0x20, 0xFA,       // wait for line 144
        0x21, 0x23, 0xC1, 0x34,                   // count it at $C123
        0xF0, 0x44, 0xFE, 0x90, 0x28, 0xFA,       // wait for the line to end
        0x18, 0xEE,
    ];
    rom[0x150..0x150 + code.len()].copy_from_slice(&code);
    rom[0x14D] = rom[0x134..=0x14C].iter().fold(0u8, |a, b| a.wrapping_sub(*b).wrapping_sub(1));
    unsafe {
        open(&rom);
        follows(0xC123);
        assert_eq!(peek(0xD007), Some(0x11), "$D000 is bank 1");
        assert_eq!(peek(0x10000 + 0x1007), Some(0x33), "banks 2 to 7 follow from $10000");
        assert_eq!(peek(0xA004), Some(0x5A), "cartridge RAM bank 0");
        assert_eq!(peek(0x16000 + 0x2004), Some(0x5B), "cartridge RAM bank 2");
        assert_eq!(peek(0xFF85), Some(0x44));
        assert_eq!(peek(0x0101), Some(0x50), "the cartridge");
        close();
    }
}

#[test]
fn both_of_an_advance_games_work_rams_are_there() {
    let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
    #[rustfmt::skip]
    let words = [
        0xE3A00403u32, // mov r0, #0x03000000
        0xE3A01402,    // mov r1, #0x02000000
        0xE3A02077,    // mov r2, #0x77
        0xE5C12010,    // strb r2, [r1, #0x10]
        0xE3A02000,    // mov r2, #0
        0xE3A03301,    // mov r3, #0x04000000
        0xE1D340B6,    // wait: ldrh r4, [r3, #6]
        0xE35400A0,    // cmp r4, #160
        0x1AFFFFFC,    // bne wait
        0xE2822001,    // add r2, r2, #1
        0xE5C02020,    // strb r2, [r0, #0x20]
        0xE1D340B6,    // out: ldrh r4, [r3, #6]
        0xE35400A0,    // cmp r4, #160
        0x0AFFFFFC,    // beq out
        0xEAFFFFF6,    // b wait
    ];
    let mut rom = vec![0u8; 0x10000];
    rom[..4].copy_from_slice(&0xEA00002Eu32.to_le_bytes());
    for (i, w) in words.iter().enumerate() {
        rom[0xC0 + i * 4..0xC4 + i * 4].copy_from_slice(&w.to_le_bytes());
    }
    rom[0xA0..0xA6].copy_from_slice(b"MEMMAP");
    rom[0xB2] = 0x96;
    rom[0xBD] = 0u8.wrapping_sub(rom[0xA0..=0xBC].iter().fold(0u8, |a, b| a.wrapping_add(*b))).wrapping_sub(0x19);
    rom[0x1000..0x100B].copy_from_slice(b"SRAM_V113\0\0");
    unsafe {
        open(&rom);
        follows(0x0300_0020);
        assert_eq!(peek(0x0200_0010), Some(0x77));
        assert_eq!(peek(0x0E00_0000), Some(0xFF), "the save chip");
        assert_eq!(peek(0x0800_00B2), Some(0x96), "the cartridge");
        let t = TABLE.lock().unwrap();
        // RAM cheats count through these two in this order, as mGBA's do.
        let ram: Vec<_> = t.0.iter().filter(|d| d.flags & 4 != 0).map(|d| (d.start, d.len)).collect();
        assert_eq!(ram, [(0x0300_0000, 0x8000), (0x0200_0000, 0x40000)]);
        drop(t);
        close();
    }
}
