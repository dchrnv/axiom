// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2024-2026 Chernov Denys
//
// AXMONE: приёмная — буфер между ядром и внешним миром, не часть октаэдра.
// Единственный выдающий номера уровня и место, где живут сущности до сна.
// Паспорт: PASSPORT.md рядом. Спека: docs/specs/spec-receiving.md.

pub mod memory;

pub use memory::MemoryBudget;

use crate::sutra_registry::{SharedSutraRegistry, SourceKind};
use axiom_core::Token;
use std::collections::BTreeMap;

/// Ёмкость приёмной по умолчанию — столько же, сколько мест у горячей Сутры
/// (`spec-sutra-capacity.md`). [предложение] Позже — от бюджета памяти.
pub const DEFAULT_CAPACITY: usize = 10_000;

/// Режим усталости — по заполнению приёмной (`spec-receiving.md` §6).
/// Знакомое места не занимает и на режим не влияет.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub enum Fatigue {
    /// До 60 %: без изменений.
    Rested = 0,
    /// 60–80 %: порт сообщает «устаю».
    Tired = 1,
    /// 80–90 %: порт сообщает «хочу спать».
    Sleepy = 2,
    /// 90 % и выше — запас: новое только с пометкой «безопасность»; фоновые
    /// процессы нового не берут. В таблице спеки — «засыпание» (сон при первом
    /// простое) и «аварийный» (простоя нет); пока сна нет, разницы в коде нет.
    Reserve = 3,
}

/// Пометки новичка для сна: узнан ли повторно, пришёл ли с «безопасностью».
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Marks {
    /// Сколько раз узнан после рождения (ответ «уже был»).
    pub seen: u32,
    /// Пришёл с пометкой «безопасность».
    pub safety: bool,
}

/// Почему приёмная не берёт новое.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoRoom {
    /// Запас последних 10 % — только под «безопасность».
    Tired,
    /// Мест нет совсем.
    Full,
}

/// Приёмная уровня.
#[derive(Debug, Clone)]
pub struct Receiving {
    /// Реестр уровня: (вид, ключ) → номер. Общая ссылка роздана тем, кто рождает
    /// номера внутри (ткач, дилеммы, волны).
    pub(crate) registry: SharedSutraRegistry,
    /// Сущности до сна: номер → запись сущности. BTreeMap — порядок по номеру,
    /// одинаковый между запусками.
    novices: BTreeMap<u32, Token>,
    /// Состав новичков: номер узла → номера его частей (по порядку прихода, без
    /// повторов). Состав принадлежит сущности, а не домену: до сна он здесь,
    /// после сна — связями в Сутре.
    parts: BTreeMap<u32, Vec<u32>>,
    /// Пометки новичков для сна.
    marks: BTreeMap<u32, Marks>,
    /// Ёмкость: сколько сущностей держит до сна.
    capacity: usize,
    /// Давление памяти, % бюджета (0 — нет или не считается). Режим — по худшему
    /// из заполнения и давления.
    memory_pressure_pct: u32,
}

impl Default for Receiving {
    fn default() -> Self {
        Self::new()
    }
}

impl Receiving {
    /// Пустая приёмная со своим реестром и ёмкостью по умолчанию.
    pub fn new() -> Self {
        Self {
            registry: SharedSutraRegistry::new(),
            novices: BTreeMap::new(),
            parts: BTreeMap::new(),
            marks: BTreeMap::new(),
            capacity: DEFAULT_CAPACITY,
            memory_pressure_pct: 0,
        }
    }

    /// Ёмкость приёмной.
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// Задать ёмкость. Уже принятые сущности остаются, даже если их больше.
    pub fn set_capacity(&mut self, capacity: usize) {
        self.capacity = capacity;
    }

    /// Давление памяти, % бюджета (`MemoryBudget::pressure_pct`).
    pub fn set_memory_pressure(&mut self, pct: u32) {
        self.memory_pressure_pct = pct;
    }

    /// Давление памяти, % бюджета.
    pub fn memory_pressure(&self) -> u32 {
        self.memory_pressure_pct
    }

