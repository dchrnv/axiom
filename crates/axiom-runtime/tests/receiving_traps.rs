// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2024-2026 Chernov Denys
//
// AXMONE: ловушки приёмной. Спека: docs/specs/spec-receiving.md.
// Паспорт: crates/axiom-runtime/src/receiving/PASSPORT.md.
//
// Вход извне — узлы через дверь приёмной (`InjectNode`). Прогон через старый
// `InjectToken` (номер по событию, сущность в Майе) правилам не подчиняется:
// `InjectToken` остаётся для внутренних нужд.

use axiom_config::AnchorSet;
use axiom_runtime::{AxiomEngine, Fatigue, MemoryBudget, Place};
use axiom_ucl::{node_answer, node_kind, InjectNodePayload, OpCode, UclCommand};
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

/// Выключить сон: перенос в Сутру не мешает проверкам приёмной между снами.
fn without_sleep(engine: &mut AxiomEngine) {
    use axiom_runtime::over_domain::{DreamScheduler, DreamSchedulerConfig, FatigueWeights};
    engine.dream_scheduler = DreamScheduler::new(
        DreamSchedulerConfig { min_wake_ticks: u32::MAX, idle_threshold: u32::MAX, fatigue_threshold: 255 },
        FatigueWeights::default(),
    );
}

/// Узел с ключом `key` через дверь приёмной.
fn node(key: u64) -> UclCommand {
    let payload = InjectNodePayload {
        kind: node_kind::AXMG,
        key,
        weight: 1,
        position: [(key as i16).wrapping_mul(900), (key as i16).wrapping_mul(-700), 0],
        flags: axiom_ucl::node_flags::HAS_POSITION,
        ..Default::default()
    };
    UclCommand::new(OpCode::InjectNode, SUTRA_ID as u32, 100, 0).with_payload(&payload)
}

/// Тот же прогон, но вход — узлы через приёмную: 20 разных узлов по 50 раз.
/// Возвращает движок и ответы двери (номер, признак) по порядку.
fn engine_after_node_run() -> (AxiomEngine, Vec<(u32, u8)>) {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../config");
    let mut engine = AxiomEngine::new();
    engine.inject_anchor_tokens(&AnchorSet::load(&dir).expect("якоря из config/"));
    let tick = UclCommand::new(OpCode::TickForward, 0, 100, 0);
    let mut answers = Vec::new();
    for _ in 0..50 {
        for k in 1..=20u64 {
            let r = engine.process_and_observe(&node(k));
            answers.push(node_answer::read(&r.ucl_result.reserved));
        }
        for _ in 0..5 {
            engine.process_command(&tick);
        }
    }
    (engine, answers)
}

/// Правило 1: тот же узел — тот же номер и «уже был»; 20 разных узлов по 50 раз — 20 номеров.
#[test]
fn same_node_same_number() {
    let (engine, answers) = engine_after_node_run();
    let numbers: HashSet<u32> = answers.iter().map(|a| a.0).collect();
    assert_eq!(numbers.len(), 20, "20 разных узлов — 20 номеров");
    let new = answers.iter().filter(|a| a.1 == node_answer::NEW).count();
    let known = answers.iter().filter(|a| a.1 == node_answer::KNOWN).count();
    assert_eq!((new, known), (20, 980));
    for id in numbers {
        assert_eq!(engine.place_of(id), Place::Receiving, "сущность узла — в приёмной");
    }
}

/// Правило 2 на прогоне через дверь: вне Сутры и приёмной сущностей нет.
#[test]
fn node_run_keeps_entities_in_sutra_or_receiving() {
    let (engine, _) = engine_after_node_run();
    let mut wrong: BTreeMap<String, usize> = BTreeMap::new();
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut seen = HashSet::new();
    for d in engine.snapshot().domains {
        for t in &d.tokens {
            if !seen.insert(t.sutra_id) {
                continue;
            }
            let place = engine.place_of(t.sutra_id);
            *counts.entry(format!("{place:?}")).or_default() += 1;
            if place != Place::Sutra && place != Place::Receiving {
                *wrong.entry(format!("{place:?}")).or_default() += 1;
            }
        }
    }
    eprintln!("места номеров (вход через дверь): {counts:?}; в приёмной {}", engine.receiving().len());
    assert!(wrong.is_empty(), "сущности вне Сутры и приёмной: {wrong:?}");
}

