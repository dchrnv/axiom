// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2024-2026 Chernov Denys
//
// SutraStore — объединённое хранилище per-sutra данных (STORE-OPT-02 + STORE-OPT-04).
//
// STORE-OPT-04: HashMap<u32, SutraRecord> → SoA + вторичный индекс.
// Параллельные Vec'ы для cache-friendly сканирования колонок.
// Вторичный индекс index: HashMap<u32, usize> для O(1) поиска по sutra_id.
//
// dominant_primary_as_u8() и frames_with_primary() сканируют contiguous profiles-Vec.
// avg_depths() сканирует contiguous depths-Vec.
// Удаление: swap_remove + починить index для перемещённого элемента.

use std::collections::HashMap;

use crate::{
    interpretation_profile_store::InterpretationProfile,
    modality_store::Modality,
    sutra_depth_store::{
        SutraDepthEntry, DECAY_PER_CYCLE, MAX_GROWTH_PER_CYCLE, PRIMITIVE_DEPTH, PROMOTED_DEPTH,
    },
    types::SubsystemId,
    ALL_SUBSYSTEMS,
};

/// Все данные, привязанные к одному sutra_id (публичная структура для совместимости).
#[derive(Debug, Clone)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SutraRecord {
    pub depth: Option<SutraDepthEntry>,
    pub profile: Option<InterpretationProfile>,
    pub modality: Modality,
}

impl SutraRecord {
    fn new_empty() -> Self {
        Self { depth: None, profile: None, modality: Modality::Text }
    }

    fn is_empty(&self) -> bool {
        self.depth.is_none() && self.profile.is_none() && matches!(self.modality, Modality::Text)
    }
}

/// Объединённое per-sutra хранилище (STORE-OPT-04: SoA + вторичный индекс).
#[derive(Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SutraStore {
    /// sutra_id → позиция в параллельных Vec'ах.
    index: HashMap<u32, usize>,
    sutra_ids:  Vec<u32>,
    depths:     Vec<Option<SutraDepthEntry>>,
    profiles:   Vec<Option<InterpretationProfile>>,
    modalities: Vec<Modality>,
}

impl Clone for SutraStore {
    fn clone(&self) -> Self {
        Self {
            index:      self.index.clone(),
            sutra_ids:  self.sutra_ids.clone(),
            depths:     self.depths.clone(),
            profiles:   self.profiles.clone(),
            modalities: self.modalities.clone(),
        }
    }
}

impl SutraStore {
    pub fn new() -> Self {
        Self::default()
    }

    // ── Внутренние helpers ───────────────────────────────────────────────────

    /// Найти или создать слот для sutra_id. Возвращает индекс в Vec'ах.
    fn slot_or_create(&mut self, sutra_id: u32) -> usize {
        if let Some(&pos) = self.index.get(&sutra_id) {
            return pos;
        }
        let pos = self.sutra_ids.len();
        self.sutra_ids.push(sutra_id);
        self.depths.push(None);
        self.profiles.push(None);
        self.modalities.push(Modality::Text);
        self.index.insert(sutra_id, pos);
        pos
    }

    /// Удалить слот по позиции (swap_remove + фикс индекса).
    fn remove_at(&mut self, pos: usize) {
        let removed_id = self.sutra_ids[pos];
        let last = self.sutra_ids.len() - 1;
        self.sutra_ids.swap_remove(pos);
        self.depths.swap_remove(pos);
        self.profiles.swap_remove(pos);
        self.modalities.swap_remove(pos);
        self.index.remove(&removed_id);
        if pos < last {
            // Элемент из last переместился на pos
            let moved_id = self.sutra_ids[pos];
            self.index.insert(moved_id, pos);
        }
    }

    fn slot_is_empty(&self, pos: usize) -> bool {
        self.depths[pos].is_none()
            && self.profiles[pos].is_none()
            && matches!(self.modalities[pos], Modality::Text)
    }

