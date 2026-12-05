// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2024-2026 Chernov Denys
//
// AXMONE: ловушки сна по правилам docs/design.md, раздел 7.
// Спека: docs/specs/spec-sleep.md.

use axiom_config::AnchorSet;
use axiom_runtime::{AxiomEngine, DreamPhaseState, Place};
use axiom_ucl::{node_answer, node_flags, node_kind, InjectNodePayload, OpCode, UclCommand};
use std::path::Path;

const SUTRA_ID: u16 = 100;

fn node_flags_cmd(key: u64, flags: u8) -> UclCommand {
    let payload = InjectNodePayload { kind: node_kind::AXMG, key, weight: 1, flags, ..Default::default() };
    UclCommand::new(OpCode::InjectNode, SUTRA_ID as u32, 100, 0).with_payload(&payload)
}

fn node(key: u64) -> UclCommand {
    node_flags_cmd(key, 0)
}

fn tick(engine: &mut AxiomEngine) {
    engine.process_command(&UclCommand::new(OpCode::TickForward, 0, 100, 0));
}

/// Движок с якорями и `n` узлами, каждый пришёл дважды (подтверждены для сна).
fn engine_with_repeated(n: u64) -> AxiomEngine {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../config");
    let mut engine = AxiomEngine::new();
    engine.inject_anchor_tokens(&AnchorSet::load(&dir).expect("якоря из config/"));
    for _ in 0..2 {
        for k in 1..=n {
            engine.process_command(&node(k));
        }
    }
    engine
}

/// Тикать, пока состояние не станет `want` (не больше `limit` тиков).
fn tick_until(engine: &mut AxiomEngine, want: DreamPhaseState, limit: u32) -> u32 {
    for i in 0..limit {
        if engine.sleep_state() == want {
            return i;
        }
        tick(engine);
    }
    panic!("за {limit} тиков не дошли до {want:?}, сейчас {:?}", engine.sleep_state());
}

/// Перенос идёт шагами; после сна — отдых k × время сна; без причины — пробуждение от скуки.
#[test]
fn sleep_takes_steps_and_rest_lasts_k_times() {
    let mut engine = engine_with_repeated(40);
    engine.tick_schedule.sleep_transfer_batch = 8;
    engine.end_session();
    tick_until(&mut engine, DreamPhaseState::Resting, 200);
    let t = engine.last_sleep_transfer().expect("перенос был");
    assert_eq!((t.moved, t.released, t.refused, t.interrupted), (40, 0, 0, false));
    assert!(engine.last_sleep_ticks() >= 5, "40 сущностей по 8 — не меньше 5 тиков сна");
    let rest = tick_until(&mut engine, DreamPhaseState::Waking, 1000) as u64;
    assert_eq!(rest, 2 * engine.last_sleep_ticks(), "отдых — k × время сна, k = 2");
    tick(&mut engine);
    assert_eq!(engine.sleep_state(), DreamPhaseState::Wake);
    assert_eq!(engine.dream_phase_stats.interrupted_dreams, 0, "пробуждение от скуки — не прерванный сон");
}

/// Вход снаружи во время отдыха — внешняя причина проснуться; вход принят.
#[test]
fn input_during_rest_wakes() {
    let mut engine = engine_with_repeated(3);
    engine.end_session();
    tick_until(&mut engine, DreamPhaseState::Resting, 200);
    let r = engine.process_command(&node(500));
    assert_eq!(r.error_code, 0);
    assert_eq!(node_answer::read(&r.reserved).1, node_answer::NEW);
    assert_eq!(engine.sleep_state(), DreamPhaseState::Waking);
    let id = node_answer::read(&r.reserved).0;
    assert_eq!(engine.place_of(id), Place::Receiving);
}

/// Во сне внешний поток не пишется: обычный вход — «сплю», номер не выдан;
/// «безопасность» — сторож будит, перенос прерывается, недоперенесённое остаётся.
#[test]
fn input_during_sleep_is_refused_unless_safety() {
    let mut engine = engine_with_repeated(40);
    engine.tick_schedule.sleep_transfer_batch = 4;
    engine.end_session();
    let before = engine.receiving().len();
    for _ in 0..200 {
        tick(&mut engine);
        if engine.sleep_state() == DreamPhaseState::Dreaming && engine.receiving().len() < before {
            break;
        }
    }
    assert_eq!(engine.sleep_state(), DreamPhaseState::Dreaming, "перенос идёт");
    let numbers = engine.receiving().registry().len();
    let r = engine.process_command(&node(600));
    assert_eq!(r.error_code, 1007, "сплю");
    assert_eq!(engine.receiving().registry().len(), numbers, "номер не выдан");

    let left = engine.receiving().len();
    let r = engine.process_command(&node_flags_cmd(601, node_flags::SAFETY));
    assert_eq!(r.error_code, 0, "безопасность принята");
    assert_eq!(engine.sleep_state(), DreamPhaseState::Waking, "сторож разбудил");
    let t = engine.last_sleep_transfer().expect("частичный перенос записан");
    assert!(t.interrupted);
    assert_eq!(engine.receiving().len(), left + 1, "недоперенесённое осталось, вход добавился");
    assert_eq!(engine.dream_phase_stats.interrupted_dreams, 1);
}

/// Запас приёмной (90 % и выше) — сон при первом простое, не дожидаясь планировщика.
#[test]
fn reserve_sleeps_at_first_idle() {
    let mut engine = AxiomEngine::new();
    engine.set_receiving_capacity(10);
    for k in 1..=9 {
        engine.process_command(&node(k));
    }
    tick(&mut engine);
    assert_eq!(engine.sleep_state(), DreamPhaseState::Wake, "тик с входом — не простой");
    let r = engine.process_command(&node(10));
    assert_eq!(r.error_code, 1005, "запас: отказ входом не считается");
    tick(&mut engine);
    assert_eq!(engine.sleep_state(), DreamPhaseState::FallingAsleep, "первый тик без входа — сон");
}

/// Дверь отмечает вход: под сплошной подачей ядро не считает себя в простое и не
/// засыпает по расписанию планировщика.
#[test]
fn steady_door_intake_keeps_awake() {
    let mut engine = AxiomEngine::new();
    for t in 0..5_000u64 {
        let r = engine.process_command(&node(1 + t % 50));
        assert_eq!(r.error_code, 0);
        tick(&mut engine);
    }
    assert_eq!(engine.dream_phase_stats.total_sleeps, 0);
    assert_eq!(engine.sleep_state(), DreamPhaseState::Wake);
}

/// Конец сессии — сон, отдых и пробуждение обычным порядком.
#[test]
fn session_end_sleeps_rests_and_wakes() {
    let mut engine = engine_with_repeated(5);
    engine.end_session();
    assert_eq!(engine.sleep_state(), DreamPhaseState::FallingAsleep);
    tick_until(&mut engine, DreamPhaseState::Resting, 200);
    assert!(engine.receiving().is_empty(), "подтверждённое перенесено");
    tick_until(&mut engine, DreamPhaseState::Wake, 1000);
}

/// Выключение — сон до конца, без отдыха.
#[test]
fn shutdown_sleeps_to_the_end() {
    let mut engine = engine_with_repeated(20);
    engine.process_command(&node(99)); // разовое
    let t = engine.sleep_before_shutdown(1000).expect("сон уложился");
    assert_eq!((t.moved, t.released, t.interrupted), (20, 1, false));
    assert!(engine.receiving().is_empty());
    assert_ne!(engine.sleep_state(), DreamPhaseState::Dreaming);
}