/// Снаружи нельзя назваться внутренним видом (якорь, кадр и т. п.).
#[test]
fn internal_kinds_are_refused_from_outside() {
    let mut engine = AxiomEngine::new();
    let mut cmd = node(7);
    cmd.payload[0] = 4; // не входит в node_kind
    let r = engine.process_command(&cmd);
    assert_ne!(r.error_code, 0, "чужой вид — отказ");
    assert_eq!(engine.receiving().len(), 0);
}

/// Правило 6: перенос сном в Сутру сохраняет номер и отпускает сущность из приёмной.
#[test]
fn sleep_transfer_keeps_number_and_releases_the_entity() {
    use axiom_runtime::DreamPhaseState;
    use axiom_ucl::InjectFrameAnchorPayload;
    let mut engine = engine_after_run();
    let entity = *engine.receiving().novices().first().expect("после прогона в приёмной есть кадры");
    let id = entity.sutra_id;
    assert_eq!(engine.place_of(id), Place::Receiving);

    let payload = InjectFrameAnchorPayload {
        lineage_hash: entity.lineage_hash,
        proposed_sutra_id: id,
        target_domain_id: SUTRA_ID,
        type_flags: entity.type_flags | axiom_core::TOKEN_FLAG_PROMOTED_FROM_EXPERIENCE,
        position: entity.position,
        state: axiom_core::STATE_ACTIVE,
        mass: entity.mass,
        temperature: entity.temperature,
        valence: 0,
        reserved: [0; 22],
    };
    let cmd = UclCommand::new(OpCode::InjectToken, SUTRA_ID as u32, 200, axiom_ucl::flags::FRAME_ANCHOR)
        .with_payload(&payload);
    engine.dream_phase_state = DreamPhaseState::Dreaming;
    engine.process_command(&cmd);
    engine.dream_phase_state = DreamPhaseState::Wake;

    assert!(!engine.receiving().holds(id), "перенесённое приёмная отпускает");
    assert_eq!(engine.place_of(id), Place::Sutra, "сущность — в Сутре, номер тот же");
}

/// Снимок и восстановление сохраняют приёмную.
#[test]
fn snapshot_keeps_the_receiving() {
    let engine = engine_after_run();
    let ids: Vec<u32> = engine.receiving().novices().iter().map(|t| t.sutra_id).collect();
    assert!(!ids.is_empty());
    let restored = AxiomEngine::restore_from(&engine.snapshot());
    let back: Vec<u32> = restored.receiving().novices().iter().map(|t| t.sutra_id).collect();
    assert_eq!(back, ids);
    for id in ids {
        assert_eq!(restored.place_of(id), Place::Receiving);
    }
}

/// Узел с частями (ключи частей — уже пришедшие узлы того же вида), без подсказки позиции.
fn node_with_parts(key: u64, parts: &[u64], flags: u8) -> UclCommand {
    let payload = InjectNodePayload {
        kind: node_kind::AXMG,
        key,
        weight: 1,
        part_count: parts.len() as u8,
        part1: parts.first().copied().unwrap_or(0),
        part2: parts.get(1).copied().unwrap_or(0),
        flags,
        ..Default::default()
    };
    UclCommand::new(OpCode::InjectNode, SUTRA_ID as u32, 100, 0).with_payload(&payload)
}

fn answer(engine: &mut AxiomEngine, cmd: &UclCommand) -> u32 {
    node_answer::read(&engine.process_command(cmd).reserved).0
}

