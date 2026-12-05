// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2024-2026 Chernov Denys
//
// AXMONE, приёмная: формат v3 хранит сущности приёмной; файлы v2 читаются
// с переводом (спека docs/specs/spec-receiving.md, ход, шаг 5).

use axiom_config::AnchorSet;
use axiom_persist::format::{StoredEngineState, StoredEngineStateV2};
use axiom_persist::{load, save, WriteOptions, FORMAT_VERSION_V2};
use axiom_runtime::{AxiomEngine, Place};
use axiom_ucl::{OpCode, UclCommand};
use std::path::{Path, PathBuf};

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("axiom-persist-receiving-{}", name));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

/// Движок с кадрами в приёмной: 20 разных входов по 50 раз.
fn engine_with_frames() -> AxiomEngine {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../config");
    let mut engine = AxiomEngine::new();
    engine.inject_anchor_tokens(&AnchorSet::load(&dir).expect("якоря из config/"));
    let tick = UclCommand::new(OpCode::TickForward, 0, 100, 0);
    for _ in 0..50 {
        for s in 0..20u32 {
            let mut cmd = UclCommand::new(OpCode::InjectToken, 100, 100, 0);
            cmd.payload[0] = 100;
            cmd.payload[4..8].copy_from_slice(&(40.0 + s as f32 * 9.0).to_le_bytes());
            cmd.payload[8..12].copy_from_slice(&(s as f32 * 1500.0).to_le_bytes());
            engine.process_and_observe(&cmd);
        }
        for _ in 0..5 {
            engine.process_command(&tick);
        }
    }
    engine
}

fn novice_ids(engine: &AxiomEngine) -> Vec<u32> {
    engine.receiving().novices().iter().map(|t| t.sutra_id).collect()
}

#[test]
fn v3_keeps_the_receiving() {
    let engine = engine_with_frames();
    let ids = novice_ids(&engine);
    assert!(!ids.is_empty(), "после прогона в приёмной есть кадры");

    let dir = temp_dir("v3");
    save(&engine, &dir, &WriteOptions::default()).expect("save");
    let loaded = load(&dir).expect("load").engine;
    assert_eq!(novice_ids(&loaded), ids);
    for id in ids {
        assert_eq!(loaded.place_of(id), Place::Receiving);
    }
}

#[test]
fn v2_is_read_with_conversion() {
    let engine = engine_with_frames();
    let ids = novice_ids(&engine);
    assert!(!ids.is_empty());

    // Сохраняем v3 и переписываем файл в формат v2: состояние без приёмной,
    // в манифесте версия v2.
    let dir = temp_dir("v2");
    save(&engine, &dir, &WriteOptions::default()).expect("save");
    let path = dir.join("engine_state.bin");
    let bytes = std::fs::read(&path).unwrap();
    let (v3, _): (StoredEngineState, _) =
        bincode::serde::decode_from_slice(&bytes, bincode::config::standard()).unwrap();
    let v2 = StoredEngineStateV2 {
        tick_count: v3.tick_count,
        com_next_id: v3.com_next_id,
        domains: v3.domains,
        traces: v3.traces,
        tension: v3.tension,
        trust_calibration: v3.trust_calibration,
        octant_weights: v3.octant_weights,
        activity_trace: v3.activity_trace,
        sutra_rows: v3.sutra_rows,
    };
    std::fs::write(&path, bincode::serde::encode_to_vec(&v2, bincode::config::standard()).unwrap())
        .unwrap();
    let manifest_path = dir.join("manifest.yaml");
    let manifest = std::fs::read_to_string(&manifest_path).unwrap();
    let manifest = manifest.replace(axiom_persist::FORMAT_VERSION, FORMAT_VERSION_V2);
    std::fs::write(&manifest_path, manifest).unwrap();

    let loaded = load(&dir).expect("файл v2 загружается").engine;
    assert_eq!(novice_ids(&loaded), ids, "приёмная собрана из кадров опыта");
    for id in ids {
        assert_eq!(loaded.place_of(id), Place::Receiving);
    }
}

#[test]
fn v3_keeps_node_parts() {
    use axiom_ucl::{node_answer, node_kind, InjectNodePayload};
    let cmd = |key: u64, parts: &[u64]| {
        let p = InjectNodePayload {
            kind: node_kind::AXMG,
            key,
            part_count: parts.len() as u8,
            part1: parts.first().copied().unwrap_or(0),
            part2: parts.get(1).copied().unwrap_or(0),
            ..Default::default()
        };
        UclCommand::new(OpCode::InjectNode, 100, 100, 0).with_payload(&p)
    };
    let mut engine = AxiomEngine::new();
    let a = node_answer::read(&engine.process_command(&cmd(1, &[])).reserved).0;
    let b = node_answer::read(&engine.process_command(&cmd(2, &[])).reserved).0;
    let c = node_answer::read(&engine.process_command(&cmd(3, &[1, 2])).reserved).0;

    let dir = temp_dir("parts");
    save(&engine, &dir, &WriteOptions::default()).expect("save");
    let loaded = load(&dir).expect("load").engine;
    assert_eq!(loaded.receiving().parts_of(c), &[a, b]);
}

/// Формат v3 хранит пометки сна: повтор, переживший сохранение, остаётся повтором.
#[test]
fn v3_keeps_sleep_marks() {
    use axiom_ucl::{node_answer, node_flags, node_kind, InjectNodePayload};
    let cmd = |key: u64, flags: u8| {
        let p = InjectNodePayload { kind: node_kind::AXMG, key, flags, ..Default::default() };
        UclCommand::new(OpCode::InjectNode, 100, 100, 0).with_payload(&p)
    };
    let mut engine = AxiomEngine::new();
    let seen = node_answer::read(&engine.process_command(&cmd(1, 0)).reserved).0;
    engine.process_command(&cmd(1, 0));
    let safe = node_answer::read(&engine.process_command(&cmd(2, node_flags::SAFETY)).reserved).0;
    let once = node_answer::read(&engine.process_command(&cmd(3, 0)).reserved).0;

    let dir = temp_dir("marks");
    save(&engine, &dir, &WriteOptions::default()).expect("save");
    let loaded = load(&dir).expect("load").engine;
    assert!(loaded.receiving().is_confirmed(seen));
    assert!(loaded.receiving().is_confirmed(safe));
    assert!(!loaded.receiving().is_confirmed(once));
}