    /// Заполнение, % ёмкости (округление вниз; пустая ёмкость — 100).
    fn fill_pct(&self) -> u32 {
        if self.capacity == 0 {
            return 100;
        }
        (self.novices.len().saturating_mul(100) / self.capacity).min(u32::MAX as usize) as u32
    }

    /// Режим усталости — по худшему из заполнения и давления памяти: 60 / 80 / 90 %.
    pub fn fatigue(&self) -> Fatigue {
        match self.fill_pct().max(self.memory_pressure_pct) {
            90.. => Fatigue::Reserve,
            80.. => Fatigue::Sleepy,
            60.. => Fatigue::Tired,
            _ => Fatigue::Rested,
        }
    }

    /// Есть ли место для новой сущности. Последние 10 % — только под
    /// «безопасность»; полная приёмная или исчерпанный бюджет памяти не берут ничего.
    pub fn room_for(&self, safety: bool) -> Result<(), NoRoom> {
        if self.novices.len() >= self.capacity || self.memory_pressure_pct >= 100 {
            return Err(NoRoom::Full);
        }
        if self.fatigue() == Fatigue::Reserve && !safety {
            return Err(NoRoom::Tired);
        }
        Ok(())
    }

    /// Реестр уровня (общая ссылка).
    pub fn registry(&self) -> &SharedSutraRegistry {
        &self.registry
    }

    /// Номер для (вид, ключ): тот же источник — тот же номер. Номера кончаются
    /// только после 4 млрд узоров — тогда громкая остановка (как у реестра).
    pub fn number(&self, kind: SourceKind, key: u64) -> u32 {
        self.registry.register(kind, key)
    }

    /// Завести запись сущности новичка. Если запись уже есть — она не меняется
    /// (сущность одна, первая запись — её идентичность). Возвращает `true`, если
    /// запись новая. Номер 0 («номера нет») не принимается.
    pub fn admit(&mut self, entity: Token) -> bool {
        if entity.sutra_id == 0 || self.novices.contains_key(&entity.sutra_id) {
            return false;
        }
        self.novices.insert(entity.sutra_id, entity);
        true
    }

    /// Отпустить новичка: перенесён в Сутру или отпущен сном. Возвращает запись;
    /// состав новичка уходит вместе с ней.
    pub fn release(&mut self, sutra_id: u32) -> Option<Token> {
        self.parts.remove(&sutra_id);
        self.marks.remove(&sutra_id);
        self.novices.remove(&sutra_id)
    }

    /// Номера новичков после `after`, по порядку, не больше `n` — для переноса
    /// сном шагами.
    pub fn ids_after(&self, after: u32, n: usize) -> Vec<u32> {
        use std::ops::Bound::{Excluded, Unbounded};
        self.novices.range((Excluded(after), Unbounded)).take(n).map(|(k, _)| *k).collect()
    }

    /// Новичок узнан снова (ответ «уже был»).
    pub fn mark_seen(&mut self, sutra_id: u32) {
        if self.novices.contains_key(&sutra_id) {
            self.marks.entry(sutra_id).or_default().seen += 1;
        }
    }

    /// Новичок пришёл с пометкой «безопасность».
    pub fn mark_safety(&mut self, sutra_id: u32) {
        if self.novices.contains_key(&sutra_id) {
            self.marks.entry(sutra_id).or_default().safety = true;
        }
    }

    /// Пометки новичка (пустые, если не было).
    pub fn marks_of(&self, sutra_id: u32) -> Marks {
        self.marks.get(&sutra_id).copied().unwrap_or_default()
    }

    /// Подтверждён ли новичок для переноса сном в Сутру (решение 2026-12-05,
    /// `spec-receiving.md` §8): узнан повторно, пришёл с «безопасностью» или это
    /// кадр. Остальное — разовое: сон его отпускает, номер остаётся в реестре.
    pub fn is_confirmed(&self, sutra_id: u32) -> bool {
        let Some(entity) = self.novices.get(&sutra_id) else {
            return false;
        };
        let m = self.marks_of(sutra_id);
        m.seen > 0 || m.safety || entity.type_flags & axiom_core::TOKEN_FLAG_FRAME_ANCHOR != 0
    }