fn part_links(engine: &AxiomEngine, node: u32) -> Vec<(u32, u16)> {
    part_links_in(engine, 110, node)
}

fn part_links_in(engine: &AxiomEngine, domain: u16, node: u32) -> Vec<(u32, u16)> {
    let mut links: Vec<(u32, u16)> = engine
        .snapshot()
        .domains
        .iter()
        .find(|d| d.domain_id == domain)
        .map(|d| {
            d.connections
                .iter()
                .filter(|c| c.target_id == node && (c.link_type >> 8) == 0x06)
                .map(|c| (c.source_id, c.link_type))
                .collect()
        })
        .unwrap_or_default();
    links.sort();
    links
}

/// Состав узла: части записаны у сущности в приёмной, на экране Майи — связи
/// «часть → узел»; узел ставится между частями; повтор связей не множит.
#[test]
fn node_parts_are_recorded_and_linked() {
    let mut engine = AxiomEngine::new();
    let a = answer(&mut engine, &node(1));
    let b = answer(&mut engine, &node(2));
    let c = answer(&mut engine, &node_with_parts(3, &[1, 2], 0));
    assert_eq!(engine.receiving().parts_of(c), &[a, b]);
    assert_eq!(part_links(&engine, c), vec![(a, 0x0600), (b, 0x0601)]);

    let pa = engine.receiving().entity(a).unwrap().position;
    let pb = engine.receiving().entity(b).unwrap().position;
    let pc = engine.receiving().entity(c).unwrap().position;
    for k in 0..3 {
        assert_eq!(pc[k] as i32, (pa[k] as i32 + pb[k] as i32) / 2, "узел — между частями");
    }

    // Повтор узла не множит связи и состав.
    answer(&mut engine, &node_with_parts(3, &[1, 2], 0));
    assert_eq!(part_links(&engine, c).len(), 2);
    assert_eq!(engine.receiving().parts_of(c).len(), 2);

    // Продолжение списка частей: тот же ключ, ещё одна часть; неизвестная часть пропускается.
    let d = answer(&mut engine, &node(4));
    answer(&mut engine, &node_with_parts(3, &[4, 999], axiom_ucl::node_flags::CONTINUATION));
    assert_eq!(engine.receiving().parts_of(c), &[a, b, d]);

    // Снимок сохраняет состав.
    let restored = AxiomEngine::restore_from(&engine.snapshot());
    assert_eq!(restored.receiving().parts_of(c), &[a, b, d]);
}

/// Очистка Майи (шаг 6): уснувшие взгляды отпускаются раз в N тиков, сущности
/// приёмной остаются; знакомый узел после очистки получает тот же номер и новый взгляд.
#[test]
fn maya_cleanup_releases_unattended_views_not_entities() {
    let (mut engine, answers) = engine_after_node_run();
    let ids: HashSet<u32> = answers.iter().map(|a| a.0).collect();
    let in_receiving_before = engine.receiving().len();
    let maya_views = |e: &AxiomEngine| -> usize {
        e.snapshot()
            .domains
            .iter()
            .find(|d| d.domain_id == 110)
            .map(|d| {
                d.tokens
                    .iter()
                    .filter(|t| ids.contains(&t.sutra_id))
                    .count()
            })
            .unwrap_or(0)
    };
    let before = maya_views(&engine);
    without_sleep(&mut engine); // сон перенёс бы сущности в Сутру — здесь проверяется только очистка
    let tick = UclCommand::new(OpCode::TickForward, 0, 100, 0);
    for _ in 0..5000 {
        engine.process_command(&tick);
    }
    let after = maya_views(&engine);
    let (_, total) = engine.maya_released();
    eprintln!(
        "взгляды узлов в Майе: до {before}, после 5000 тиков {after}; отпущено всего {total}"
    );
    assert!(total > 0, "очистка что-то отпустила");
    assert!(after < before, "уснувшие взгляды узлов отпущены");
    assert!(
        engine.receiving().len() >= in_receiving_before,
        "сущности приёмной очистка не трогает"
    );
    for &id in &ids {
        assert_eq!(engine.place_of(id), Place::Receiving);
    }

    // Знакомый узел пришёл снова: тот же номер, «уже был», взгляд в Майе снова есть.
    let r = engine.process_command(&node(1));
    let (id, flag) = node_answer::read(&r.reserved);
    assert!(ids.contains(&id));
    assert_eq!(flag, node_answer::KNOWN);
    let maya = engine
        .snapshot()
        .domains
        .into_iter()
        .find(|d| d.domain_id == 110)
        .unwrap();
    assert_eq!(
        maya.tokens.iter().filter(|t| t.sutra_id == id).count(),
        1,
        "один взгляд на номер"
    );
}

