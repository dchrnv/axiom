// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2024-2026 Chernov Denys
//
// Энкодеры стенда: байты корпуса → узлы порта. Два энкодера:
// - сито юникода (`sieve.rs`): одна сущность на символ, частей нет;
// - axmg (Merkle DAG, github.com/dchrnv/axmg): узел — пара детей, ключ — хеш.
//
// axmg читает корпус оборотами по 64 КБ. После оборота в порт уходят:
// 1) узлы, рождённые оборотом, в порядке рождения — части всегда раньше целого;
// 2) встречи оборота — различные узлы свёртки потока, тронутые этим оборотом
//    (повторная подача: дверь отвечает KNOWN и отмечает повтор).
// Байты нижнего уровня (256 фабричных узлов) уходят при первой нужде — как часть
// или как встреча — с подсказкой места из хеша. Составной узел подсказки не
// несёт: ядро ставит его в середину между частями.

use crate::sieve::{Sieve, BYTE_TAG};
use axiom_port::{node_kind, Node};
use axmg::{Axmg, TokenId, REVOLUTION_CHUNK_BYTES};
use std::collections::HashSet;

/// Энкодер корпуса.
pub enum Encoder {
    Sieve,
    Axmg(Box<AxmgEncoder>),
}

impl Encoder {
    pub fn sieve() -> Self {
        Encoder::Sieve
    }

    pub fn axmg() -> Self {
        Encoder::Axmg(Box::new(AxmgEncoder::new()))
    }

    pub fn name(&self) -> &'static str {
        match self {
            Encoder::Sieve => "сито",
            Encoder::Axmg(_) => "axmg",
        }
    }

    /// Строка для отчёта.
    pub fn describe(&self) -> &'static str {
        match self {
            Encoder::Sieve => {
                "сито юникода — одна сущность на символ UTF-8, байт вне кодировки — отдельная сущность со своим местом; частей нет."
            }
            Encoder::Axmg(_) => {
                "axmg (Merkle DAG, коммит f49346b) — обороты по 64 КБ; узел — ключ из хеша, полка — уровень, вес — счётчик, части — двое детей. После оборота подаются рождённые узлы и встречи (различные узлы свёртки, тронутые оборотом). Байты нижнего уровня — с местом из хеша, составной узел ядро ставит между частями."
            }
        }
    }

    /// Пройти корпус, отдавая каждый узел в `f` в порядке подачи. `f` вернул
    /// `false` — подача останавливается.
    pub fn each(&mut self, bytes: &[u8], mut f: impl FnMut(&Node) -> bool) {
        match self {
            Encoder::Sieve => {
                for piece in Sieve::new(bytes) {
                    if !f(&piece.node()) {
                        return;
                    }
                }
            }
            Encoder::Axmg(e) => {
                for (i, chunk) in bytes.chunks(REVOLUTION_CHUNK_BYTES).enumerate() {
                    for n in e.turn(chunk, (i * REVOLUTION_CHUNK_BYTES) as u64) {
                        if !f(&n) {
                            return;
                        }
                    }
                }
            }
        }
    }
}

/// Узел сита — байт вне UTF-8.
pub fn is_bad_byte(n: &Node) -> bool {
    n.kind == node_kind::EXTERNAL && n.key >> 48 == BYTE_TAG >> 48
}

/// Счётчики axmg-энкодера.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AxmgStats {
    /// Оборотов axmg.
    pub turns: u64,
    /// Байтов нижнего уровня отдано (первая подача).
    pub leaves: u64,
    /// Рождённых составных узлов отдано.
    pub born: u64,
    /// Встреч отдано (повторная подача узлов свёртки).
    pub meetings: u64,
    /// Узлов, у которых детей больше двух (порт берёт первые два).
    pub over_two_parts: u64,
    /// Наибольшая полка.
    pub max_shelf: u8,
}

/// axmg в стенде: своя память в процессе, без диска.
pub struct AxmgEncoder {
    mem: Axmg,
    /// Сколько узлов стора уже разобрано (номера стора идут по рождению).
    seen_len: usize,
    leaves_sent: HashSet<TokenId>,
    pub stats: AxmgStats,
}

impl Default for AxmgEncoder {
    fn default() -> Self {
        Self::new()
    }
}

impl AxmgEncoder {
    pub fn new() -> Self {
        let mem = Axmg::in_memory();
        // Фабричные 256 байтов уже в сторе; они уходят при первой нужде.
        let seen_len = mem.store().len();
        Self { mem, seen_len, leaves_sent: HashSet::new(), stats: AxmgStats::default() }
    }

    /// Память axmg (для recall в прогоне D).
    pub fn memory(&self) -> &Axmg {
        &self.mem
    }

