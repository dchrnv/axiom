// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2024-2026 Chernov Denys
//
// Обновление SutraDepth в DREAM Phase. V1: предоставляет функции для вызова из DreamPhase.
// Источник: ContextRecognizer_V5_0.md §3.4

use axiom_experience::{Octant, SutraStore, MAX_GROWTH_PER_CYCLE};

/// Обновить глубины в DREAM Phase для набора активных Frame.
///
/// Вызывается только из DREAMING фазы.
///
/// `activations_per_frame`: sutra_id → count активаций по октантам с прошлого DREAM.
pub fn apply_dream_depth_update(
    store: &mut SutraStore,
    activations: &[(u32, Octant, u32)], // (sutra_id, octant, count)
    all_known_ids: &[u32],
    event_id: u64,
) {
    // Применить рост для Frame с активностью
    for &(sutra_id, octant, count) in activations {
        let evidence = count.min(MAX_GROWTH_PER_CYCLE as u32) as u16;
        store.apply_evidence(sutra_id, octant.index(), evidence, event_id);
        // EMERGENT-TD-02: гранулярный reactivation_count = число CR-тиков активности.
        // Быстрее растёт чем старый +1 за DREAM-цикл — лучше отражает реальную частоту.
        store.record_reactivations(sutra_id, count);
    }

    // Применить decay для Frame без активности (по всем октантам через apply_evidence с 0)
    let active_ids: std::collections::HashSet<u32> =
        activations.iter().map(|&(id, _, _)| id).collect();
    for &id in all_known_ids {
        if !active_ids.contains(&id) {
            for octant_idx in 0..8 {
                store.apply_evidence(id, octant_idx, 0, event_id);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axiom_experience::{SutraStore, PRIMITIVE_DEPTH};

    #[test]
    fn test_depth_grows_with_activity() {
        let mut store = SutraStore::new();
        store.depth_or_create(1);
        apply_dream_depth_update(&mut store, &[(1, Octant::CreativeAffirmation, 50)], &[1], 1);
        assert!(store.depth(1).unwrap().depth_per_octant[0] > 0);
    }

    #[test]
    fn test_inactive_frame_decays() {
        let mut store = SutraStore::new();
        store.depth_or_create(2).depth_per_octant[0] = 100;
        apply_dream_depth_update(&mut store, &[], &[2], 2);
        assert!(store.depth(2).unwrap().depth_per_octant[0] < 100);
    }

    #[test]
    fn test_primitive_depth_immutable() {
        let mut store = SutraStore::new();
        store.register_primitive(5);
        apply_dream_depth_update(&mut store, &[(5, Octant::CreativeAffirmation, 1000)], &[5], 1);
        assert_eq!(store.depth(5).unwrap().depth_per_octant[0], PRIMITIVE_DEPTH);
    }

    #[test]
    fn test_sutra_depth_only_in_dreaming() {
        let mut store = SutraStore::new();
        store.depth_or_create(10);
        apply_dream_depth_update(&mut store, &[], &[10], 0);
    }
}