/// Узел с пометкой «безопасность».
fn safety_node(key: u64) -> UclCommand {
    let mut cmd = node(key);
    cmd.payload[3] |= axiom_ucl::node_flags::SAFETY; // байт флагов (spec-port §5)
    cmd
}

/// Усталость (spec-receiving §6): режим растёт с заполнением, запас последних 10 % —
/// только под «безопасность», отказ — до выдачи номера, знакомое проходит всегда.
#[test]
fn tired_receiving_keeps_the_last_tenth_for_safety() {
    use axiom_ucl::fatigue;
    let mut engine = AxiomEngine::new();
    engine.set_receiving_capacity(10);
    let mut modes = Vec::new();
    for k in 1..=9u64 {
        let r = engine.process_command(&node(k));
        assert_eq!(r.error_code, 0, "узел {k} принят");
        modes.push(node_answer::fatigue(&r.reserved));
    }
    use fatigue::*;
    assert_eq!(modes, vec![RESTED, RESTED, RESTED, RESTED, RESTED, TIRED, TIRED, SLEEPY, RESERVE]);
    assert_eq!(engine.receiving_fatigue(), Fatigue::Reserve);

    let numbers = engine.receiving().registry().len();
    let r = engine.process_command(&node(10));
    assert_eq!(r.error_code, 1005, "обычное новое в запасе — «устал»");
    assert_eq!(node_answer::fatigue(&r.reserved), RESERVE, "отказ сообщает режим");
    assert_eq!(engine.receiving().registry().len(), numbers, "номер не выдан");

    let r = engine.process_command(&node(3));
    assert_eq!((r.error_code, node_answer::read(&r.reserved).1), (0, node_answer::KNOWN), "знакомое проходит");

    let r = engine.process_command(&safety_node(10));
    assert_eq!((r.error_code, node_answer::read(&r.reserved).1), (0, node_answer::NEW), "безопасность — в запас");
    let r = engine.process_command(&safety_node(11));
    assert_eq!(r.error_code, 1006, "полная приёмная не берёт и безопасность");
    assert_eq!(engine.receiving().len(), 10);
}

/// В запасе приёмной фоновые процессы нового не берут: ткач не рождает кадры.
/// Без запрета 20 000 тиков после прогона через `InjectToken` растят приёмную
/// 40 → 80 (после прогона через дверь кадры не растут и без запрета). Вход
/// знакомого узла каждый тик держит движок бодрым: в запасе сон начался бы при
/// первом простое и разгрузил бы приёмную.
#[test]
fn background_takes_nothing_new_in_reserve() {
    let mut engine = engine_after_run();
    without_sleep(&mut engine);
    engine.process_command(&node(1)); // знакомый узел для входа каждый тик
    let before = engine.receiving().len();
    engine.set_receiving_capacity(before + 1); // заполнение выше 90 %
    assert_eq!(engine.receiving_fatigue(), Fatigue::Reserve);
    let tick = UclCommand::new(OpCode::TickForward, 0, 100, 0);
    for _ in 0..20_000 {
        engine.process_and_observe(&node(1));
        engine.process_command(&tick);
    }
    assert_eq!(engine.receiving().len(), before, "в запасе приёмная не растёт");
}

