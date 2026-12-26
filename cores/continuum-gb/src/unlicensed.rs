//! Cartridges Nintendo never licensed, whose boards are their own.
//!
//! None of them says so in its header, so each is told by something only it has: the maker's
//! name in the file, a second logo after Nintendo's, or a header with its address lines crossed.
//! What the boards do follows mGBA's and hhugboy's findings (read for the behaviour; nothing is
//! copied). BBD, HiTek, GGB-81, Li Cheng and Sintax are an MBC5 with something in the way of it;
//! Wisdom Tree and Sachen are boards of their own.

use serde::{Deserialize, Serialize};

/// Whose board it is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Board {
    /// An ordinary cartridge.
    #[default]
    Licensed,
    /// Wisdom Tree's Bible games: any write to the first 16 KiB picks 32 KiB by its address.
    WisdomTree,
    /// Sachen's 4-in-1s for the Game Boy, whose header has four address lines crossed.
    Sachen1,
    /// Sachen's later boards, which also show a Color a header of its own.
    Sachen2,
    /// BBD: bank numbers and ROM data with their bits in another order.
    Bbd,
    /// HiTek: the same idea with other orders.
    Hitek,
    /// GGB-81: only the data is reordered.
    Ggb81,
    /// Li Cheng (Niutoude): an MBC5 that ignores some bank writes.
    LiCheng,
    /// Sintax: reordered bank numbers, and ROM data XORed with a value per bank.
    Sintax,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Unlicensed {
    pub board: Board,
    /// Sachen's outer bank and which of its bits count.
    base: u8,
    mask: u8,
    /// The bank number as the game last wrote it.
    asked: u8,
    /// Which order the data bits and the bank bits are in.
    data_mode: u8,
    bank_mode: u8,
    /// Sintax: what each of four banks in turn is XORed with, and the one in use.
    xor: [u8; 4],
    xor_now: u8,
}

/// Where bit `i` of the result comes from.
type Order = [u8; 8];

const PLAIN: Order = [0, 1, 2, 3, 4, 5, 6, 7];

fn reorder(v: u8, order: &Order) -> u8 {
    order.iter().enumerate().fold(0, |out, (to, from)| out | (v >> from & 1) << to)
}

fn bbd_data(mode: u8) -> Order {
    match mode {
        4 => [0, 5, 1, 3, 4, 2, 6, 7],
        5 => [0, 4, 2, 3, 1, 5, 6, 7],
        7 => [0, 1, 5, 3, 4, 2, 6, 7],
        _ => PLAIN,
    }
}

fn bbd_bank(mode: u8) -> Order {
    match mode {
        3 => [3, 4, 2, 0, 1, 5, 6, 7],
        5 => [1, 2, 3, 4, 0, 5, 6, 7],
        _ => PLAIN,
    }
}

const HITEK_DATA: [Order; 8] = [
    PLAIN,
    [0, 6, 5, 3, 4, 1, 2, 7],
    [0, 5, 6, 3, 4, 2, 1, 7],
    [0, 6, 2, 3, 4, 5, 1, 7],
    [0, 6, 1, 3, 4, 5, 2, 7],
    [0, 1, 6, 3, 4, 5, 2, 7],
    [0, 2, 6, 3, 4, 1, 5, 7],
    [0, 6, 2, 3, 4, 1, 5, 7],
];

/// The low four bits only; the rest stay put.
const HITEK_BANK: [[u8; 4]; 8] = [
    [0, 1, 2, 3],
    [3, 2, 1, 0],
    [2, 1, 0, 3],
    [1, 0, 3, 2],
    [0, 3, 2, 1],
    [2, 3, 0, 1],
    [3, 0, 1, 2],
    [2, 0, 3, 1],
];

