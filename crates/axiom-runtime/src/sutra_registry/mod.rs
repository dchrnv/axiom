// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2024-2026 Chernov Denys
//
// AXMONE КТ1, шаг 2: реестр Сутры — единственное место, где рождается sutra_id
// на своём уровне. Паспорт: PASSPORT.md рядом. Спека: docs/specs/spec-kt1-identity.md.
//
// Движок им пока не пользуется (шаг 3), поэтому часть API не вызывается
// вне тестов.
#![allow(dead_code)]

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard};

/// Откуда пришёл узор. Пометка в строке реестра, а не биты в номере.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SourceKind {
    /// Узел axmg.
    Axmg,
    /// Майя соседнего уровня снизу: отчёт, факт.
    MayaUp,
    /// Майя уровня сверху: приказ, задача.
    MayaDown,
    /// Якорь из конфига (решено: вид в Сутре, не отдельная таблица — спека КТ1, §6.3).
    Anchor,
    /// Кадр, рождённый внутри уровня: кадр ткача, разрешённая дилемма (гипотеза — спека КТ1, §6.4).
    Frame,
    /// Активная дилемма (сигналы A / B / C).
    Dilemma,
    /// След напряжения разрешённой дилеммы.
    Tension,
    /// Конец связи роли: точка «домен + позиция» (решения пока нет — принято как есть).
    RolePoint,
    /// Токен снаружи без своего номера — временно, до порта Аксиома.
    External,
}

impl SourceKind {
    /// Все виды — для тестов и отчётов.
    pub const ALL: [SourceKind; 9] = [
        SourceKind::Axmg,
        SourceKind::MayaUp,
        SourceKind::MayaDown,
        SourceKind::Anchor,
        SourceKind::Frame,
        SourceKind::Dilemma,
        SourceKind::Tension,
        SourceKind::RolePoint,
        SourceKind::External,
    ];
}

/// Строка реестра: номер и происхождение узора.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SutraRow {
    pub id: u32,
    pub kind: SourceKind,
    pub key: u64,
}

/// Номера кончились.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegistryFull;

impl fmt::Display for RegistryFull {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "реестр Сутры заполнен: номера кончились")
    }
}

impl std::error::Error for RegistryFull {}

/// Почему строки не удалось загрузить.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RestoreError {
    /// Номер 0 зарезервирован под «номера нет».
    ZeroId,
    /// Номера должны идти с 1 подряд; на месте `expected` стоит `found`.
    Gap { expected: u32, found: u32 },
    /// Один и тот же (вид, ключ) встречается дважды.
    DuplicateSource { kind: SourceKind, key: u64 },
    /// Строк больше, чем помещается в реестр.
    TooMany,
}

impl fmt::Display for RestoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RestoreError::ZeroId => write!(f, "в строках реестра есть номер 0"),
            RestoreError::Gap { expected, found } => {
                write!(f, "дыра в нумерации: ждали {expected}, стоит {found}")
            }
            RestoreError::DuplicateSource { kind, key } => {
                write!(f, "повтор источника: {kind:?} / {key:#x}")
            }
            RestoreError::TooMany => write!(f, "строк больше, чем помещается в реестр"),
        }
    }
}

impl std::error::Error for RestoreError {}

/// Реестр Сутры одного уровня.
#[derive(Debug, Clone)]
pub struct SutraRegistry {
    /// (вид, ключ) → номер.
    by_source: HashMap<(SourceKind, u64), u32>,
    /// Номер n лежит в `rows[n - 1]`.
    rows: Vec<(SourceKind, u64)>,
    /// Наибольший номер, который можно выдать.
    max_id: u32,
}

impl Default for SutraRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl SutraRegistry {
    /// Пустой реестр на весь диапазон u32 (1..=u32::MAX).
    pub fn new() -> Self {
        Self::with_max_id(u32::MAX)
    }

    /// Реестр с урезанным потолком — чтобы проверять заполнение в тестах.
    fn with_max_id(max_id: u32) -> Self {
        Self {
            by_source: HashMap::new(),
            rows: Vec::new(),
            max_id,
        }
    }

    /// Номер для (вид, ключ). Тот же источник — тот же номер; новый — следующий по счёту.
    pub fn register(&mut self, kind: SourceKind, key: u64) -> Result<u32, RegistryFull> {
        if let Some(&id) = self.by_source.get(&(kind, key)) {
            return Ok(id);
        }
        let next = self.rows.len() as u64 + 1;
        if next > self.max_id as u64 {
            return Err(RegistryFull);
        }
        let id = next as u32;
        self.rows.push((kind, key));
        self.by_source.insert((kind, key), id);
        Ok(id)
    }

