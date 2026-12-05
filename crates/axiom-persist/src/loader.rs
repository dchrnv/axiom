// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2024-2026 Chernov Denys
//
// MemoryLoader — десериализация состояния Engine с диска.

use crate::error::PersistError;
use crate::format::{StoredEngineState, StoredEngineStateV2, StoredTrace};
use crate::manifest::{MemoryManifest, FORMAT_VERSION_V2};
use axiom_runtime::AxiomEngine;
use std::path::Path;

/// Фактор понижения weight при импорте traces.
///
/// Загруженные traces получают weight × 0.7 — система должна подтвердить
/// опыт собственной обработкой перед полным усилением.
pub const IMPORT_WEIGHT_FACTOR: f32 = 0.7;

/// Результат загрузки.
pub struct LoadResult {
    /// Восстановленный engine
    pub engine: AxiomEngine,
    /// Manifest (статистика)
    pub manifest: MemoryManifest,
    /// Число импортированных traces
    pub traces_imported: u32,
    /// Число импортированных tension traces
    pub tension_imported: u32,
}

/// Загрузить состояние Engine из директории `dir`.
///
/// Алгоритм:
/// 1. Проверить manifest.yaml (наличие, версия)
/// 2. Прочитать engine_state.bin
/// 3. Восстановить Engine через `restore_from(snapshot)`
/// 4. Импортировать traces с weight × IMPORT_WEIGHT_FACTOR
/// 5. Импортировать tension traces
pub fn load(dir: &Path) -> Result<LoadResult, PersistError> {
    // 1. Manifest
    let manifest = MemoryManifest::load_from(dir)?;

    // 2. engine_state.bin
    let state_path = dir.join("engine_state.bin");
    if !state_path.exists() {
        return Err(PersistError::NotFound(state_path.display().to_string()));
    }
    let bytes = std::fs::read(&state_path)?;
    let state: StoredEngineState = if manifest.version == FORMAT_VERSION_V2 {
        let (v2, _): (StoredEngineStateV2, _) =
            bincode::serde::decode_from_slice(&bytes, bincode::config::standard())
                .map_err(|e| PersistError::Decode(e.to_string()))?;
        StoredEngineState::from_v2(v2)
    } else {
        let (v3, _): (StoredEngineState, _) =
            bincode::serde::decode_from_slice(&bytes, bincode::config::standard())
                .map_err(|e| PersistError::Decode(e.to_string()))?;
        v3
    };

    // 3. Восстановить токены/связи через EngineSnapshot.
    // Строки реестра Сутры проверяются до восстановления: испорченный файл — ошибка
    // загрузки, а не молча неверные номера.
    axiom_runtime::SutraRegistry::from_rows(state.sutra_rows.iter().copied())
        .map_err(|e| PersistError::Decode(format!("реестр Сутры: {e}")))?;
    let snapshot = state_to_snapshot(&state);
    let mut engine = AxiomEngine::restore_from(&snapshot);

    // 4. Импортировать Experience traces (с понижением weight)
    let traces_imported = state.traces.len() as u32;
    {
        let exp = engine.ashti.experience_mut();
        for stored in state.traces {
            let trace = apply_import_factor(stored);
            exp.import_trace(trace.into());
        }
    }

    // 5. Tension traces
    let tension_imported = state.tension.len() as u32;
    {
        let exp = engine.ashti.experience_mut();
        for stored in state.tension {
            exp.import_tension_trace(stored.into());
        }
    }

    // 6. ARB-TD-05: восстановить калиброванные min_confidence в TrustConfig
    if !state.trust_calibration.is_empty() {
        let cal: Vec<(u8, u8, f32)> = state
            .trust_calibration
            .iter()
            .map(|e| (e.source, e.advisory_type, e.min_confidence))
            .collect();
        engine.over_domain_arbiter.import_trust_calibration(&cal);
    }

    // 7. ARB-TD-06: восстановить веса октантов CognitiveProfile (с клампингом)
    if let Some(weights) = state.octant_weights {
        use axiom_runtime::over_domain::arbiter::CognitiveProfile;
        *engine.over_domain_arbiter.cognitive_profile_mut() = CognitiveProfile::with_weights(weights);
    }

    // 8. CR-TD-04: восстановить ActivityTrace history
    if let Some(bytes) = state.activity_trace {
        use axiom_runtime::over_domain::context_recognizer::ActivityTrace;
        if let Ok((trace, _)) = bincode::serde::decode_from_slice::<ActivityTrace, _>(
            &bytes,
            bincode::config::standard(),
        ) {
            engine.context_recognizer.restore_activity_trace(trace);
        }
    }

    Ok(LoadResult {
        engine,
        manifest,
        traces_imported,
        tension_imported,
    })
}

/// Конвертировать StoredEngineState → EngineSnapshot (без traces).
fn state_to_snapshot(state: &StoredEngineState) -> axiom_runtime::EngineSnapshot {
    use axiom_config::DomainConfig;
    use axiom_runtime::DomainSnapshot;

    let domains = state
        .domains
        .iter()
        .map(|sd| DomainSnapshot {
            domain_id: sd.domain_id as u16,
            config: sd
                .config
                .unwrap_or_else(|| DomainConfig::factory_void(sd.domain_id as u16, 0)),
            tokens: sd.tokens.clone(),
            connections: sd.connections.clone(),
        })
        .collect();

    axiom_runtime::EngineSnapshot {
        domains,
        com_next_id: state.com_next_id,
        tick_count: state.tick_count,
        created_at: 0,
        sutra_rows: state.sutra_rows.clone(),
        receiving: state.receiving.clone(),
        receiving_parts: state.receiving_parts.clone(),
        receiving_marks: state.receiving_marks.clone(),
    }
}

/// Применить IMPORT_WEIGHT_FACTOR к весу следа.
fn apply_import_factor(mut stored: StoredTrace) -> StoredTrace {
    stored.weight = (stored.weight * IMPORT_WEIGHT_FACTOR).max(0.001);
    stored
}