    fn cleanup_if_empty(&mut self, pos: usize) {
        if self.slot_is_empty(pos) {
            self.remove_at(pos);
        }
    }

    // ═══════════════════════════════════════════════════════════════════════
    // Depth
    // ═══════════════════════════════════════════════════════════════════════

    pub fn depth(&self, sutra_id: u32) -> Option<&SutraDepthEntry> {
        let &pos = self.index.get(&sutra_id)?;
        self.depths[pos].as_ref()
    }

    pub fn depth_mut(&mut self, sutra_id: u32) -> Option<&mut SutraDepthEntry> {
        let &pos = self.index.get(&sutra_id)?;
        self.depths[pos].as_mut()
    }

    pub fn depth_or_create(&mut self, sutra_id: u32) -> &mut SutraDepthEntry {
        let pos = self.slot_or_create(sutra_id);
        self.depths[pos].get_or_insert_with(|| SutraDepthEntry::new(sutra_id))
    }

    pub fn register_primitive(&mut self, sutra_id: u32) {
        let pos = self.slot_or_create(sutra_id);
        self.depths[pos].get_or_insert_with(|| SutraDepthEntry::new_primitive(sutra_id));
    }

    pub fn apply_evidence(&mut self, sutra_id: u32, octant: usize, evidence: u16, current_event: u64) {
        debug_assert!(octant < 8);
        let entry = self.depth_or_create(sutra_id);
        if entry.depth_per_octant[octant] == PRIMITIVE_DEPTH { return; }
        entry.last_settle_event = current_event;
        if evidence > 0 {
            let growth = evidence.min(MAX_GROWTH_PER_CYCLE);
            entry.depth_per_octant[octant] = entry.depth_per_octant[octant].saturating_add(growth);
        } else {
            entry.depth_per_octant[octant] = entry.depth_per_octant[octant].saturating_sub(DECAY_PER_CYCLE);
        }
    }

    pub fn record_reactivations(&mut self, sutra_id: u32, count: u32) {
        if count == 0 { return; }
        let entry = self.depth_or_create(sutra_id);
        if !entry.is_primitive() {
            entry.reactivation_count = entry.reactivation_count.saturating_add(count);
        }
    }

    pub fn apply_global_decay(&mut self, current_event: u64) {
        for d in &mut self.depths {
            if let Some(ref mut entry) = d {
                if entry.is_primitive() { continue; }
                for d in &mut entry.depth_per_octant {
                    *d = d.saturating_sub(DECAY_PER_CYCLE);
                }
                entry.last_settle_event = current_event;
            }
        }
    }

    pub fn set_promoted_depth(&mut self, sutra_id: u32, octant: usize, current_event: u64) {
        debug_assert!(octant < 8);
        let entry = self.depth_or_create(sutra_id);
        entry.depth_per_octant[octant] = PROMOTED_DEPTH;
        entry.last_settle_event = current_event;
    }

    pub fn depth_remove(&mut self, sutra_id: u32) {
        if let Some(&pos) = self.index.get(&sutra_id) {
            self.depths[pos] = None;
            self.cleanup_if_empty(pos);
        }
    }

    pub fn depth_len(&self) -> usize {
        self.depths.iter().filter(|d| d.is_some()).count()
    }

    pub fn avg_depths(&self) -> [u32; 8] {
        let entries: Vec<_> = self.depths.iter().filter_map(|d| d.as_ref()).collect();
        if entries.is_empty() { return [0; 8]; }
        let mut sums = [0u64; 8];
        for e in &entries {
            for i in 0..8 { sums[i] += e.depth_per_octant[i] as u64; }
        }
        let n = entries.len() as u64;
        let mut out = [0u32; 8];
        for i in 0..8 { out[i] = (sums[i] / n) as u32; }
        out
    }

    // ═══════════════════════════════════════════════════════════════════════
    // Profile
    // ═══════════════════════════════════════════════════════════════════════

    pub fn profile(&self, sutra_id: u32) -> Option<&InterpretationProfile> {
        let &pos = self.index.get(&sutra_id)?;
        self.profiles[pos].as_ref()
    }

