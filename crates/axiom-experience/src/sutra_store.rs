// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2024-2026 Chernov Denys
//
// SutraStore — объединённое хранилище per-sutra данных (STORE-OPT-02).
//
// Заменяет SutraDepthStore + InterpretationProfileStore + ModalityStore
// одним HashMap<u32, SutraRecord>. Один lookup вместо трёх.
//
// SutraRecord живёт только когда хотя бы одно из полей заполнено.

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

/// Все данные, привязанные к одному sutra_id.
#[derive(Debug, Clone)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SutraRecord {
    /// Глубина укоренённости (None = не создана).
    pub depth: Option<SutraDepthEntry>,
    /// Профиль интерпретации (None = ещё не оценён).
    pub profile: Option<InterpretationProfile>,
    /// Модальность (Text по умолчанию).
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

/// Объединённое per-sutra хранилище (STORE-OPT-02).
///
/// Заменяет три отдельных HashMap одним.
/// Запись создаётся при первом обращении, удаляется когда становится пустой.
#[derive(Debug, Default, Clone)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SutraStore {
    records: HashMap<u32, SutraRecord>,
}

impl SutraStore {
    pub fn new() -> Self {
        Self::default()
    }

    // ═══════════════════════════════════════════════════════════════════════
    // Depth (ex-SutraDepthStore)
    // ═══════════════════════════════════════════════════════════════════════

    pub fn depth(&self, sutra_id: u32) -> Option<&SutraDepthEntry> {
        self.records.get(&sutra_id)?.depth.as_ref()
    }

    pub fn depth_mut(&mut self, sutra_id: u32) -> Option<&mut SutraDepthEntry> {
        self.records.get_mut(&sutra_id)?.depth.as_mut()
    }

    pub fn depth_or_create(&mut self, sutra_id: u32) -> &mut SutraDepthEntry {
        let rec = self.records.entry(sutra_id).or_insert_with(SutraRecord::new_empty);
        rec.depth.get_or_insert_with(|| SutraDepthEntry::new(sutra_id))
    }

    pub fn register_primitive(&mut self, sutra_id: u32) {
        let rec = self.records.entry(sutra_id).or_insert_with(SutraRecord::new_empty);
        rec.depth.get_or_insert_with(|| SutraDepthEntry::new_primitive(sutra_id));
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
        for rec in self.records.values_mut() {
            if let Some(ref mut entry) = rec.depth {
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
        if let Some(rec) = self.records.get_mut(&sutra_id) {
            rec.depth = None;
            if rec.is_empty() { self.records.remove(&sutra_id); }
        }
    }

    pub fn depth_len(&self) -> usize {
        self.records.values().filter(|r| r.depth.is_some()).count()
    }

    pub fn avg_depths(&self) -> [u32; 8] {
        let entries: Vec<_> = self.records.values().filter_map(|r| r.depth.as_ref()).collect();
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
    // Profile (ex-InterpretationProfileStore)
    // ═══════════════════════════════════════════════════════════════════════

    pub fn profile(&self, sutra_id: u32) -> Option<&InterpretationProfile> {
        self.records.get(&sutra_id)?.profile.as_ref()
    }

    pub fn profile_mut(&mut self, sutra_id: u32) -> Option<&mut InterpretationProfile> {
        self.records.get_mut(&sutra_id)?.profile.as_mut()
    }

    pub fn insert_profile(&mut self, profile: InterpretationProfile) {
        let id = profile.frame_anchor_sutra_id;
        let rec = self.records.entry(id).or_insert_with(SutraRecord::new_empty);
        rec.profile = Some(profile);
    }

    pub fn remove_profile(&mut self, sutra_id: u32) {
        if let Some(rec) = self.records.get_mut(&sutra_id) {
            rec.profile = None;
            if rec.is_empty() { self.records.remove(&sutra_id); }
        }
    }

    pub fn profile_len(&self) -> usize {
        self.records.values().filter(|r| r.profile.is_some()).count()
    }

    pub fn frames_with_primary<'a>(
        &'a self, subsystem: SubsystemId,
    ) -> impl Iterator<Item = &'a InterpretationProfile> {
        self.records.values()
            .filter_map(|r| r.profile.as_ref())
            .filter(move |p| p.primary == subsystem)
    }

    pub fn dominant_primary(&self) -> Option<SubsystemId> {
        self.dominant_primary_as_u8().map(|v| {
            if v < 9 { ALL_SUBSYSTEMS[v as usize] } else { SubsystemId::Unknown }
        })
    }

    pub fn dominant_primary_as_u8(&self) -> Option<u8> {
        let profiles: Vec<_> = self.records.values().filter_map(|r| r.profile.as_ref()).collect();
        if profiles.is_empty() { return None; }
        let mut counts = [0u32; 10];
        for p in &profiles {
            let idx = p.primary.index().unwrap_or(9);
            counts[idx] += 1;
        }
        counts.iter().enumerate().max_by_key(|&(_, &v)| v).map(|(i, _)| i as u8)
    }

    // ═══════════════════════════════════════════════════════════════════════
    // Modality (ex-ModalityStore)
    // ═══════════════════════════════════════════════════════════════════════

    pub fn modality(&self, sutra_id: u32) -> Modality {
        self.records.get(&sutra_id).map(|r| r.modality).unwrap_or(Modality::Text)
    }

    pub fn set_modality(&mut self, sutra_id: u32, modality: Modality) {
        let rec = self.records.entry(sutra_id).or_insert_with(SutraRecord::new_empty);
        rec.modality = modality;
    }

    /// Удалить записи с sutra_id не из known_ids (используется ModalityStore::retain_known).
    pub fn retain_modality_known(&mut self, known_ids: &[u32]) {
        self.records.retain(|id, rec| {
            if known_ids.contains(id) {
                true
            } else {
                // Сбросить модальность к дефолту; если запись пуста — удалить
                rec.modality = Modality::Text;
                !rec.is_empty()
            }
        });
    }

    // ═══════════════════════════════════════════════════════════════════════
    // Общее
    // ═══════════════════════════════════════════════════════════════════════

    pub fn len(&self) -> usize { self.records.len() }
    pub fn is_empty(&self) -> bool { self.records.is_empty() }

    /// Итератор по всем sutra_id с данными.
    pub fn ids(&self) -> impl Iterator<Item = u32> + '_ {
        self.records.keys().copied()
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
        // Один record для sutra_id=1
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
        store.apply_evidence(2, 0, 50, 2); // примитив не меняется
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
        assert_eq!(store.modality(2), Modality::Text); // сброшен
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
}