/// Пределы железа (spec-receiving §7): давление памяти считается в усталость по
/// худшему из двух; исчерпанный бюджет — отказ всем новым, знакомое проходит.
#[test]
fn memory_pressure_tires_the_door() {
    const GIB: u64 = 1024 * 1024 * 1024;
    let mut engine = AxiomEngine::new();
    engine.set_memory_budget(Some(MemoryBudget::fixed(10 * GIB, 4 * GIB)));
    assert_eq!(engine.process_command(&node(1)).error_code, 0);

    engine.report_available_memory(6 * GIB + GIB / 4); // съедено ~94 % бюджета
    assert_eq!(engine.receiving_fatigue(), Fatigue::Reserve);
    let r = engine.process_command(&node(2));
    assert_eq!(r.error_code, 1005, "обычное новое — «устал»");
    assert_eq!(node_answer::fatigue(&r.reserved), axiom_ucl::fatigue::RESERVE);
    assert_eq!(engine.process_command(&safety_node(2)).error_code, 0, "безопасность — в запас");

    engine.report_available_memory(5 * GIB); // бюджет исчерпан
    assert_eq!(engine.process_command(&safety_node(3)).error_code, 1006);
    assert_eq!(engine.process_command(&node(1)).error_code, 0, "знакомое проходит");

    engine.report_available_memory(10 * GIB); // память освободилась
    assert_eq!(engine.receiving_fatigue(), Fatigue::Rested);
    assert_eq!(engine.process_command(&node(3)).error_code, 0);
}

/// Тикать в простое, пока сон не перенесёт приёмную (не больше `limit` тиков).
fn sleep_until_transfer(engine: &mut AxiomEngine, limit: u32) -> axiom_runtime::SleepTransfer {
    let tick = UclCommand::new(OpCode::TickForward, 0, 100, 0);
    for _ in 0..limit {
        engine.process_command(&tick);
        if let Some(t) = engine.last_sleep_transfer() {
            if engine.dream_phase_state == axiom_runtime::DreamPhaseState::Wake {
                return t;
            }
        }
    }
    panic!("за {limit} тиков простоя сон не перенёс приёмную");
}

/// Перенос сном (spec-receiving §8, решение 2026-12-05): узнанное повторно,
/// «безопасность» и кадры — в Сутру с тем же номером; разовое отпускается вместе
/// со взглядами, номер остаётся; вернувшееся разовое — уже повтор.
#[test]
fn sleep_moves_repeated_and_frames_releases_one_offs() {
    let (mut engine, answers) = engine_after_node_run();
    let repeated: HashSet<u32> = answers.iter().map(|a| a.0).collect();
    let one_offs: Vec<u32> = (101..=103u64).map(|k| answer(&mut engine, &node(k))).collect();
    let safety = answer(&mut engine, &safety_node(201));
    let before = engine.receiving().len();

    let t = sleep_until_transfer(&mut engine, 5000);
    assert_eq!((t.moved as usize, t.released, t.refused), (before - 3, 3, 0));
    assert_eq!(t.cycle_commands_failed, 0, "ответы ядра во сне не теряются: отказов нет");
    assert!(engine.receiving().is_empty(), "после сна приёмная пуста");
    for &id in &repeated {
        assert_eq!(engine.place_of(id), Place::Sutra, "повторённый узел {id} — в Сутре");
    }
    assert_eq!(engine.place_of(safety), Place::Sutra, "безопасность — в Сутре");
    for &id in &one_offs {
        assert_eq!(engine.place_of(id), Place::Nowhere, "разовое {id} отпущено вместе со взглядами");
    }

    // Правило 2 и одна сущность — один токен в Сутре.
    let snap = engine.snapshot();
    let mut in_sutra = HashSet::new();
    for d in &snap.domains {
        for tok in &d.tokens {
            let place = engine.place_of(tok.sutra_id);
            assert!(place == Place::Sutra || place == Place::Receiving, "номер {} вне цепочки: {place:?}", tok.sutra_id);
            if d.domain_id == SUTRA_ID {
                assert!(in_sutra.insert(tok.sutra_id), "в Сутре два токена номера {}", tok.sutra_id);
            }
        }
    }

    // Вернувшееся разовое: тот же номер, «уже был», и это уже повтор.
    let r = engine.process_command(&node(101));
    assert_eq!(node_answer::read(&r.reserved), (one_offs[0], node_answer::KNOWN));
    assert_eq!(engine.place_of(one_offs[0]), Place::Receiving);
    assert!(engine.receiving().is_confirmed(one_offs[0]), "вернулось — подтверждено к следующему сну");
}