    /// Номер, если источник уже зарегистрирован.
    pub fn get(&self, kind: SourceKind, key: u64) -> Option<u32> {
        self.by_source.get(&(kind, key)).copied()
    }

    /// Откуда номер: (вид, ключ).
    pub fn source_of(&self, id: u32) -> Option<(SourceKind, u64)> {
        if id == 0 {
            return None;
        }
        self.rows.get(id as usize - 1).copied()
    }

    /// Сколько номеров выдано.
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// Все строки по порядку номеров — для сохранения.
    pub fn rows(&self) -> impl Iterator<Item = SutraRow> + '_ {
        self.rows.iter().enumerate().map(|(i, &(kind, key))| SutraRow {
            id: i as u32 + 1,
            kind,
            key,
        })
    }

    /// Восстановить реестр из строк, отданных `rows()`.
    pub fn from_rows<I: IntoIterator<Item = SutraRow>>(rows: I) -> Result<Self, RestoreError> {
        Self::from_rows_with_max_id(rows, u32::MAX)
    }

    fn from_rows_with_max_id<I: IntoIterator<Item = SutraRow>>(
        rows: I,
        max_id: u32,
    ) -> Result<Self, RestoreError> {
        let mut reg = Self::with_max_id(max_id);
        for row in rows {
            if row.id == 0 {
                return Err(RestoreError::ZeroId);
            }
            let expected = reg.rows.len() as u64 + 1;
            if expected > max_id as u64 {
                return Err(RestoreError::TooMany);
            }
            if row.id as u64 != expected {
                return Err(RestoreError::Gap {
                    expected: expected as u32,
                    found: row.id,
                });
            }
            if reg.by_source.contains_key(&(row.kind, row.key)) {
                return Err(RestoreError::DuplicateSource {
                    kind: row.kind,
                    key: row.key,
                });
            }
            reg.rows.push((row.kind, row.key));
            reg.by_source.insert((row.kind, row.key), row.id);
        }
        Ok(reg)
    }
}

/// Общая ссылка на реестр уровня (КТ1, шаг 3б).
///
/// Номер кадра или дилеммы нужен в момент создания команды: связи в том же пакете
/// ссылаются на него заранее. Поэтому реестр нужен ткачу, детектору дилемм, волнам —
/// всем, кто раньше пересчитывал номер формулой «хеш → номер». Движок держит одну
/// ссылку и раздаёт её копии; реестр при этом один.
///
/// Клон — это вторая ссылка на тот же реестр, а не копия реестра.
#[derive(Debug, Clone, Default)]
pub struct SharedSutraRegistry(Arc<Mutex<SutraRegistry>>);