const GGB81_DATA: [Order; 8] = [
    PLAIN,
    [0, 2, 1, 3, 4, 6, 5, 7],
    [0, 6, 5, 3, 4, 2, 1, 7],
    [0, 5, 1, 3, 4, 2, 6, 7],
    [0, 5, 2, 3, 4, 1, 6, 7],
    [0, 2, 6, 3, 4, 5, 1, 7],
    [0, 1, 6, 3, 4, 2, 5, 7],
    [0, 2, 5, 3, 4, 6, 1, 7],
];

fn sintax_bank(mode: u8) -> Order {
    match mode {
        0x0 => [2, 1, 4, 3, 6, 5, 0, 7],
        0x1 => [3, 2, 5, 4, 7, 6, 1, 0],
        0x5 => [4, 5, 2, 3, 0, 1, 6, 7],
        0x7 => [6, 7, 4, 5, 1, 3, 0, 2],
        0x9 => [7, 6, 1, 0, 3, 2, 5, 4],
        0xB => [5, 4, 7, 6, 1, 0, 3, 2],
        0xD => [2, 3, 4, 5, 6, 7, 0, 1],
        _ => PLAIN,
    }
}

/// The address a Sachen board really reads for one in the header page: lines 0 and 6 are
/// crossed, and lines 1 and 4.
fn uncross(addr: u16) -> u16 {
    addr & 0xFFAC | (addr & 0x40) >> 6 | (addr & 0x10) >> 3 | (addr & 0x02) << 3 | (addr & 0x01) << 6
}

fn crc32(data: &[u8]) -> u32 {
    !data.iter().fold(!0u32, |crc, b| {
        (0..8).fold(crc ^ u32::from(*b), |c, _| if c & 1 != 0 { c >> 1 ^ 0xEDB8_8320 } else { c >> 1 })
    })
}

impl Board {
    /// Which board this file came from.
    pub fn find(rom: &[u8]) -> Board {
        if rom.len() < 0x200 {
            return Board::Licensed;
        }
        let kind = rom[0x147];
        if kind == 0
            && rom.len() > 0x8000
            && rom[0x134..0x14C].iter().all(|b| *b == 0)
            && rom[0x14D] == 0xE7
            && rom.windows(11).any(|w| &w[..6] == b"WISDOM" && &w[7..] == b"TREE")
        {
            return Board::WisdomTree;
        }
        // A second logo sits after the header. A copy that has been fixed to run on an MBC5 has
        // it too, and marks itself.
        let fixed = rom.get(0x7FFF) == Some(&1);
        match crc32(&rom[0x184..0x1B4]) {
            0x4FDA_B691 => return Board::Hitek,
            0xC7D8_C1DF | 0x6D1E_A662 if !fixed => return Board::Bbd,
            0x79F3_4594 | 0x7E8C_539B => return Board::Ggb81,
            0x20D0_92E2 | 0xD2B5_7657
                if kind == 1 || 0x8000usize.checked_shl(u32::from(rom[0x148])) != Some(rom.len()) =>
            {
                return Board::LiCheng
            }
            0x6C1D_CF2D | 0x99E3_449D if !fixed => return Board::Sintax,
            _ => {}
        }
        // The first three different bytes of Nintendo's logo, where crossed lines put them.
        let logo_at = |at: usize| rom[at] == 0xCE && rom[at + 0x40] == 0xED && rom[at + 0x10] == 0x66;
        if logo_at(0x104) && rom[0x104..0x108] != crate::cart::LOGO[..4] {
            Board::Sachen1
        } else if logo_at(0x184) {
            Board::Sachen2
        } else {
            Board::Licensed
        }
    }

    /// The header page as the console's start-up code finds it, for a board that hides it.
    pub fn header(self, rom: &[u8]) -> Option<Vec<u8>> {
        let high = match self {
            Board::Sachen1 => 0,
            Board::Sachen2 => 0x80,
            _ => return None,
        };
        let mut page = vec![0; 0x200];
        for i in 0x100..0x180u16 {
            page[usize::from(i)] = rom[usize::from(uncross(i | high))];
        }
        Some(page)
    }

