// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2024-2026 Chernov Denys
//
// AXMONE: ловушки приёмной. Спека: docs/specs/spec-receiving.md.
// Паспорт: crates/axiom-runtime/src/receiving/PASSPORT.md.
//
// Ловушки выключены (`#[ignore]`) и красные, пока приёмной нет.
// Запуск: cargo test -p axiom-runtime --test receiving_traps -- --ignored

use axiom_config::AnchorSet;
use axiom_runtime::{AxiomEngine, Place};
use axiom_ucl::{OpCode, UclCommand};
use std::collections::{BTreeMap, HashSet};
use std::path::Path;

const SUTRA_ID: u16 = 100;

/// Тот же прогон, что в one_token_tests: 20 разных входов по 50 раз.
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

/// Правило 2, строгая форма: сущность номера живёт только в Сутре или в приёмной;
/// в Майе, опыте и доменах — взгляды.
#[test]
#[ignore = "ловушка приёмной: красная, пока приёмной нет"]
fn entities_live_only_in_sutra_or_receiving() {
    let engine = engine_after_run();
    let mut wrong: BTreeMap<String, usize> = BTreeMap::new();
    let mut seen = HashSet::new();
    for d in engine.snapshot().domains {
        for t in &d.tokens {
            if !seen.insert(t.sutra_id) {
                continue;
            }
            let place = engine.place_of(t.sutra_id);
            if place != Place::Sutra {
                *wrong.entry(format!("{place:?}")).or_default() += 1;
            }
        }
    }
    assert!(wrong.is_empty(), "сущности вне Сутры и приёмной: {wrong:?}");
}
