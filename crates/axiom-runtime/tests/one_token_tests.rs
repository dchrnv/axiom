// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2024-2026 Chernov Denys
//
// AXMONE: одна сущность — один токен.
// Спека: docs/specs/spec-one-token.md (правила — раздел 3).
//
// Ловушки, которые можно поставить на нынешний код:
//   правило 3 — в домене не больше одного взгляда на номер (страж, сейчас зелёный);
//   правило 4 — взгляд не меняет идентичность (страж);
//   правило 5 — развёртка кадра в другой домен даёт взгляд того же номера;
//   ход, шаг 5 — номер кадра появляется только у родившегося кадра.
//   правило 2 — у номера с токеном есть место в цепочке (кроме доменных якорей).
// Правила 1 и 6 получают ловушки вместе с дверью `InjectNode` и очисткой Майи.

use axiom_config::AnchorSet;
use axiom_runtime::{AxiomEngine, SourceKind};
use axiom_ucl::{OpCode, UclCommand, UnfoldFramePayload};
use std::collections::{HashMap, HashSet};
use std::path::Path;

const EXPERIENCE_ID: u16 = 109;
const LOGIC_ID: u16 = 106;
const SUTRA_ID: u16 = 100;
const FRAME_ANCHOR_FLAG: u16 = axiom_core::TOKEN_FLAG_FRAME_ANCHOR;

/// Движок с якорями и живым прогоном: 20 разных входов, каждый по 50 раз,
/// между порциями по 5 тиков. Этого хватает, чтобы в опыте родились кадры.
fn engine_after_run() -> AxiomEngine {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../config");
    let mut engine = AxiomEngine::new();
    engine.inject_anchor_tokens(&AnchorSet::load(&dir).expect("якоря из config/"));
    let tick = UclCommand::new(OpCode::TickForward, 0, 100, 0);
    for _ in 0..50 {
        for s in 0..20u32 {
            let mut cmd = UclCommand::new(OpCode::InjectToken, SUTRA_ID as u32, 100, 0);
            cmd.payload[0] = (SUTRA_ID & 0xff) as u8;
            cmd.payload[1] = (SUTRA_ID >> 8) as u8;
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

fn tokens_of(engine: &AxiomEngine, domain_id: u16) -> Vec<axiom_core::Token> {
    engine
        .snapshot()
        .domains
        .into_iter()
        .find(|d| d.domain_id == domain_id)
        .map(|d| d.tokens)
        .unwrap_or_default()
}

#[test]
fn one_view_per_number_in_every_domain() {
    let engine = engine_after_run();
    for d in engine.snapshot().domains {
        let mut seen = HashSet::new();
        for t in &d.tokens {
            assert!(seen.insert(t.sutra_id), "домен {}: номер {} дважды", d.domain_id, t.sutra_id);
        }
    }
}

#[test]
fn views_keep_the_identity_of_the_entity() {
    let engine = engine_after_run();
    let mut identity: HashMap<u32, (u16, u64, u16, u16)> = HashMap::new();
    for d in engine.snapshot().domains {
        for t in &d.tokens {
            let id = (t.type_flags, t.lineage_hash, t.origin, d.domain_id);
            match identity.get(&t.sutra_id) {
                None => {
                    identity.insert(t.sutra_id, id);
                }
                Some(first) => assert_eq!(
                    (first.0, first.1, first.2),
                    (id.0, id.1, id.2),
                    "номер {}: идентичность в домене {} не та, что в домене {}",
                    t.sutra_id,
                    id.3,
                    first.3
                ),
            }
        }
    }
}

#[test]
fn unfold_into_another_domain_keeps_the_number() {
    let mut engine = engine_after_run();
    let frame = tokens_of(&engine, EXPERIENCE_ID)
        .into_iter()
        .find(|t| t.type_flags & FRAME_ANCHOR_FLAG != 0)
        .expect("в опыте родился хотя бы один кадр");

    let payload = UnfoldFramePayload {
        frame_anchor_id: frame.sutra_id,
        target_domain_id: LOGIC_ID,
        unfold_depth: 0,
        reserved: [0; 41],
    };
    let cmd = UclCommand::new(OpCode::UnfoldFrame, LOGIC_ID as u32, 100, 0).with_payload(&payload);
    assert!(engine.process_command(&cmd).is_success(), "развёртка прошла");
    assert!(engine.process_command(&cmd).is_success(), "повторная развёртка не ошибка");

    let in_logic: Vec<u32> = tokens_of(&engine, LOGIC_ID)
        .into_iter()
        .filter(|t| t.type_flags & FRAME_ANCHOR_FLAG != 0)
        .map(|t| t.sutra_id)
        .collect();
    assert_eq!(in_logic, vec![frame.sutra_id], "в логике — один взгляд того же кадра, не новый номер");
}

#[test]
fn frame_numbers_only_for_born_frames() {
    let engine = engine_after_run();
    let born: HashSet<u32> = [EXPERIENCE_ID, SUTRA_ID]
        .iter()
        .flat_map(|&d| tokens_of(&engine, d))
        .filter(|t| t.type_flags & FRAME_ANCHOR_FLAG != 0)
        .map(|t| t.sutra_id)
        .collect();
    assert!(!born.is_empty(), "кадры родились");

    let frame_rows: HashSet<u32> = engine
        .sutra_registry()
        .rows()
        .into_iter()
        .filter(|r| r.kind == SourceKind::Frame)
        .map(|r| r.id)
        .collect();
    let unborn: Vec<_> = frame_rows.difference(&born).collect();
    assert!(unborn.is_empty(), "номера у нерождённых кадров: {} из {}", unborn.len(), frame_rows.len());
}

/// Правило 2: у каждого номера с токеном есть место в цепочке Майя → опыт → Сутра.
/// Исключение — доменные якоря (точки ASHTI 101–108): решения, сущность они или
/// разметка осей домена, пока нет (спека, раздел 5). Ловушка держит, чтобы вне
/// цепочки не появилось ничего, кроме них.
#[test]
fn every_token_number_has_a_place_in_the_chain() {
    use axiom_runtime::Place;
    let engine = engine_after_run();
    let mut counts: HashMap<String, usize> = HashMap::new();
    let mut outside: Vec<(u32, u16)> = Vec::new();
    let mut seen = HashSet::new();
    for d in engine.snapshot().domains {
        for t in &d.tokens {
            if !seen.insert(t.sutra_id) {
                continue;
            }
            let place = engine.place_of(t.sutra_id);
            *counts.entry(format!("{place:?}")).or_default() += 1;
            if let Place::Elsewhere(dom) = place {
                let is_anchor = matches!(
                    engine.sutra_registry().source_of(t.sutra_id),
                    Some((SourceKind::Anchor, _))
                );
                if !is_anchor {
                    outside.push((t.sutra_id, dom));
                }
            }
        }
    }
    eprintln!("места номеров: {counts:?}");
    for (id, dom) in outside.iter().take(20) {
        eprintln!("вне цепочки: номер {id} → {:?}, домен {dom}", engine.sutra_registry().source_of(*id));
    }
    assert!(outside.is_empty(), "номеров вне цепочки: {}", outside.len());
}