    /// An MBC5 underneath.
    pub fn over_mbc5(self) -> bool {
        matches!(self, Board::Bbd | Board::Hitek | Board::Ggb81 | Board::LiCheng | Board::Sintax)
    }

    /// Its own banks altogether.
    pub fn alone(self) -> bool {
        matches!(self, Board::WisdomTree | Board::Sachen1 | Board::Sachen2)
    }
}

impl Unlicensed {
    pub fn new(board: Board) -> Unlicensed {
        Unlicensed {
            board,
            asked: 1,
            // Sintax boards wake with their banks in the ordinary order.
            bank_mode: if board == Board::Sintax { 0xF } else { 0 },
            ..Unlicensed::default()
        }
    }

    /// For a board of its own: the bank and the address inside the file `addr` reads.
    pub fn place(&self, addr: u16) -> (usize, u16) {
        let high = usize::from(addr >> 14 & 1);
        match self.board {
            Board::WisdomTree => (usize::from(self.base) * 2 + high, addr),
            _ => {
                let bank = if high == 0 { self.base & self.mask } else { self.asked & !self.mask | self.base & self.mask };
                (usize::from(bank), if addr & 0xFF00 == 0x100 { uncross(addr) } else { addr })
            }
        }
    }

    /// A write to ROM, before the MBC5 underneath (if there is one) sees it: what that one is
    /// written instead, or `None` when it sees nothing.
    pub fn write(&mut self, addr: u16, v: u8) -> Option<(u16, u8)> {
        match self.board {
            Board::Licensed => {}
            Board::WisdomTree => {
                if addr < 0x4000 {
                    self.base = (addr & 0x3F) as u8;
                }
                return None;
            }
            Board::Sachen1 | Board::Sachen2 => {
                // The outer registers only listen while the bank asked for is $30 or up.
                let outer = self.asked & 0x30 == 0x30;
                match addr >> 13 {
                    0 if outer => self.base = v,
                    1 => self.asked = v.max(1),
                    2 if outer => self.mask = v,
                    _ => {}
                }
                return None;
            }
            Board::Bbd | Board::Hitek => {
                let hitek = self.board == Board::Hitek;
                match addr & 0xF0FF {
                    0x2000 => {
                        let order = if hitek {
                            let low = HITEK_BANK[usize::from(self.bank_mode & 7)];
                            [low[0], low[1], low[2], low[3], 4, 5, 6, 7]
                        } else {
                            bbd_bank(self.bank_mode)
                        };
                        return Some((addr, reorder(v, &order)));
                    }
                    0x2001 => self.data_mode = v & 7,
                    0x2080 => self.bank_mode = v & 7,
                    _ => {}
                }
            }
            Board::Ggb81 => {
                if addr & 0xF0FF == 0x2001 {
                    self.data_mode = v & 7;
                }
            }
            Board::LiCheng => {
                if (0x2101..0x3000).contains(&addr) {
                    return None;
                }
            }
            Board::Sintax => match addr {
                0x2000..=0x2FFF => {
                    self.asked = v;
                    self.xor_now = self.xor[usize::from(v & 3)];
                    return Some((addr, reorder(v, &sintax_bank(self.bank_mode))));
                }
                0x5000..=0x5FFF if addr & 0xF0 == 0x10 => {
                    // The bank already chosen moves with the order.
                    self.bank_mode = v & 0xF;
                    return Some((0x2000, reorder(self.asked, &sintax_bank(self.bank_mode))));
                }
                0x7000..=0x7FFF => {
                    if let i @ 2..=5 = usize::from(addr >> 4 & 0xF) {
                        self.xor[i - 2] = v;
                    }
                    self.xor_now = self.xor[usize::from(self.asked & 3)];
                }
                _ => {}
            },
        }
        Some((addr, v))
    }

