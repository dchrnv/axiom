// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2024-2026 Chernov Denys
//
// AXMONE КТ1, шаг 3: движок берёт номера у реестра Сутры.
// Спека: docs/specs/spec-kt1-identity.md. Паспорт реестра: src/sutra_registry/PASSPORT.md.

use axiom_config::AnchorSet;
use axiom_runtime::{AxiomEngine, SourceKind};
use axiom_ucl::{OpCode, UclCommand};
use std::collections::HashMap;
use std::path::Path;

const SUTRA_ID: u16 = 100;
const LOGIC_ID: u16 = 106;
const MAYA_ID: u16 = 110;

fn real_anchors() -> AnchorSet {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../config");
    AnchorSet::load(&dir).expect("якоря из config/ читаются")
}

fn engine_with_anchors() -> AxiomEngine {
    let mut engine = AxiomEngine::new();
    let n = engine.inject_anchor_tokens(&real_anchors());
    assert!(n > 0, "в config/ есть якоря");
    engine
}

/// Внешний токен; `reserved` — шесть байт резерва команды.
fn inject_external(engine: &mut AxiomEngine, domain_id: u16, reserved: [u8; 6]) {
    let mut cmd = UclCommand::new(OpCode::InjectToken, domain_id as u32, 100, 0);
    cmd.payload[0] = (domain_id & 0xff) as u8;
    cmd.payload[1] = (domain_id >> 8) as u8;
    cmd.payload[4..8].copy_from_slice(&50.0f32.to_le_bytes());
    cmd.payload[40..46].copy_from_slice(&reserved);
    assert!(engine.process_command(&cmd).is_success());
}

/// sutra_id всех токенов по доменам, в порядке хранения.
fn ids_by_domain(engine: &AxiomEngine) -> HashMap<u16, Vec<u32>> {
    engine
        .snapshot()
        .domains
        .iter()
        .map(|d| (d.domain_id, d.tokens.iter().map(|t| t.sutra_id).collect()))
        .collect()
}

#[test]
fn anchor_ids_come_from_registry_and_repeat_between_runs() {
    let a = engine_with_anchors();
    let b = engine_with_anchors();
    assert_eq!(ids_by_domain(&a), ids_by_domain(&b), "тот же конфиг — те же номера");

    for (domain, ids) in ids_by_domain(&a) {
        for id in ids {
            let source = a.sutra_registry().source_of(id);
            assert!(
                matches!(source, Some((SourceKind::Anchor, _))),
                "домен {domain}: номер {id} не выдан реестром как якорь ({source:?})"
            );
        }
    }
}

#[test]
fn subsystem_anchor_has_one_id_in_maya_sutra_and_gravity() {
    let engine = engine_with_anchors();
    let ids = ids_by_domain(&engine);
    assert!(!engine.subsystem_gravity_rules.is_empty(), "в config/ есть якоря правил гравитации");
    for rule in &engine.subsystem_gravity_rules {
        let id = rule.anchor_sutra_id;
        assert!(ids[&MAYA_ID].contains(&id), "правило {id}: нет токена в MAYA");
    }
    // Копии якорей подсистем в SUTRA (mass 80, temperature 15) носят тот же номер, что в MAYA.
    // Не все копии туда попадают: ёмкость SUTRA — 100 токенов, а слоевых якорей 71
    // и якорей подсистем 59 (замечено вне задачи, записано в журнал).
    let snap = engine.snapshot();
    let sutra = snap.find_domain(SUTRA_ID).unwrap();
    let copies: Vec<u32> = sutra
        .tokens
        .iter()
        .filter(|t| t.mass == 80 && t.temperature == 15)
        .map(|t| t.sutra_id)
        .collect();
    assert!(!copies.is_empty());
    for id in copies {
        assert!(ids[&MAYA_ID].contains(&id), "копия {id} в SUTRA: в MAYA другой номер");
    }
}

#[test]
fn reserved_bytes_are_not_read_as_sutra_id() {
    let mut engine = AxiomEngine::new();
    inject_external(&mut engine, LOGIC_ID, [0xEF, 0xBE, 0xAD, 0xDE, 0, 0]);
    let id = ids_by_domain(&engine)[&LOGIC_ID][0];
    assert_ne!(id, 0xDEAD_BEEF, "номер из резерва больше не принимается");
    assert!(matches!(
        engine.sutra_registry().source_of(id),
        Some((SourceKind::External, _))
    ));
}

#[test]
fn snapshot_round_trip_keeps_registry_and_never_reuses_ids() {
    let mut engine = engine_with_anchors();
    inject_external(&mut engine, LOGIC_ID, [0; 6]);
    let snap = engine.snapshot();
    let rows_before: Vec<_> = engine.sutra_registry().rows().collect();
    assert_eq!(snap.sutra_rows, rows_before);

    let mut back = AxiomEngine::restore_from(&snap);
    assert_eq!(back.sutra_registry().rows().collect::<Vec<_>>(), rows_before);
    assert_eq!(ids_by_domain(&back), ids_by_domain(&engine));

    inject_external(&mut back, LOGIC_ID, [0; 6]);
    let max_before = rows_before.iter().map(|r| r.id).max().unwrap();
    let new_ids = &ids_by_domain(&back)[&LOGIC_ID];
    assert!(
        new_ids.iter().any(|&id| id > max_before),
        "новый токен после загрузки получает новый номер, а не занятый"
    );
}
