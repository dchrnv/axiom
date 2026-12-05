// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2024-2026 Chernov Denys
//
// AXMONE, ремонт Сутры: Сутра вмещает свои якоря.
// Спека: docs/specs/spec-sutra-capacity.md.
//
// Ловушки:
//   1. после старта в Сутре все якоря, которые туда направлены, — отказов нет;
//   2. два старта на одном конфиге дают одинаковую Сутру и одинаковые номера;
//   3. переполнение — громкий отказ в отчёте загрузки, а не тишина.

use axiom_config::{Anchor, AnchorLayer, AnchorSet};
use axiom_runtime::AxiomEngine;
use std::path::Path;

const SUTRA_ID: u16 = 100;

fn real_anchors() -> AnchorSet {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../config");
    AnchorSet::load(&dir).expect("якоря из config/ читаются")
}

/// Сколько якорей конфиг направляет в Сутру: слоевые + семена подсистем.
fn anchors_for_sutra(set: &AnchorSet) -> usize {
    let layers: usize = set.layers.iter().map(|l| l.len()).sum();
    let seeds: usize = set.subsystems.values().map(|v| v.len()).sum();
    // Доменные якоря: сущность в Сутре, в домене — взгляд (docs/design.md, раздел 3).
    let domains: usize = set.domains.iter().map(|d| d.len()).sum();
    layers + seeds + domains
}

/// Сутра как набор (номер, место, масса, состояние) в порядке хранения
/// плюс строки реестра — всё, что должно совпасть между запусками.
fn sutra_picture(engine: &AxiomEngine) -> (Vec<(u32, [i16; 3], u8, u8)>, String) {
    let snap = engine.snapshot();
    let sutra = snap
        .domains
        .iter()
        .find(|d| d.domain_id == SUTRA_ID)
        .expect("домен Сутры есть");
    let tokens = sutra
        .tokens
        .iter()
        .map(|t| (t.sutra_id, t.position, t.mass, t.state))
        .collect();
    (tokens, format!("{:?}", snap.sutra_rows))
}

fn anchor(id: String, position: [i16; 3]) -> Anchor {
    Anchor {
        id: id.clone(),
        word: id,
        aliases: vec![],
        tags: vec![],
        position,
        shell: [0; 8],
        description: String::new(),
        layer: AnchorLayer::L1,
    }
}

#[test]
fn all_anchors_for_sutra_fit_after_start() {
    let set = real_anchors();
    let expected = anchors_for_sutra(&set);
    assert!(expected > 100, "в config/ больше ста якорей для Сутры — ловушка имеет смысл");

    let mut engine = AxiomEngine::new();
    let report = engine.inject_anchor_tokens(&set);

    assert!(report.refused.is_empty(), "отказы при старте: {:?}", report.refused);
    assert_eq!(engine.token_count(SUTRA_ID), expected, "в Сутре все её якоря");
}

#[test]
fn two_starts_give_the_same_sutra() {
    let mut first = AxiomEngine::new();
    first.inject_anchor_tokens(&real_anchors());
    let mut second = AxiomEngine::new();
    second.inject_anchor_tokens(&real_anchors());

    let (tokens_a, rows_a) = sutra_picture(&first);
    let (tokens_b, rows_b) = sutra_picture(&second);
    assert_eq!(tokens_a, tokens_b, "состав и порядок Сутры одинаковы");
    assert_eq!(rows_a, rows_b, "номера реестра одинаковы");
}

#[test]
fn sutra_overflow_is_reported_loudly() {
    let mut engine = AxiomEngine::new();
    let capacity = engine.sutra_capacity();

    let mut set = AnchorSet::empty();
    let layer: Vec<Anchor> = (0..capacity + 5)
        .map(|i| anchor(format!("overflow-{i}"), [(i % 30000) as i16, (i / 30000) as i16, 0]))
        .collect();
    set.layers[0] = layer;

    let report = engine.inject_anchor_tokens(&set);

    assert_eq!(report.injected, capacity, "вошло ровно столько, сколько мест");
    assert_eq!(report.refused.len(), 5, "пять отказов названы, а не потеряны");
    assert!(report.refused.iter().all(|r| r.domain_id == SUTRA_ID), "отказы — в Сутре");
    assert_eq!(engine.token_count(SUTRA_ID), capacity, "Сутра полна, лишнего не пущено");
}
