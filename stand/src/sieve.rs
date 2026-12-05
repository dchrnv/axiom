// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2024-2026 Chernov Denys
//
// Сито юникода — простейший энкодер для прогона A (spec-port, решение «сито»):
// одна сущность на символ UTF-8; байт вне кодировки — отдельная сущность со своим
// местом в потоке. Частей нет: символ — первая полка.

use axiom_port::{node_kind, Node};

/// Метка пространства ключей сита (старшие 16 бит): «UC».
/// Ключ внешнего узла у ядра делит пространство с номерами событий старого
/// InjectToken; метка разводит их.
pub const CHAR_TAG: u64 = 0x5543 << 48;
/// Метка байта вне кодировки: «UB». Ключ — метка | место в потоке.
pub const BYTE_TAG: u64 = 0x5542 << 48;

/// Что выдало сито на один шаг.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Piece {
    /// Символ и его место (байт начала).
    Char(char, u64),
    /// Байт вне кодировки и его место.
    Byte(u8, u64),
}

impl Piece {
    pub fn node(&self) -> Node {
        let (key, offset) = match *self {
            Piece::Char(c, off) => (CHAR_TAG | c as u64, off),
            Piece::Byte(_, off) => (BYTE_TAG | (off & 0xFFFF_FFFF_FFFF), off),
        };
        Node { kind: node_kind::EXTERNAL, key, weight: 1, stream_offset: offset, ..Default::default() }
    }
}

/// Сито по байтам: символы UTF-8 и отдельные байты вне кодировки.
pub struct Sieve<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Sieve<'a> {
    pub fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, pos: 0 }
    }
}

impl Iterator for Sieve<'_> {
    type Item = Piece;

    fn next(&mut self) -> Option<Piece> {
        let rest = self.bytes.get(self.pos..).filter(|r| !r.is_empty())?;
        let off = self.pos as u64;
        let take = rest.len().min(4);
        let head = &rest[..take];
        let valid = match std::str::from_utf8(head) {
            Ok(s) => s,
            Err(e) => std::str::from_utf8(&head[..e.valid_up_to()]).unwrap_or(""),
        };
        if let Some(c) = valid.chars().next() {
            self.pos += c.len_utf8();
            Some(Piece::Char(c, off))
        } else {
            self.pos += 1;
            Some(Piece::Byte(rest[0], off))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sieve_one_entity_per_char_bad_bytes_apart() {
        let input = [b'a', 0xD0, 0xAF, 0xFF, 0xE4, 0xB8, 0x89, 0xC3];
        let pieces: Vec<Piece> = Sieve::new(&input).collect();
        assert_eq!(
            pieces,
            vec![
                Piece::Char('a', 0),
                Piece::Char('Я', 1),
                Piece::Byte(0xFF, 3),
                Piece::Char('三', 4),
                Piece::Byte(0xC3, 7),
            ]
        );
        // Один и тот же символ — один ключ; два плохих байта — разные ключи.
        assert_eq!(Piece::Char('a', 0).node().key, Piece::Char('a', 99).node().key);
        assert_ne!(Piece::Byte(0xFF, 3).node().key, Piece::Byte(0xFF, 9).node().key);
        assert_ne!(Piece::Char('a', 0).node().key, Piece::Byte(b'a', 0).node().key);
    }
}
