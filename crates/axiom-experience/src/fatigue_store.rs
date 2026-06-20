// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2024-2026 Chernov Denys
//
// FatigueStore — усталость подсистем (CR-V6 Фаза B / V7-B2).
//
// STORE-OPT-01: HashMap<SubsystemId, SubsystemFatigue> → [SubsystemFatigue; 9].
// SubsystemId::index() даёт O(1) доступ без аллокаций и хеширования.
//
// STORE-OPT-03: AoS → SoA.
// apply_to_weights читает только activation_loads — 36 байт в кэше вместо 72.

use crate::types::{SubsystemId, ALL_SUBSYSTEMS};

/// Максимальная нагрузка для нормировки в effective_weight.
///
/// Equilibrium activation_load при непрерывной активности:
///   x = x * DECAY + 1.0 → x = 1.0 / (1.0 - DECAY) = 1.0 / 0.10 = 10.0
pub const MAX_ACTIVATION_LOAD: f32 = 10.0;

/// Коэффициент затухания activation_load за один on_tick (каждые 7 тиков).
pub const DECAY_FACTOR: f32 = 0.90;

/// Доля activation_load, конвертируемая в recovery_debt за один on_tick.
pub const DEBT_RATE: f32 = 0.05;

/// Коэффициент затухания recovery_debt (медленный).
pub const DEBT_DECAY: f32 = 0.998;

/// Коэффициент частичного восстановления при DREAM-пробуждении.
pub const DREAM_RECOVERY: f32 = 0.35;

/// Состояние усталости одной подсистемы.
#[derive(Debug, Clone, Copy)]
pub struct SubsystemFatigue {
    pub activation_load: f32,
    pub recovery_debt: f32,
}

impl Default for SubsystemFatigue {
    fn default() -> Self {
        Self { activation_load: 0.0, recovery_debt: 0.0 }
    }
}

impl SubsystemFatigue {
    pub fn new() -> Self {
        Self::default()
    }

    /// Вычислить эффективный вес с учётом усталости.
    pub fn effective_weight(&self, base_weight: f32) -> f32 {
        let penalty = 0.5 * (self.activation_load / MAX_ACTIVATION_LOAD).min(1.0);
        base_weight * (1.0 - penalty)
    }

    pub fn dream_recover(&mut self) {
        self.activation_load *= DREAM_RECOVERY;
    }

    pub fn is_fatigued(&self) -> bool {
        self.activation_load > MAX_ACTIVATION_LOAD * 0.5
    }

    fn is_default(&self) -> bool {
        self.activation_load == 0.0 && self.recovery_debt == 0.0
    }
}

/// Хранилище усталости по всем подсистемам.
///
/// STORE-OPT-03: SoA вместо AoS.
/// activation_loads и recovery_debts хранятся отдельно.
/// apply_to_weights читает только activation_loads — 36 байт в кэше вместо 72.
#[derive(Debug)]
pub struct FatigueStore {
    activation_loads: [f32; 9],
    recovery_debts:   [f32; 9],
}

impl Default for FatigueStore {
    fn default() -> Self {
        Self::new()
    }
}

impl FatigueStore {
    pub fn new() -> Self {
        Self {
            activation_loads: [0.0; 9],
            recovery_debts:   [0.0; 9],
        }
    }

    /// Обновить усталость после каждого on_tick.
    pub fn update(&mut self, dominant: SubsystemId) {
        for i in 0..9 {
            self.activation_loads[i] *= DECAY_FACTOR;
            self.recovery_debts[i]   *= DEBT_DECAY;
        }
        if let Some(idx) = dominant.index() {
            self.activation_loads[idx] += 1.0;
            self.recovery_debts[idx]   += DEBT_RATE;
        }
    }

    /// Применить частичное DREAM-восстановление ко всем записям.
    pub fn apply_dream_recovery(&mut self) {
        for load in &mut self.activation_loads {
            *load *= DREAM_RECOVERY;
        }
    }

    /// Получить состояние усталости для подсистемы (по значению, SubsystemFatigue is Copy).
    pub fn get(&self, subsystem: SubsystemId) -> Option<SubsystemFatigue> {
        subsystem.index().map(|i| SubsystemFatigue {
            activation_load: self.activation_loads[i],
            recovery_debt:   self.recovery_debts[i],
        })
    }

    /// Применить усталость к весам подсистем [u8; 9] (STORE-OPT-01 API).
    ///
    /// Читает только activation_loads — 36 байт в кэше (STORE-OPT-03).
    pub fn apply_to_weights(&self, weights: &mut [u8; 9]) {
        for (i, w) in weights.iter_mut().enumerate() {
            let load = self.activation_loads[i];
            let debt = self.recovery_debts[i];
            if load != 0.0 || debt != 0.0 {
                let f = SubsystemFatigue { activation_load: load, recovery_debt: debt };
                *w = f.effective_weight(*w as f32).round() as u8;
            }
        }
    }

