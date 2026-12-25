//! The picture is drawn as the beam goes: a program that changes the background colour in the
//! middle of a line changes it from that dot on, not for the whole line.

use continuum_atari::cart::Cart;
use continuum_atari::machine::{Atari7800, Region};

/// Every line: the background to $0F as the line begins, `nops` two-cycle waits, then to $46. DMA
/// is off, so nothing holds the processor up.
fn picture(nops: usize) -> Vec<u8> {
    let mut code = vec![
        0x78, 0xD8, 0xA2, 0x46, // sei cld ldx #$46
        0xA9, 0x60, 0x85, 0x3C, // lda #$60 sta CTRL: DMA off
        0xA9, 0x0F, // lda #$0F
        0x85, 0x24, // line ($800A): sta WSYNC
        0x85, 0x20, // sta BACKGRND
    ];
    code.extend(std::iter::repeat_n(0xEA, nops));
    code.extend([0x86, 0x20, 0x4C, 0x0A, 0x80]); // stx BACKGRND, jmp line
    let mut rom = vec![0xFFu8; 0x8000];
    rom[..code.len()].copy_from_slice(&code);
    rom[0x7FFA..].copy_from_slice(&[0x00, 0x80, 0x00, 0x80, 0x00, 0x80]);
    let mut h = vec![0u8; 128];
    h[1..10].copy_from_slice(b"ATARI7800");
    h[49..53].copy_from_slice(&(rom.len() as u32).to_be_bytes());
    h.extend(rom);
    let mut m = Atari7800::new(Cart::load(&h).unwrap(), Region::Ntsc, None);
    for _ in 0..3 {
        m.run_frame();
    }
    m.picture(100, 20).to_vec()
}

#[test]
fn a_colour_changed_part_way_along_a_line_changes_there() {
    // The second write ends 6 + 2 * nops processor cycles into the line, up to one more for the
    // beat the processor keeps against a line of 113 and a half cycles; a cycle is four dots and
    // the picture starts 134 dots in.
    for nops in [20, 35, 50] {
        let pic = picture(nops);
        for (y, row) in pic.chunks_exact(320).enumerate() {
            let split = row.iter().position(|&c| c != 0x0F).unwrap_or(320);
            assert!(row[split..].iter().all(|&c| c == 0x46), "line {y}: one change, {row:x?}");
            let at = 4 * (6 + 2 * nops) - 134;
            assert!((at.saturating_sub(4)..=at + 4).contains(&split), "{nops} waits, line {y}: {split}, not about {at}");
        }
    }
}