    pub fn profile_mut(&mut self, sutra_id: u32) -> Option<&mut InterpretationProfile> {
        let &pos = self.index.get(&sutra_id)?;
        self.profiles[pos].as_mut()
    }

    pub fn insert_profile(&mut self, profile: InterpretationProfile) {
        let id = profile.frame_anchor_sutra_id;
        let pos = self.slot_or_create(id);
        self.profiles[pos] = Some(profile);
    }

    pub fn remove_profile(&mut self, sutra_id: u32) {
        if let Some(&pos) = self.index.get(&sutra_id) {
            self.profiles[pos] = None;
            self.cleanup_if_empty(pos);
        }
    }

    pub fn profile_len(&self) -> usize {
        self.profiles.iter().filter(|p| p.is_some()).count()
    }

    pub fn frames_with_primary<'a>(
        &'a self, subsystem: SubsystemId,
    ) -> impl Iterator<Item = &'a InterpretationProfile> {
        self.profiles.iter()
            .filter_map(|p| p.as_ref())
            .filter(move |p| p.primary == subsystem)
    }

    pub fn dominant_primary(&self) -> Option<SubsystemId> {
        self.dominant_primary_as_u8().map(|v| {
            if v < 9 { ALL_SUBSYSTEMS[v as usize] } else { SubsystemId::Unknown }
        })
    }

    pub fn dominant_primary_as_u8(&self) -> Option<u8> {
        let mut counts = [0u32; 10];
        let mut any = false;
        for p in self.profiles.iter().filter_map(|p| p.as_ref()) {
            let idx = p.primary.index().unwrap_or(9);
            counts[idx] += 1;
            any = true;
        }
        if !any { return None; }
        counts.iter().enumerate().max_by_key(|&(_, &v)| v).map(|(i, _)| i as u8)
    }

    // ═══════════════════════════════════════════════════════════════════════
    // Modality
    // ═══════════════════════════════════════════════════════════════════════

    pub fn modality(&self, sutra_id: u32) -> Modality {
        self.index.get(&sutra_id)
            .map(|&pos| self.modalities[pos])
            .unwrap_or(Modality::Text)
    }

    pub fn set_modality(&mut self, sutra_id: u32, modality: Modality) {
        let pos = self.slot_or_create(sutra_id);
        self.modalities[pos] = modality;
    }

    pub fn retain_modality_known(&mut self, known_ids: &[u32]) {
        // Собираем позиции для удаления (итерируем в обратном порядке для swap_remove)
        let to_reset: Vec<usize> = self.sutra_ids.iter().enumerate()
            .filter(|(_, id)| !known_ids.contains(id))
            .map(|(pos, _)| pos)
            .collect();

        // Сбрасываем модальность к дефолту; если запись пустая — удаляем
        // Итерируем в обратном порядке чтобы swap_remove не сломал индексы
        let mut to_remove: Vec<usize> = Vec::new();
        for pos in to_reset {
            self.modalities[pos] = Modality::Text;
            if self.slot_is_empty(pos) {
                to_remove.push(pos);
            }
        }
        to_remove.sort_unstable_by(|a, b| b.cmp(a));
        for pos in to_remove {
            self.remove_at(pos);
        }
    }

    // ═══════════════════════════════════════════════════════════════════════
    // Общее
    // ═══════════════════════════════════════════════════════════════════════

    pub fn len(&self) -> usize { self.sutra_ids.len() }
    pub fn is_empty(&self) -> bool { self.sutra_ids.is_empty() }

    pub fn ids(&self) -> impl Iterator<Item = u32> + '_ {
        self.sutra_ids.iter().copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ContextSnapshot, FrameComposition, Octant};

    fn ctx() -> ContextSnapshot {
        ContextSnapshot { primary_subsystem: SubsystemId::Writing, primary_octant: Octant::CreativeAffirmation, event_id: 1 }
    }

    fn make_profile(id: u32, sub: SubsystemId) -> InterpretationProfile {
        InterpretationProfile::new(id, sub, Octant::CreativeAffirmation, FrameComposition::C1Atom, ctx())
    }

    #[test]
    fn test_single_lookup_depth_and_profile() {
        let mut store = SutraStore::new();
        store.depth_or_create(1);
        store.insert_profile(make_profile(1, SubsystemId::Writing));
        assert_eq!(store.len(), 1);
        assert!(store.depth(1).is_some());
        assert!(store.profile(1).is_some());
    }

    #[test]
    fn test_depth_methods() {
        let mut store = SutraStore::new();
        store.apply_evidence(1, 3, 200, 1);
        assert_eq!(store.depth(1).unwrap().depth_per_octant[3], 100);
        store.register_primitive(2);
        assert!(store.depth(2).unwrap().is_primitive());
        store.apply_evidence(2, 0, 50, 2);
        assert_eq!(store.depth(2).unwrap().depth_per_octant[0], PRIMITIVE_DEPTH);
    }

    #[test]
    fn test_profile_dominant() {
        let mut store = SutraStore::new();
        store.insert_profile(make_profile(1, SubsystemId::Writing));
        store.insert_profile(make_profile(2, SubsystemId::Writing));
        store.insert_profile(make_profile(3, SubsystemId::Mathematics));
        assert_eq!(store.dominant_primary(), Some(SubsystemId::Writing));
    }

    #[test]
    fn test_modality_default_text() {
        let store = SutraStore::new();
        assert_eq!(store.modality(42), Modality::Text);
    }

    #[test]
    fn test_retain_modality_known() {
        let mut store = SutraStore::new();
        store.set_modality(1, Modality::Vision);
        store.set_modality(2, Modality::Vision);
        store.retain_modality_known(&[1]);
        assert_eq!(store.modality(1), Modality::Vision);
        assert_eq!(store.modality(2), Modality::Text);
    }

    #[test]
    fn test_remove_cleans_up_record() {
        let mut store = SutraStore::new();
        store.insert_profile(make_profile(1, SubsystemId::Writing));
        store.remove_profile(1);
        assert_eq!(store.len(), 0, "пустая запись должна удаляться");
    }

    #[test]
    fn test_global_decay_skips_primitives() {
        let mut store = SutraStore::new();
        store.register_primitive(1);
        store.apply_evidence(2, 0, 50, 1);
        store.apply_global_decay(2);
        assert_eq!(store.depth(1).unwrap().depth_per_octant[0], PRIMITIVE_DEPTH);
        assert_eq!(store.depth(2).unwrap().depth_per_octant[0], 50 - DECAY_PER_CYCLE);
    }

    #[test]
    fn test_swap_remove_index_integrity() {
        let mut store = SutraStore::new();
        // Вставляем 3 записи
        store.depth_or_create(10);
        store.depth_or_create(20);
        store.depth_or_create(30);
        assert_eq!(store.len(), 3);
        // Удаляем среднюю — swap_remove переставляет 30 на место 20
        store.depth_remove(20);
        assert_eq!(store.len(), 2);
        // Обе оставшиеся должны быть доступны
        assert!(store.depth(10).is_some());
        assert!(store.depth(30).is_some());
        assert!(store.depth(20).is_none());
    }

    #[test]
    fn test_depth_len_and_avg() {
        let mut store = SutraStore::new();
        store.apply_evidence(1, 0, 200, 1);
        store.apply_evidence(2, 0, 100, 1);
        assert_eq!(store.depth_len(), 2);
        let avg = store.avg_depths();
        assert!(avg[0] > 0);
    }

    #[test]
    fn test_clone() {
        let mut store = SutraStore::new();
        store.depth_or_create(1);
        store.insert_profile(make_profile(2, SubsystemId::Logic));
        let cloned = store.clone();
        assert_eq!(cloned.len(), store.len());
        assert!(cloned.depth(1).is_some());
        assert!(cloned.profile(2).is_some());
    }
}
