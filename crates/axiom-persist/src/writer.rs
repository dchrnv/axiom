// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2024-2026 Chernov Denys
//
// MemoryWriter — сериализация состояния Engine на диск.

use crate::error::PersistError;
use crate::format::{StoredDomain, StoredEngineState, StoredTensionTrace, StoredTrace, StoredTrustEntry};
use crate::manifest::{ManifestContents, MemoryManifest};
use axiom_runtime::AxiomEngine;
use std::path::Path;

/// Параметры записи.
pub struct WriteOptions {
    /// Минимальный weight trace для сохранения (0.0 = сохранять все).
    pub trace_weight_threshold: f32,
}

impl Default for WriteOptions {
    fn default() -> Self {
        Self {
            trace_weight_threshold: 0.0,
        }
    }
}

/// Записывает состояние Engine в директорию `dir`.
///
/// Создаёт директорию если не существует.
/// Порядок записи: engine_state.bin → manifest.yaml (последним).
/// Если запись прервана до manifest → при загрузке чистый старт.
pub fn save(
    engine: &AxiomEngine,
    dir: &Path,
    opts: &WriteOptions,
) -> Result<MemoryManifest, PersistError> {
    std::fs::create_dir_all(dir)?;

    let snapshot = engine.snapshot();
    let experience = engine.ashti.experience();

    // Домены (сохраняем DomainConfig для полного восстановления)
    let domains: Vec<StoredDomain> = snapshot
        .domains
        .iter()
        .map(|ds| StoredDomain {
            domain_id: ds.domain_id as u32,
            tokens: ds.tokens.clone(),
            connections: ds.connections.clone(),
            config: Some(ds.config),
        })
        .collect();

    // Experience traces с фильтром по threshold
    let traces: Vec<StoredTrace> = experience
        .traces()
        .iter()
        .filter(|t| t.weight >= opts.trace_weight_threshold)
        .map(StoredTrace::from)
        .collect();

    // Tension traces
    let tension: Vec<StoredTensionTrace> = experience
        .tension_traces()
        .iter()
        .map(StoredTensionTrace::from)
        .collect();

    // Статистика для manifest
    let contents = ManifestContents {
        domains: domains.len() as u32,
        tokens: domains.iter().map(|d| d.tokens.len() as u32).sum(),
        connections: domains.iter().map(|d| d.connections.len() as u32).sum(),
        traces: traces.len() as u32,
        tension_traces: tension.len() as u32,
    };

    // ARB-TD-05: TrustConfig calibration
    let trust_calibration: Vec<StoredTrustEntry> = engine
        .over_domain_arbiter
        .export_trust_calibration()
        .into_iter()
        .map(|(source, advisory_type, min_confidence)| StoredTrustEntry {
            source,
            advisory_type,
            min_confidence,
        })
        .collect();

    // ARB-TD-06: CognitiveProfile octant_weights
    let octant_weights = Some(engine.over_domain_arbiter.cognitive_profile().octant_weights);

    // CR-TD-04: ActivityTrace history
    let activity_trace = bincode::serde::encode_to_vec(
        engine.context_recognizer.activity_trace_snapshot(),
        bincode::config::standard(),
    ).ok();

    let state = StoredEngineState {
        tick_count: snapshot.tick_count,
        com_next_id: snapshot.com_next_id,
        domains,
        traces,
        tension,
        trust_calibration,
        octant_weights,
        activity_trace,
        sutra_rows: snapshot.sutra_rows.clone(),
        receiving: snapshot.receiving.clone(),
        receiving_parts: snapshot.receiving_parts.clone(),
        receiving_marks: snapshot.receiving_marks.clone(),
    };

    // Атомарная запись engine_state.bin:
    //   1. Пишем во временный файл
    //   2. Переименовываем (atomic на Linux)
    //   3. Manifest — последним (маркер успешной записи)
    let bytes = bincode::serde::encode_to_vec(&state, bincode::config::standard())
        .map_err(|e| PersistError::Encode(e.to_string()))?;
    let tmp_path = dir.join("engine_state.bin.tmp");
    std::fs::write(&tmp_path, &bytes)?;
    std::fs::rename(&tmp_path, dir.join("engine_state.bin"))?;

    // Manifest обновляется последним — маркер успешной записи
    let manifest = MemoryManifest::new(snapshot.tick_count, snapshot.com_next_id, contents);
    manifest.write_to(dir)?;

    Ok(manifest)
}
