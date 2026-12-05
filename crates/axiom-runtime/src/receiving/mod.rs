// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2024-2026 Chernov Denys
//
// AXMONE: приёмная — буфер между ядром и внешним миром, не часть октаэдра.
// Единственный выдающий номера уровня и место, где живут сущности до сна.
// Паспорт: PASSPORT.md рядом. Спека: docs/specs/spec-receiving.md.

use crate::sutra_registry::{SharedSutraRegistry, SourceKind};
use axiom_core::Token;
use std::collections::BTreeMap;

/// Приёмная уровня.
#[derive(Debug, Clone, Default)]
pub struct Receiving {
    /// Реестр уровня: (вид, ключ) → номер. Общая ссылка роздана тем, кто рождает
    /// номера внутри (ткач, дилеммы, волны).
    pub(crate) registry: SharedSutraRegistry,
    /// Сущности до сна: номер → запись сущности. BTreeMap — порядок по номеру,
    /// одинаковый между запусками.
    novices: BTreeMap<u32, Token>,
}

impl Receiving {
    /// Пустая приёмная со своим реестром.
    pub fn new() -> Self {
        Self { registry: SharedSutraRegistry::new(), novices: BTreeMap::new() }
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

    /// Отпустить новичка: перенесён в Сутру или отпущен сном. Возвращает запись.
    pub fn release(&mut self, sutra_id: u32) -> Option<Token> {
        self.novices.remove(&sutra_id)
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
        for e in entities {
            self.admit(e);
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
    fn numbers_come_from_the_shared_registry() {
        let r = Receiving::new();
        let a = r.number(SourceKind::Frame, 42);
        assert_eq!(r.number(SourceKind::Frame, 42), a, "тот же источник — тот же номер");
        let handle = r.registry().clone();
        assert_eq!(handle.register(SourceKind::Frame, 42), a, "ссылка — тот же реестр");
    }
}