    /// Пометки всех новичков по порядку номеров — для снимка.
    pub fn all_marks(&self) -> Vec<(u32, u32, bool)> {
        self.marks.iter().map(|(k, m)| (*k, m.seen, m.safety)).collect()
    }

    /// Восстановить пометки из снимка (только для существующих новичков).
    pub fn restore_marks<I: IntoIterator<Item = (u32, u32, bool)>>(&mut self, marks: I) {
        for (id, seen, safety) in marks {
            if self.novices.contains_key(&id) {
                self.marks.insert(id, Marks { seen, safety });
            }
        }
    }

    /// Добавить части к составу новичка. Части без записи сущности новичка не
    /// принимаются; повторы и ссылка узла на самого себя отбрасываются.
    /// Возвращает, сколько частей добавлено.
    pub fn add_parts(&mut self, sutra_id: u32, parts: &[u32]) -> usize {
        if !self.novices.contains_key(&sutra_id) {
            return 0;
        }
        let list = self.parts.entry(sutra_id).or_default();
        let mut added = 0;
        for &p in parts {
            if p != 0 && p != sutra_id && !list.contains(&p) {
                list.push(p);
                added += 1;
            }
        }
        added
    }

    /// Состав новичка (пусто, если частей нет).
    pub fn parts_of(&self, sutra_id: u32) -> &[u32] {
        self.parts.get(&sutra_id).map(Vec::as_slice).unwrap_or(&[])
    }

    /// Состав всех новичков по порядку номеров — для снимка.
    pub fn all_parts(&self) -> Vec<(u32, Vec<u32>)> {
        self.parts.iter().map(|(k, v)| (*k, v.clone())).collect()
    }

    /// Живёт ли сущность этого номера в приёмной.
    pub fn holds(&self, sutra_id: u32) -> bool {
        self.novices.contains_key(&sutra_id)
    }

    /// Запись сущности новичка.
    pub fn entity(&self, sutra_id: u32) -> Option<&Token> {
        self.novices.get(&sutra_id)
    }

    /// Сколько новичков.
    pub fn len(&self) -> usize {
        self.novices.len()
    }

    /// Пуста ли приёмная.
    pub fn is_empty(&self) -> bool {
        self.novices.is_empty()
    }

    /// Новички по порядку номеров — для снимка и для сна.
    pub fn novices(&self) -> Vec<Token> {
        self.novices.values().copied().collect()
    }

    /// Заменить новичков записями из снимка.
    pub fn restore_novices(&mut self, entities: impl IntoIterator<Item = Token>) {
        self.novices.clear();
        self.parts.clear();
        for e in entities {
            self.admit(e);
        }
    }

