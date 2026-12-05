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
    let n = engine.inject_anchor_tokens(&real_anchors()).injected;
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
    let rows_before = engine.sutra_registry().rows();
    assert_eq!(snap.sutra_rows, rows_before);

    let mut back = AxiomEngine::restore_from(&snap);
    assert_eq!(back.sutra_registry().rows(), rows_before);
    assert_eq!(ids_by_domain(&back), ids_by_domain(&engine));

    inject_external(&mut back, LOGIC_ID, [0; 6]);
    let max_before = rows_before.iter().map(|r| r.id).max().unwrap();
    let new_ids = &ids_by_domain(&back)[&LOGIC_ID];
    assert!(
        new_ids.iter().any(|&id| id > max_before),
        "новый токен после загрузки получает новый номер, а не занятый"
    );
}

// ── КТ1 3б: кадры ────────────────────────────────────────────────────────────

const EXPERIENCE_ID: u16 = 109;

fn frame_anchor_ids(engine: &AxiomEngine, domain: u16) -> Vec<u32> {
    let idx = engine.ashti.index_of(domain).unwrap();
    engine
        .ashti
        .state(idx)
        .unwrap()
        .tokens
        .iter()
        .filter(|t| t.type_flags & axiom_core::TOKEN_FLAG_FRAME_ANCHOR != 0)
        .map(|t| t.sutra_id)
        .collect()
}

/// Сценарий из frameweaver_smoke_test: синтаксический узор в MAYA → кадр в EXPERIENCE
/// → развёртка в LOGIC. Ткач подменён снаружи — движок должен сам подключить ему
/// свой реестр.
#[test]
fn frames_get_ids_from_engine_registry_even_with_replaced_weaver() {
    use axiom_core::{Connection, FLAG_ACTIVE};
    use axiom_runtime::{FrameWeaver, FrameWeaverConfig};
    use axiom_ucl::UnfoldFramePayload;

    let mut engine = AxiomEngine::new();
    engine.frame_weaver = FrameWeaver::new(FrameWeaverConfig {
        scan_interval_ticks: 1,
        stability_threshold: 3,
        min_participants: 2,
        ..Default::default()
    });
    for (target, layer) in [(20u32, 1u16), (30, 2)] {
        let mut c = Connection::new(10, target, MAYA_ID, 1);
        c.link_type = 0x0800 | (layer << 4);
        c.flags = FLAG_ACTIVE;
        engine.ashti.inject_connection(MAYA_ID, c).unwrap();
    }
    for _ in 0..25 {
        engine.process_command(&UclCommand::new(OpCode::TickForward, 0, 100, 0));
    }

    assert!(
        engine.frame_weaver.uses_sutra_registry(engine.sutra_registry()),
        "подменённый ткач переподключён к реестру движка"
    );
    let anchors = frame_anchor_ids(&engine, EXPERIENCE_ID);
    assert!(!anchors.is_empty(), "кадр кристаллизовался");
    for &id in &anchors {
        assert!(
            matches!(engine.sutra_registry().source_of(id), Some((SourceKind::Frame, _))),
            "кадр {id} в EXPERIENCE не из реестра"
        );
    }

    // развёртка: в LOGIC — взгляд того же кадра, номер тот же
    // (одна сущность — один токен, docs/specs/spec-one-token.md, правило 5)
    for p in [10u32, 20, 30] {
        if engine.ashti.find_token_by_sutra_id(EXPERIENCE_ID, p).is_none() {
            engine
                .ashti
                .inject_token(EXPERIENCE_ID, axiom_core::Token::new(p, EXPERIENCE_ID, [0; 3], 0))
                .ok();
        }
    }
    let unfold = UnfoldFramePayload {
        frame_anchor_id: anchors[0],
        target_domain_id: LOGIC_ID,
        unfold_depth: 1,
        reserved: [0; 41],
    };
    let cmd = UclCommand::new(OpCode::UnfoldFrame, 0, 10, 0).with_payload(&unfold);
    assert!(engine.process_command(&cmd).is_success());
    let copies = frame_anchor_ids(&engine, LOGIC_ID);
    assert_eq!(copies.len(), 1);
    assert_eq!(copies[0], anchors[0], "взгляд в другом домене — номер той же сущности");
    assert!(matches!(
        engine.sutra_registry().source_of(copies[0]),
        Some((SourceKind::Frame, _))
    ));
}

/// Связи ролей 0x08xx в MAYA.
fn role_links(engine: &AxiomEngine) -> Vec<axiom_core::Connection> {
    engine
        .snapshot()
        .domains
        .iter()
        .find(|d| d.domain_id == MAYA_ID)
        .map(|d| d.connections.iter().filter(|c| c.link_type & 0xFF00 == 0x0800).copied().collect())
        .unwrap_or_default()
}

#[test]
fn role_link_targets_come_from_registry_as_role_points() {
    let mut engine = AxiomEngine::new();
    // маршрутизация SUTRA → ASHTI → MAYA идёт через process_and_observe
    for i in 0..12u32 {
        let mut cmd = UclCommand::new(OpCode::InjectToken, SUTRA_ID as u32, 100, 0);
        cmd.payload[0] = (SUTRA_ID & 0xff) as u8;
        cmd.payload[1] = (SUTRA_ID >> 8) as u8;
        cmd.payload[4..8].copy_from_slice(&(40.0 + i as f32 * 7.0).to_le_bytes());
        engine.process_and_observe(&cmd);
    }
    let links = role_links(&engine);
    assert!(!links.is_empty(), "маршрутизация дала связи ролей в MAYA");

    let mut points = std::collections::HashSet::new();
    for c in &links {
        match engine.sutra_registry().source_of(c.target_id) {
            Some((SourceKind::RolePoint, key)) => {
                let domain = (key >> 48) as u16;
                assert!((101..=108).contains(&domain), "точка роли в ASHTI, а не в {domain}");
                points.insert(key);
            }
            other => panic!("конец связи {} не точка роли: {other:?}", c.target_id),
        }
        assert!(
            matches!(engine.sutra_registry().source_of(c.source_id), Some((SourceKind::External, _))),
            "начало связи — номер входного токена"
        );
    }

    // одна точка — один номер: строк RolePoint ровно столько, сколько разных точек
    let role_rows = engine
        .sutra_registry()
        .rows()
        .into_iter()
        .filter(|r| r.kind == SourceKind::RolePoint)
        .count();
    assert_eq!(role_rows, points.len(), "у одной точки не два номера");
    eprintln!("12 входов → {} связей ролей, {} разных точек", links.len(), points.len());
}