/// Состав после сна — связями в Сутре: часть → узел (0x06), если часть тоже в Сутре.
#[test]
fn sleep_turns_node_parts_into_sutra_links() {
    let mut engine = AxiomEngine::new();
    for _ in 0..2 {
        answer(&mut engine, &node(1));
        answer(&mut engine, &node(2));
        answer(&mut engine, &node_with_parts(3, &[1, 2], 0));
    }
    let (a, b, ab) = (answer(&mut engine, &node(1)), answer(&mut engine, &node(2)), answer(&mut engine, &node(3)));
    let t = sleep_until_transfer(&mut engine, 5000);
    assert_eq!(t.moved, 3);
    let mut want = vec![(a, 0x0600), (b, 0x0601)];
    want.sort();
    assert_eq!(part_links_in(&engine, SUTRA_ID, ab), want);
}

/// Снимок хранит пометки сна: повтор, пережив сохранение, остаётся повтором.
#[test]
fn snapshot_keeps_sleep_marks() {
    let mut engine = AxiomEngine::new();
    let id = answer(&mut engine, &node(5));
    answer(&mut engine, &node(5));
    let once = answer(&mut engine, &node(6));
    let restored = AxiomEngine::restore_from(&engine.snapshot());
    assert!(restored.receiving().is_confirmed(id));
    assert!(!restored.receiving().is_confirmed(once));
}

/// Связи ролей кадра (опыт → участники) переживают сверку раз в 200 тиков:
/// участники живут в приёмной и взглядах Майи, не в опыте.
#[test]
fn frame_role_links_survive_reconcile() {
    use axiom_runtime::SourceKind;
    let mut engine = AxiomEngine::new();
    for k in [1u64, 2, 3, 1, 2, 3, 4, 1, 2].iter().cycle().take(300) {
        engine.process_and_observe(&node(*k));
        engine.process_command(&UclCommand::new(OpCode::TickForward, 0, 100, 0));
    }
    for _ in 0..450 {
        engine.process_command(&UclCommand::new(OpCode::TickForward, 0, 100, 0));
    }
    assert!(engine.tick_count > 600, "прошло несколько сверок");
    let frames: Vec<u32> = engine
        .receiving()
        .registry()
        .rows()
        .into_iter()
        .filter(|r| r.kind == SourceKind::Frame)
        .map(|r| r.id)
        .collect();
    assert!(!frames.is_empty(), "кадры родились");
    let snap = engine.snapshot();
    let exp = snap.domains.iter().find(|d| d.domain_id == 109).unwrap();
    let sutra = snap.domains.iter().find(|d| d.domain_id == 100).unwrap();
    for f in &frames {
        let targets: HashSet<u32> =
            exp.connections.iter().chain(&sutra.connections).filter(|c| c.source_id == *f).map(|c| c.target_id).collect();
        // Участники кадра: сущность-голова и точки ролей (домен + позиция).
        assert!(targets.len() >= 2, "кадр {f}: участников {}", targets.len());
    }
}
