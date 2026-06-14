// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2024-2026 Chernov Denys
//
// MetaSubsystemId + MetaStore — мета-режимы второго порядка (CR-V6 Фаза C).
//
// STORE-OPT-01: HashMap<MetaSubsystemId, MetaActivation> → [Option<MetaActivation>; 7].
// Стандартные мета-ID 0x1001–0x1007, индекс = id.0 - 0x1001.
// Custom IDs (0x1100+) → STORE-TD-01 в DEFERRED.

/// Идентификатор мета-подсистемы (режима второго порядка).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct MetaSubsystemId(pub u16);

pub const META_ANALYSIS:    MetaSubsystemId = MetaSubsystemId(0x1001);
pub const META_SYNTHESIS:   MetaSubsystemId = MetaSubsystemId(0x1002);
pub const META_REFLECTION:  MetaSubsystemId = MetaSubsystemId(0x1003);
pub const META_PERCEPTION:  MetaSubsystemId = MetaSubsystemId(0x1004);
pub const META_RECALL:      MetaSubsystemId = MetaSubsystemId(0x1005);
pub const META_IMAGINATION: MetaSubsystemId = MetaSubsystemId(0x1006);
pub const META_DIALOGUE:    MetaSubsystemId = MetaSubsystemId(0x1007);

/// Все стандартные мета-ID в порядке индекса.
const ALL_META: [MetaSubsystemId; 7] = [
    META_ANALYSIS, META_SYNTHESIS, META_REFLECTION, META_PERCEPTION,
    META_RECALL, META_IMAGINATION, META_DIALOGUE,
];

impl MetaSubsystemId {
    /// Индекс в массиве [T; 7]. None для нестандартных ID (0x1100+).
    #[inline]
    pub fn index(self) -> Option<usize> {
        let v = self.0;
        if v >= 0x1001 && v <= 0x1007 { Some((v - 0x1001) as usize) } else { None }
    }

    pub fn name(self) -> &'static str {
        match self.0 {
            0x1001 => "meta_analysis",
            0x1002 => "meta_synthesis",
            0x1003 => "meta_reflection",
            0x1004 => "meta_perception",
            0x1005 => "meta_recall",
            0x1006 => "meta_imagination",
            0x1007 => "meta_dialogue",
            _ => "meta_unknown",
        }
    }
}

/// Текущая активация мета-подсистемы.
#[derive(Debug, Clone)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct MetaActivation {
    pub confidence: f32,
    pub last_matched_event: u64,
}

/// Хранилище активных мета-подсистем.
///
/// STORE-OPT-01: [Option<MetaActivation>; 7] вместо HashMap.
/// Custom IDs (0x1100+) — STORE-TD-01 в DEFERRED.
#[derive(Debug, Default)]
pub struct MetaStore {
    store: [Option<MetaActivation>; 7],
}

impl MetaStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// Активировать или обновить мета-подсистему.
    pub fn activate(&mut self, meta_id: MetaSubsystemId, confidence: f32, event_id: u64) {
        if let Some(idx) = meta_id.index() {
            self.store[idx] = Some(MetaActivation { confidence, last_matched_event: event_id });
        }
        // Custom IDs (0x1100+) пропускаются — STORE-TD-01
    }

    /// Получить текущую активацию.
    pub fn get(&self, meta_id: MetaSubsystemId) -> Option<&MetaActivation> {
        meta_id.index().and_then(|i| self.store[i].as_ref())
    }

    /// Число активных мета-подсистем.
    pub fn len(&self) -> usize {
        self.store.iter().filter(|s| s.is_some()).count()
    }

    pub fn is_empty(&self) -> bool {
        self.store.iter().all(|s| s.is_none())
    }

    /// Итератор по активным записям.
    pub fn iter(&self) -> impl Iterator<Item = (&MetaSubsystemId, &MetaActivation)> {
        ALL_META.iter().enumerate().filter_map(|(i, id)| {
            self.store[i].as_ref().map(|a| (id, a))
        })
    }

    /// Наиболее уверенная активная мета-подсистема.
    pub fn dominant(&self) -> Option<MetaSubsystemId> {
        ALL_META.iter().enumerate()
            .filter_map(|(i, &id)| self.store[i].as_ref().map(|a| (id, a.confidence)))
            .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap())
            .map(|(id, _)| id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_meta_subsystem_id_names() {
        assert_eq!(META_ANALYSIS.name(), "meta_analysis");
        assert_eq!(META_SYNTHESIS.name(), "meta_synthesis");
        assert_eq!(META_REFLECTION.name(), "meta_reflection");
        assert_eq!(MetaSubsystemId(0xFFFF).name(), "meta_unknown");
    }

    #[test]
    fn test_meta_subsystem_id_index() {
        assert_eq!(META_ANALYSIS.index(), Some(0));
        assert_eq!(META_DIALOGUE.index(), Some(6));
        assert_eq!(MetaSubsystemId(0xFFFF).index(), None);
    }

    #[test]
    fn test_meta_store_empty() {
        let store = MetaStore::new();
        assert!(store.is_empty());
        assert_eq!(store.len(), 0);
        assert!(store.dominant().is_none());
    }

    #[test]
    fn test_meta_store_activate_and_get() {
        let mut store = MetaStore::new();
        store.activate(META_ANALYSIS, 0.8, 100);
        let act = store.get(META_ANALYSIS).unwrap();
        assert!((act.confidence - 0.8).abs() < 1e-6);
        assert_eq!(act.last_matched_event, 100);
    }

    #[test]
    fn test_meta_store_dominant() {
        let mut store = MetaStore::new();
        store.activate(META_ANALYSIS, 0.6, 10);
        store.activate(META_SYNTHESIS, 0.9, 20);
        store.activate(META_REFLECTION, 0.4, 30);
        assert_eq!(store.dominant(), Some(META_SYNTHESIS));
    }

    #[test]
    fn test_meta_store_update_overwrites() {
        let mut store = MetaStore::new();
        store.activate(META_ANALYSIS, 0.5, 10);
        store.activate(META_ANALYSIS, 0.9, 50);
        assert_eq!(store.len(), 1);
        assert_eq!(store.get(META_ANALYSIS).unwrap().last_matched_event, 50);
    }

    #[test]
    fn test_custom_id_ignored() {
        let mut store = MetaStore::new();
        store.activate(MetaSubsystemId(0x1100), 0.9, 1);
        assert!(store.is_empty(), "custom ID должен игнорироваться (STORE-TD-01)");
    }
}