impl SharedSutraRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    fn lock(&self) -> MutexGuard<'_, SutraRegistry> {
        // Реестр не оставляется в полусостоянии: register либо добавил строку целиком,
        // либо нет — отравленный замок можно брать как есть.
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Номер для (вид, ключ). Номера кончаются только после 4 млрд узоров;
    /// тогда — громкая остановка, а не тихое переполнение.
    pub fn register(&self, kind: SourceKind, key: u64) -> u32 {
        self.lock()
            .register(kind, key)
            .expect("реестр Сутры заполнен: номера кончились")
    }

    pub fn get(&self, kind: SourceKind, key: u64) -> Option<u32> {
        self.lock().get(kind, key)
    }

    pub fn source_of(&self, id: u32) -> Option<(SourceKind, u64)> {
        self.lock().source_of(id)
    }

    pub fn len(&self) -> usize {
        self.lock().len()
    }

    pub fn is_empty(&self) -> bool {
        self.lock().is_empty()
    }

    /// Строки по порядку номеров — для снимка.
    pub fn rows(&self) -> Vec<SutraRow> {
        self.lock().rows().collect()
    }

    /// Заменить содержимое (восстановление из снимка). Все держатели ссылки
    /// сразу видят восстановленный реестр.
    pub fn replace(&self, registry: SutraRegistry) {
        *self.lock() = registry;
    }

    /// Две ссылки указывают на один реестр?
    pub fn same_as(&self, other: &SharedSutraRegistry) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn same_source_same_id() {
        let mut r = SutraRegistry::new();
        let a = r.register(SourceKind::Axmg, 42).unwrap();
        let _ = r.register(SourceKind::Anchor, 7).unwrap();
        let b = r.register(SourceKind::Axmg, 42).unwrap();
        assert_eq!(a, b);
        assert_eq!(r.get(SourceKind::Axmg, 42), Some(a));
        assert_eq!(r.len(), 2, "повторная регистрация не добавляет строк");
    }

    #[test]
    fn same_key_different_kind_different_id() {
        let mut r = SutraRegistry::new();
        let ids: HashSet<u32> = SourceKind::ALL
            .iter()
            .map(|&k| r.register(k, 0xDEAD_BEEF).unwrap())
            .collect();
        assert_eq!(ids.len(), SourceKind::ALL.len());
    }

    /// Та же проверка, что ловушка КТ1 (`sutra_ids::kt1_trap`), но на реестре.
    #[test]
    fn distinct_sources_never_share_id() {
        const N: u64 = 100_000;
        let mut r = SutraRegistry::new();
        let mut seen: HashMap<u32, (SourceKind, u64)> = HashMap::new();
        for &kind in &SourceKind::ALL {
            for i in 0..N {
                // ключи разбросаны, как настоящие хеши
                let key = i.wrapping_mul(0x9E37_79B9_7F4A_7C15);
                let id = r.register(kind, key).unwrap();
                if let Some(prev) = seen.insert(id, (kind, key)) {
                    panic!("номер {id} выдан дважды: {prev:?} и {:?}", (kind, key));
                }
            }
        }
        assert_eq!(r.len() as u64, N * SourceKind::ALL.len() as u64);
    }

    #[test]
    fn ids_start_at_one_and_are_dense() {
        let mut r = SutraRegistry::new();
        let ids: Vec<u32> = (0..10u64)
            .map(|k| r.register(SourceKind::MayaUp, k * 1000).unwrap())
            .collect();
        assert_eq!(ids, (1..=10).collect::<Vec<u32>>());
        assert_eq!(r.source_of(0), None);
    }

    #[test]
    fn reverse_lookup() {
        let mut r = SutraRegistry::new();
        let id = r.register(SourceKind::MayaDown, 99).unwrap();
        assert_eq!(r.source_of(id), Some((SourceKind::MayaDown, 99)));
        assert_eq!(r.source_of(id + 1), None);
    }

    #[test]
    fn rows_round_trip_keeps_ids() {
        let mut r = SutraRegistry::new();
        let mut issued = Vec::new();
        for &kind in &SourceKind::ALL {
            for key in [1u64, 2, u64::MAX] {
                issued.push((kind, key, r.register(kind, key).unwrap()));
            }
        }
        let saved: Vec<SutraRow> = r.rows().collect();
        let mut back = SutraRegistry::from_rows(saved.clone()).unwrap();
        for &(kind, key, id) in &issued {
            assert_eq!(back.get(kind, key), Some(id), "{kind:?}/{key}");
            assert_eq!(back.register(kind, key).unwrap(), id);
        }
        assert_eq!(back.rows().collect::<Vec<_>>(), saved);
        // новый источник продолжает счёт, старые номера не переиспользуются
        let fresh = back.register(SourceKind::Axmg, 12345).unwrap();
        assert_eq!(fresh, saved.len() as u32 + 1);
    }

    #[test]
    fn restore_rejects_bad_rows() {
        let row = |id, key| SutraRow {
            id,
            kind: SourceKind::Axmg,
            key,
        };
        assert_eq!(
            SutraRegistry::from_rows([row(0, 1)]).unwrap_err(),
            RestoreError::ZeroId
        );
        assert_eq!(
            SutraRegistry::from_rows([row(1, 1), row(3, 2)]).unwrap_err(),
            RestoreError::Gap {
                expected: 2,
                found: 3
            }
        );
        assert_eq!(
            SutraRegistry::from_rows([row(1, 1), row(2, 1)]).unwrap_err(),
            RestoreError::DuplicateSource {
                kind: SourceKind::Axmg,
                key: 1
            }
        );
        assert_eq!(
            SutraRegistry::from_rows_with_max_id([row(1, 1), row(2, 2)], 1).unwrap_err(),
            RestoreError::TooMany
        );
    }

    #[test]
    fn shared_handle_is_one_registry() {
        let a = SharedSutraRegistry::new();
        let b = a.clone();
        let id = a.register(SourceKind::Frame, 7);
        assert_eq!(b.get(SourceKind::Frame, 7), Some(id), "клон видит то же");
        assert_eq!(b.register(SourceKind::Frame, 7), id);
        assert!(a.same_as(&b));
        b.replace(SutraRegistry::new());
        assert!(a.is_empty(), "замена видна через любую ссылку");
    }

    #[test]
    fn full_registry_reports_error() {
        let mut r = SutraRegistry::with_max_id(3);
        for k in 0..3u64 {
            r.register(SourceKind::Anchor, k).unwrap();
        }
        assert_eq!(r.register(SourceKind::Anchor, 99), Err(RegistryFull));
        // уже выданные номера по-прежнему отдаются
        assert_eq!(r.register(SourceKind::Anchor, 1), Ok(2));
        assert_eq!(r.len(), 3);
    }
}