    /// Итератор по подсистемам с ненулевой усталостью (для диагностики).
    pub fn iter(&self) -> impl Iterator<Item = (SubsystemId, SubsystemFatigue)> + '_ {
        ALL_SUBSYSTEMS.iter().enumerate().filter_map(|(i, &sub)| {
            let load = self.activation_loads[i];
            let debt = self.recovery_debts[i];
            if load != 0.0 || debt != 0.0 {
                Some((sub, SubsystemFatigue { activation_load: load, recovery_debt: debt }))
            } else {
                None
            }
        })
    }

    /// Число подсистем с ненулевой усталостью.
    pub fn len(&self) -> usize {
        (0..9).filter(|&i| self.activation_loads[i] != 0.0 || self.recovery_debts[i] != 0.0).count()
    }

    pub fn is_empty(&self) -> bool {
        self.activation_loads.iter().all(|&v| v == 0.0)
            && self.recovery_debts.iter().all(|&v| v == 0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_no_fatigue_full_weight() {
        let f = SubsystemFatigue::new();
        assert_eq!(f.effective_weight(200.0), 200.0);
    }

    #[test]
    fn test_max_fatigue_half_weight() {
        let f = SubsystemFatigue { activation_load: MAX_ACTIVATION_LOAD, recovery_debt: 0.0 };
        let w = f.effective_weight(200.0);
        assert!((w - 100.0).abs() < 1.0, "expected ~100, got {w}");
    }

    #[test]
    fn test_half_fatigue_three_quarter_weight() {
        let f = SubsystemFatigue { activation_load: MAX_ACTIVATION_LOAD * 0.5, recovery_debt: 0.0 };
        let w = f.effective_weight(200.0);
        assert!((w - 150.0).abs() < 1.0, "expected ~150, got {w}");
    }

    #[test]
    fn test_dream_recovery_reduces_load() {
        let mut f = SubsystemFatigue { activation_load: 8.0, recovery_debt: 1.0 };
        f.dream_recover();
        assert!((f.activation_load - 8.0 * DREAM_RECOVERY).abs() < 1e-5);
        assert_eq!(f.recovery_debt, 1.0);
    }

    #[test]
    fn test_is_fatigued_threshold() {
        let mut f = SubsystemFatigue::new();
        assert!(!f.is_fatigued());
        f.activation_load = MAX_ACTIVATION_LOAD * 0.5 + 0.1;
        assert!(f.is_fatigued());
    }

    #[test]
    fn test_empty_store_no_modification() {
        let store = FatigueStore::new();
        let mut weights = [200u8; 9];
        store.apply_to_weights(&mut weights);
        assert!(weights.iter().all(|&w| w == 200));
    }

    #[test]
    fn test_accumulate_increases_load() {
        let mut store = FatigueStore::new();
        for _ in 0..15 {
            store.update(SubsystemId::Mathematics);
        }
        let f = store.get(SubsystemId::Mathematics).unwrap();
        assert!(f.activation_load > 0.0);
    }

    #[test]
    fn test_load_equilibrium_converges() {
        let mut store = FatigueStore::new();
        for _ in 0..100 {
            store.update(SubsystemId::Mathematics);
        }
        let load = store.get(SubsystemId::Mathematics).unwrap().activation_load;
        assert!((load - MAX_ACTIVATION_LOAD).abs() < 0.5);
    }

    #[test]
    fn test_decay_when_inactive() {
        let mut store = FatigueStore::new();
        for _ in 0..50 { store.update(SubsystemId::Mathematics); }
        let before = store.get(SubsystemId::Mathematics).unwrap().activation_load;
        for _ in 0..5 { store.update(SubsystemId::Writing); }
        let after = store.get(SubsystemId::Mathematics).unwrap().activation_load;
        assert!(after < before);
    }

    #[test]
    fn test_recovery_debt_lingers_after_switch() {
        let mut store = FatigueStore::new();
        for _ in 0..20 { store.update(SubsystemId::Mathematics); }
        let debt_before = store.get(SubsystemId::Mathematics).unwrap().recovery_debt;
        for _ in 0..5 { store.update(SubsystemId::Writing); }
        let debt_after = store.get(SubsystemId::Mathematics).unwrap().recovery_debt;
        assert!(debt_after > 0.0);
        assert!(debt_after < debt_before);
        assert!(debt_after > debt_before * 0.95);
    }

    #[test]
    fn test_apply_to_weights_reduces_fatigued_subsystem() {
        let mut store = FatigueStore::new();
        for _ in 0..100 { store.update(SubsystemId::Mathematics); }
        let mut weights = [200u8; 9];
        store.apply_to_weights(&mut weights);
        let math_idx = SubsystemId::Mathematics.index().unwrap();
        assert!(weights[math_idx] < 150, "expected fatigued weight < 150, got {}", weights[math_idx]);
        assert_eq!(weights[SubsystemId::Writing.index().unwrap()], 200);
    }

    #[test]
    fn test_dream_recovery_reduces_all_fatigues() {
        let mut store = FatigueStore::new();
        for _ in 0..50 { store.update(SubsystemId::Mathematics); }
        for _ in 0..20 { store.update(SubsystemId::Writing); }
        let math_before = store.get(SubsystemId::Mathematics).unwrap().activation_load;
        let wr_before = store.get(SubsystemId::Writing).unwrap().activation_load;
        store.apply_dream_recovery();
        let math_after = store.get(SubsystemId::Mathematics).unwrap().activation_load;
        let wr_after = store.get(SubsystemId::Writing).unwrap().activation_load;
        assert!((math_after - math_before * DREAM_RECOVERY).abs() < 1e-4);
        assert!((wr_after - wr_before * DREAM_RECOVERY).abs() < 1e-4);
    }

    #[test]
    fn test_unknown_not_stored() {
        let mut store = FatigueStore::new();
        store.update(SubsystemId::Unknown);
        assert!(store.is_empty(), "Unknown не должен ничего добавлять");
    }

    #[test]
    fn test_len_counts_active() {
        let mut store = FatigueStore::new();
        assert_eq!(store.len(), 0);
        store.update(SubsystemId::Writing);
        assert_eq!(store.len(), 1);
        store.update(SubsystemId::Logic);
        assert_eq!(store.len(), 2);
    }
}