    /// Один оборот: принять кусок, вернуть узлы для порта.
    pub fn turn(&mut self, chunk: &[u8], offset: u64) -> Vec<Node> {
        self.mem.ingest_bytes(chunk).expect("axmg в памяти без диска не отказывает");
        self.stats.turns += 1;
        let mut out = Vec::new();
        let len = self.mem.store().len();
        for id in self.seen_len..len {
            self.push(id as TokenId, offset, &mut out);
            self.stats.born += 1;
        }
        self.seen_len = len;

        let wheel = self.mem.wheel();
        let rev = wheel.revolution;
        let mut met = HashSet::new();
        let meetings: Vec<TokenId> = wheel
            .sequence
            .ids
            .iter()
            .copied()
            .filter(|id| wheel.last_touched_revolution.get(id) == Some(&rev) && met.insert(*id))
            .collect();
        for id in meetings {
            if self.mem.store().level_of(id) == 0 && !self.leaves_sent.contains(&id) {
                self.push_leaf(id, offset, &mut out);
            } else {
                self.push(id, offset, &mut out);
                self.stats.meetings += 1;
            }
        }
        out
    }

    /// Узел составного (или байта, если он ещё не отдан); перед ним — неотданные байты-части.
    fn push(&mut self, id: TokenId, offset: u64, out: &mut Vec<Node>) {
        let (level, children) = {
            let (l, c) = self.mem.store().get(id);
            (l, c.to_vec())
        };
        if level == 0 {
            if self.leaves_sent.contains(&id) {
                out.push(self.node(id, offset));
            } else {
                self.push_leaf(id, offset, out);
            }
            return;
        }
        for &c in &children {
            if self.mem.store().level_of(c) == 0 && !self.leaves_sent.contains(&c) {
                self.push_leaf(c, offset, out);
            }
        }
        if children.len() > 2 {
            self.stats.over_two_parts += 1;
        }
        self.stats.max_shelf = self.stats.max_shelf.max(level.min(255) as u8);
        out.push(self.node(id, offset));
    }

    fn push_leaf(&mut self, id: TokenId, offset: u64, out: &mut Vec<Node>) {
        self.leaves_sent.insert(id);
        self.stats.leaves += 1;
        out.push(self.node(id, offset));
    }

    fn node(&self, id: TokenId, offset: u64) -> Node {
        let s = self.mem.store();
        let (level, children) = s.get(id);
        let h = s.hash_of(id);
        let mut parts = [None, None];
        let mut position = None;
        if level == 0 {
            let c = |i: usize| i16::from_be_bytes([h[i], h[i + 1]]);
            position = Some([c(8), c(10), c(12)]);
        } else {
            for (slot, &child) in parts.iter_mut().zip(children.iter()) {
                *slot = Some(key_of(&s.hash_of(child)));
            }
        }
        Node {
            kind: node_kind::AXMG,
            key: key_of(&h),
            shelf: level.min(255) as u8,
            weight: s.count_of(id).min(u32::MAX as u64) as u32,
            parts,
            position,
            stream_offset: offset,
            safety: false,
        }
    }
}

/// Ключ узла axmg — первые 8 байт хеша.
pub fn key_of(hash: &[u8; 32]) -> u64 {
    u64::from_be_bytes(hash[..8].try_into().expect("8 байт"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn nodes(text: &str) -> (Vec<Node>, AxmgStats) {
        let mut e = Encoder::axmg();
        let mut v = Vec::new();
        e.each(text.as_bytes(), |n| {
            v.push(*n);
            true
        });
        let stats = match e {
            Encoder::Axmg(a) => a.stats,
            Encoder::Sieve => unreachable!(),
        };
        (v, stats)
    }

    #[test]
    fn axmg_parts_come_before_the_whole_and_leaves_carry_a_place() {
        let (v, st) = nodes(&"the cat sat on the mat. ".repeat(40));
        assert!(st.born > 0 && st.leaves > 0 && st.meetings > 0);
        assert_eq!(st.over_two_parts, 0, "axmg рождает пары");
        let mut first: HashMap<u64, usize> = HashMap::new();
        for (i, n) in v.iter().enumerate() {
            assert_eq!(n.kind, node_kind::AXMG);
            first.entry(n.key).or_insert(i);
            if n.shelf == 0 {
                assert!(n.position.is_some() && n.parts == [None, None], "байт — с местом, без частей");
            } else {
                assert!(n.position.is_none(), "составной ставит ядро");
                for p in n.parts.iter().flatten() {
                    assert!(first.get(p).is_some_and(|&j| j < i), "часть приходит раньше целого");
                }
            }
        }
        // Байт уходит с местом один раз; дальше — без повторной первой подачи.
        let leaves: Vec<_> = v.iter().filter(|n| n.shelf == 0).map(|n| n.key).collect();
        let distinct: HashSet<_> = leaves.iter().collect();
        assert_eq!(st.leaves as usize, distinct.len());
    }

    #[test]
    fn same_text_same_keys() {
        let (a, _) = nodes("абв абв где где абв");
        let (b, _) = nodes("абв абв где где абв");
        assert_eq!(a, b);
    }
}