    /// Восстановить состав из снимка (после `restore_novices`).
    pub fn restore_parts(&mut self, parts: impl IntoIterator<Item = (u32, Vec<u32>)>) {
        for (id, list) in parts {
            self.add_parts(id, &list);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn token(id: u32, domain: u16, mass: u8) -> Token {
        let mut t = Token::new(id, domain, [1, 2, 3], 7);
        t.mass = mass;
        t
    }

    #[test]
    fn admit_keeps_one_record_per_number() {
        let mut r = Receiving::new();
        assert!(r.admit(token(5, 109, 10)));
        assert!(!r.admit(token(5, 110, 99)), "второй записи на тот же номер нет");
        assert_eq!(r.len(), 1);
        assert_eq!(r.entity(5).map(|t| t.mass), Some(10), "первая запись не меняется");
    }

    #[test]
    fn zero_number_is_not_admitted() {
        let mut r = Receiving::new();
        assert!(!r.admit(token(0, 109, 10)));
        assert!(r.is_empty());
    }

    #[test]
    fn release_removes_the_record() {
        let mut r = Receiving::new();
        r.admit(token(3, 109, 1));
        assert!(r.holds(3));
        assert_eq!(r.release(3).map(|t| t.sutra_id), Some(3));
        assert!(!r.holds(3));
        assert!(r.release(3).is_none());
    }

    #[test]
    fn novices_come_in_number_order() {
        let mut r = Receiving::new();
        for id in [9, 2, 7, 4] {
            r.admit(token(id, 109, 1));
        }
        let ids: Vec<u32> = r.novices().iter().map(|t| t.sutra_id).collect();
        assert_eq!(ids, vec![2, 4, 7, 9]);
    }

    #[test]
    fn parts_belong_to_a_novice_without_repeats() {
        let mut r = Receiving::new();
        r.admit(token(10, 109, 1));
        assert_eq!(r.add_parts(10, &[3, 4, 3, 10, 0]), 2, "повторы, сам узел и 0 отброшены");
        assert_eq!(r.add_parts(10, &[5, 4]), 1, "продолжение списка частей");
        assert_eq!(r.parts_of(10), &[3, 4, 5]);
        assert_eq!(r.add_parts(11, &[3]), 0, "без записи сущности частей нет");
        r.release(10);
        assert!(r.parts_of(10).is_empty(), "состав уходит вместе с сущностью");
    }

    #[test]
    fn numbers_come_from_the_shared_registry() {
        let r = Receiving::new();
        let a = r.number(SourceKind::Frame, 42);
        assert_eq!(r.number(SourceKind::Frame, 42), a, "тот же источник — тот же номер");
        let handle = r.registry().clone();
        assert_eq!(handle.register(SourceKind::Frame, 42), a, "ссылка — тот же реестр");
    }

    #[test]
    fn fatigue_follows_the_fill() {
        let mut r = Receiving::new();
        r.set_capacity(10);
        let mut seen = Vec::new();
        for id in 1..=10u32 {
            r.admit(Token::new(id, 109, [0, 0, 0], id as u64));
            seen.push(r.fatigue());
        }
        use Fatigue::*;
        assert_eq!(seen, vec![Rested, Rested, Rested, Rested, Rested, Tired, Tired, Sleepy, Reserve, Reserve]);
    }

    #[test]
    fn last_tenth_is_kept_for_safety() {
        let mut r = Receiving::new();
        r.set_capacity(10);
        for id in 1..=9u32 {
            assert_eq!(r.room_for(false), Ok(()));
            r.admit(Token::new(id, 109, [0, 0, 0], id as u64));
        }
        assert_eq!(r.room_for(false), Err(NoRoom::Tired), "запас — не для обычного");
        assert_eq!(r.room_for(true), Ok(()), "запас — для безопасности");
        r.admit(Token::new(10, 109, [0, 0, 0], 10));
        assert_eq!(r.room_for(true), Err(NoRoom::Full), "полная не берёт ничего");
    }

    #[test]
    fn memory_pressure_counts_toward_fatigue_by_the_worst() {
        let mut r = Receiving::new();
        r.set_capacity(10);
        r.admit(Token::new(1, 109, [0, 0, 0], 1)); // заполнение 10 %
        r.set_memory_pressure(85);
        assert_eq!(r.fatigue(), Fatigue::Sleepy, "давление хуже заполнения");
        r.set_memory_pressure(92);
        assert_eq!(r.room_for(false), Err(NoRoom::Tired));
        assert_eq!(r.room_for(true), Ok(()));
        r.set_memory_pressure(100);
        assert_eq!(r.room_for(true), Err(NoRoom::Full), "бюджет исчерпан — не берёт ничего");
        r.set_memory_pressure(0);
        assert_eq!(r.fatigue(), Fatigue::Rested, "память освободилась");
    }

    #[test]
    fn confirmed_means_seen_again_safety_or_frame() {
        let mut r = Receiving::new();
        for id in 1..=4u32 {
            r.admit(Token::new(id, 109, [0, 0, 0], id as u64));
        }
        r.mark_seen(1);
        r.mark_safety(2);
        let mut frame = Token::new(5, 109, [0, 0, 0], 5);
        frame.type_flags |= axiom_core::TOKEN_FLAG_FRAME_ANCHOR;
        r.admit(frame);
        let confirmed: Vec<u32> = (1..=5).filter(|&id| r.is_confirmed(id)).collect();
        assert_eq!(confirmed, vec![1, 2, 5], "3 и 4 — разовые");
        r.mark_seen(99);
        assert_eq!(r.marks_of(99), Marks::default(), "пометка без новичка не заводится");
        r.release(1);
        assert_eq!(r.marks_of(1), Marks::default(), "пометки уходят с сущностью");
    }
}
