//! `RETRO_ENVIRONMENT_SET_MEMORY_MAPS`: where the console's memory is, in the console's own
//! addresses, for achievements, RAM search and RAM cheats.
//!
//! `retro_get_memory_data` can only hand out one block of system RAM. The Advance has two and a
//! Game Boy's sits at `$C000`, so without this a frontend guesses, and guesses wrong.
//!
//! The table follows the conventions the frontends already know: the Advance's is laid out in
//! mGBA's order (internal work RAM, then external: a RAM cheat's address counts through the
//! `SYSTEM_RAM` blocks in the order they are listed), and the Color's banked memory sits at the
//! addresses rcheevos reserves for it, `$10000` for work RAM banks 2 to 7 and `$16000` for
//! cartridge RAM banks 1 to 15.

use crate::gb::GameBoy;
use crate::gba::Gba;
use std::ffi::{c_char, c_void};

/// libretro.h: `36 | RETRO_ENVIRONMENT_EXPERIMENTAL`.
pub const ENV_SET_MEMORY_MAPS: u32 = 36 | 0x10000;
const CONST: u64 = 1 << 0;
const SYSTEM_RAM: u64 = 1 << 2;
const SAVE_RAM: u64 = 1 << 3;
const VIDEO_RAM: u64 = 1 << 4;

/// libretro.h `struct retro_memory_descriptor`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Descriptor {
    pub flags: u64,
    pub ptr: *mut c_void,
    pub offset: usize,
    pub start: usize,
    pub select: usize,
    pub disconnect: usize,
    pub len: usize,
    pub addrspace: *const c_char,
}

/// libretro.h `struct retro_memory_map`.
#[repr(C)]
pub struct Map {
    pub descriptors: *const Descriptor,
    pub num_descriptors: u32,
}

fn block(flags: u64, bytes: &mut [u8], start: usize, select: usize) -> Descriptor {
    Descriptor {
        flags,
        ptr: bytes.as_mut_ptr() as *mut c_void,
        offset: 0,
        start,
        select,
        disconnect: 0,
        len: bytes.len(),
        addrspace: std::ptr::null(),
    }
}

/// Frontends normalise the table in order and stop at the first block whose length is not a
/// power of two and has no `select`; that one and those after it are matched by plain range. So
/// the odd-sized blocks go last.
pub fn game_boy(g: &mut GameBoy) -> Vec<Descriptor> {
    let bus = &mut g.bus;
    let (fixed, banked) = bus.wram.split_at_mut(0x2000);
    let mut out = vec![
        block(SYSTEM_RAM, fixed, 0xC000, 0),
        block(SYSTEM_RAM, &mut banked[..0x4000], 0x10000, 0),
        block(SYSTEM_RAM, &mut banked[0x4000..0x6000], 0x14000, 0),
        block(VIDEO_RAM, &mut bus.ppu.vram[..0x2000], 0x8000, 0),
    ];
    if bus.cart.rom.len() >= 0x8000 {
        out.push(block(CONST, &mut bus.cart.rom[..0x8000], 0x0000, 0));
    }
    let mut odd = Vec::new();
    for (bank, bytes) in bus.cart.ram.chunks_mut(0x2000).take(16).enumerate() {
        let start = if bank == 0 { 0xA000 } else { 0x16000 + (bank - 1) * 0x2000 };
        let list = if bytes.len().is_power_of_two() { &mut out } else { &mut odd };
        list.push(block(SAVE_RAM, bytes, start, 0));
    }
    out.append(&mut odd);
    out.push(block(0, &mut bus.ppu.oam, 0xFE00, 0));
    out.push(block(0, &mut bus.hram, 0xFF80, 0));
    out
}

pub fn advance(g: &mut Gba) -> Vec<Descriptor> {
    const REGION: usize = 0xFF00_0000;
    let bus = &mut g.bus;
    let mut out = vec![
        block(SYSTEM_RAM, &mut bus.iwram, 0x0300_0000, REGION),
        block(SYSTEM_RAM, &mut bus.ewram, 0x0200_0000, REGION),
        block(VIDEO_RAM, &mut bus.vram, 0x0600_0000, REGION),
        block(0, &mut bus.pal, 0x0500_0000, REGION),
        block(0, &mut bus.oam, 0x0700_0000, REGION),
    ];
    if !bus.save.data.is_empty() {
        out.push(block(SAVE_RAM, &mut bus.save.data, 0x0E00_0000, 0));
    }
    if !bus.rom.is_empty() {
        out.push(block(CONST, &mut bus.rom, 0x0800_0000, 0));
    }
    out
}

/// Puts `new`'s bytes into `old`'s buffer and hands that buffer to `new`, so memory the frontend
/// was told about stays where it was told when a state is loaded or the console restarts.
pub fn stay(old: &mut Vec<u8>, new: &mut Vec<u8>) {
    if old.len() == new.len() && old.as_ptr() != new.as_ptr() {
        old.copy_from_slice(new);
        std::mem::swap(old, new);
    }
}

/// `next` takes `gb`'s place, in the same memory.
pub fn replace_game_boy(gb: &mut GameBoy, mut next: GameBoy) {
    let (a, b) = (&mut gb.bus, &mut next.bus);
    stay(&mut a.wram, &mut b.wram);
    stay(&mut a.hram, &mut b.hram);
    stay(&mut a.ppu.vram, &mut b.ppu.vram);
    stay(&mut a.ppu.oam, &mut b.ppu.oam);
    stay(&mut a.cart.ram, &mut b.cart.ram);
    stay(&mut a.cart.rom, &mut b.cart.rom);
    *gb = next;
}

pub fn replace_advance(gba: &mut Gba, mut next: Gba) {
    let (a, b) = (&mut gba.bus, &mut next.bus);
    stay(&mut a.iwram, &mut b.iwram);
    stay(&mut a.ewram, &mut b.ewram);
    stay(&mut a.vram, &mut b.vram);
    stay(&mut a.pal, &mut b.pal);
    stay(&mut a.oam, &mut b.oam);
    stay(&mut a.save.data, &mut b.save.data);
    stay(&mut a.rom, &mut b.rom);
    *gba = next;
}