    /// What the CPU gets for `v`, read from the switched bank.
    pub fn read(&self, v: u8) -> u8 {
        match self.board {
            Board::Bbd => reorder(v, &bbd_data(self.data_mode)),
            Board::Hitek => reorder(v, &HITEK_DATA[usize::from(self.data_mode & 7)]),
            Board::Ggb81 => reorder(v, &GGB81_DATA[usize::from(self.data_mode & 7)]),
            Board::Sintax => v ^ self.xor_now,
            _ => v,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cart::{looks_like_gb_rom, Cart, LOGO};

    /// Banks numbered in their first byte.
    fn rom(banks: usize) -> Vec<u8> {
        let mut r = vec![0u8; banks * 0x4000];
        for b in 0..banks {
            r[b * 0x4000] = b as u8;
        }
        r[0x104..0x134].copy_from_slice(&LOGO);
        r
    }

    #[test]
    fn wisdom_tree_picks_32_kib_by_the_address_written() {
        let mut r = rom(8);
        r[0x14D] = 0xE7;
        r[0x300..0x30B].copy_from_slice(b"WISDOM TREE");
        let mut c = Cart::new(r).unwrap();
        assert_eq!(c.unlicensed.board, Board::WisdomTree);
        assert_eq!((c.read_rom(0), c.read_rom(0x4000)), (0, 1));
        c.write_rom(3, 0xFF);
        assert_eq!((c.read_rom(0), c.read_rom(0x4000)), (6, 7));
    }

    #[test]
    fn sachen_header_and_outer_banks() {
        assert_eq!(uncross(0x0104), 0x0104);
        assert_eq!(uncross(0x0105), 0x0144);
        assert_eq!(uncross(0x0106), 0x0114);
        let mut r = rom(64);
        r[0x104..0x134].fill(0);
        for (i, b) in LOGO.iter().enumerate() {
            r[usize::from(uncross(0x104 + i as u16))] = *b;
        }
        r[usize::from(uncross(0x147))] = 0xEE; // a cartridge type that means nothing
        assert!(looks_like_gb_rom(&r));
        let mut c = Cart::new(r).unwrap();
        assert_eq!(c.unlicensed.board, Board::Sachen1);
        assert_eq!((c.read_rom(0x104), c.read_rom(0x105), c.read_rom(0x106)), (0xCE, 0xED, 0x66));
        c.write_rom(0x2000, 5);
        assert_eq!(c.read_rom(0x4000), 5);
        c.write_rom(0x0000, 0x10);
        assert_eq!(c.read_rom(0), 0, "locked until a high bank is asked for");
        c.write_rom(0x2000, 0x30);
        c.write_rom(0x0000, 0x10);
        c.write_rom(0x4000, 0x38);
        c.write_rom(0x2000, 0x02);
        assert_eq!((c.read_rom(0), c.read_rom(0x4000)), (0x10, 0x12));
    }

    #[test]
    fn scrambled_mbc5_boards() {
        let mut u = Unlicensed::new(Board::Bbd);
        assert_eq!(u.write(0x2000, 0x01), Some((0x2000, 0x01)));
        u.write(0x2080, 3);
        assert_eq!(u.write(0x2000, 0x01), Some((0x2000, 0x08)));
        u.write(0x2001, 7);
        assert_eq!(u.read(0x20), 0x04);

        let mut u = Unlicensed::new(Board::Sintax);
        u.write(0x7020, 0x55);
        assert_eq!(u.write(0x2000, 0x04), Some((0x2000, 0x04)));
        assert_eq!(u.read(0x00), 0x55);
        assert_eq!(u.write(0x5010, 0x0D), Some((0x2000, 0x01)), "the bank moves with the order");

        let mut u = Unlicensed::new(Board::LiCheng);
        assert_eq!(u.write(0x2180, 9), None);
        assert_eq!(u.write(0x2100, 9), Some((0x2100, 9)));
    }

    #[test]
    fn an_ordinary_cartridge_is_left_alone() {
        assert_eq!(Board::find(&rom(8)), Board::Licensed);
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }
}
