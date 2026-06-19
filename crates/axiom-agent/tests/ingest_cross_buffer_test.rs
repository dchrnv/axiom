// Эксперимент: Гита на буфере, заполненном стихами (без сброса).
//
// Вопрос: общие биграммы переиспользуются или Гита вытесняет стихи?
// Метрика узнавания: last_matched() во время раундов Гиты.
// Метрика вытеснения: скорость роста traces у Гиты vs у стихов.
//
// Запуск: cargo test -p axiom-agent --test ingest_cross_buffer_test -- --nocapture --ignored

use axiom_agent::ingester::FileIngester;
use axiom_config::AnchorSet;
use axiom_runtime::{AxiomEngine, DreamScheduler, DreamSchedulerConfig, FatigueWeights};
use axiom_ucl::{OpCode, UclCommand};
use std::path::Path;
use std::sync::Arc;

const POETRY_PATH: &str = "../../corpora/texts/Стихи_2025.md";
const GITA_PATH: &str = "../../corpora/texts/Бхагавад_гита.md";

// Стихи: 50 раундов — достаточно для заполнения буфера, не слишком долго
const POETRY_ROUNDS: usize = 50;
// Гита: 10 раундов — достаточно чтобы увидеть динамику
const GITA_ROUNDS: usize = 10;
const TICKS_PER_ROUND: usize = 20;

#[test]
#[ignore]
fn test_gita_on_poetry_buffer() {
    let poetry_path = Path::new(POETRY_PATH);
    let gita_path = Path::new(GITA_PATH);

    if !poetry_path.exists() {
        eprintln!("skip: {} not found", POETRY_PATH);
        return;
    }
    if !gita_path.exists() {
        eprintln!("skip: {} not found", GITA_PATH);
        return;
    }

    let config_path = Path::new("../../config");
    let anchor_set = Arc::new(AnchorSet::load_or_empty(config_path));
    let ingester = FileIngester::with_anchors(Arc::clone(&anchor_set));
    let mut engine = AxiomEngine::new();
    let tick_cmd = UclCommand::new(OpCode::TickForward, 0, 100, 0);

    // ── Фаза 1: заполняем буфер стихами ──────────────────────────────────────

    let (poetry_cmds, poetry_info) = ingester.load_md(poetry_path).unwrap();

    println!("\n=== ФАЗА 1: стихи ({POETRY_ROUNDS} раундов) ===");
    println!("  чанков: {}, UCL команд: {}, C1 биграмм: {}",
        poetry_info.chunks_total, poetry_cmds.len(), poetry_info.c1_seeds_total);

    for round in 1..=POETRY_ROUNDS {
        for cmd in &poetry_cmds {
            if cmd.opcode == axiom_ucl::OpCode::InjectToken as u16 {
                engine.process_and_observe(cmd);
            } else {
                engine.process_command(cmd);
            }
        }
        for _ in 0..TICKS_PER_ROUND {
            engine.process_command(&tick_cmd);
        }
        if round == 1 || round == 10 || round == POETRY_ROUNDS {
            println!("  [round {:>3}] traces={} frames={} matched={}",
                round, engine.trace_count(), engine.frame_weaver.composition_store.len(), engine.last_matched());
        }
    }

    let traces_after_poetry = engine.trace_count();
    let frames_after_poetry = engine.frame_weaver.composition_store.len();
    println!("\n  После стихов: traces={traces_after_poetry}, frames={frames_after_poetry}");

    // ── Фаза 2: инжектируем Гиту БЕЗ сброса ────────────────────────────────

    let (gita_cmds, gita_info) = ingester.load_md(gita_path).unwrap();

    println!("\n=== ФАЗА 2: Гита на буфере стихов ({GITA_ROUNDS} раундов, без сброса) ===");
    println!("  чанков: {}, UCL команд: {}, C1 биграмм: {}",
        gita_info.chunks_total, gita_cmds.len(), gita_info.c1_seeds_total);
    println!("{:>6} {:>8} {:>8} {:>8} {:>8} {:>10}",
        "round", "traces", "Δtraces", "frames", "matched", "matched/cmd");

    let mut prev_traces = traces_after_poetry;
    let gita_inject_count = gita_cmds.iter()
        .filter(|c| c.opcode == axiom_ucl::OpCode::InjectToken as u16)
        .count();

    for round in 1..=GITA_ROUNDS {
        for cmd in &gita_cmds {
            if cmd.opcode == axiom_ucl::OpCode::InjectToken as u16 {
                engine.process_and_observe(cmd);
            } else {
                engine.process_command(cmd);
            }
        }
        for _ in 0..TICKS_PER_ROUND {
            engine.process_command(&tick_cmd);
        }

        let traces = engine.trace_count();
        let frames = engine.frame_weaver.composition_store.len();
        let matched = engine.last_matched();
        let delta = traces as isize - prev_traces as isize;
        let match_rate = if gita_inject_count > 0 {
            format!("{:.3}", matched as f64 / gita_inject_count as f64)
        } else {
            "n/a".to_string()
        };

        println!("{:>6} {:>8} {:>+8} {:>8} {:>8} {:>10}",
            round, traces, delta, frames, matched, match_rate);
        prev_traces = traces;
    }

    // ── Итог ─────────────────────────────────────────────────────────────────

    println!("\n=== ИТОГ ===");
    println!("  traces после стихов:  {traces_after_poetry}");
    println!("  traces после Гиты:    {}", engine.trace_count());
    println!("  frames после стихов:  {frames_after_poetry}");
    println!("  frames после Гиты:    {}", engine.frame_weaver.composition_store.len());
    println!("  Δtraces (Гита):       {}", engine.trace_count() as isize - traces_after_poetry as isize);

    println!("\n  Интерпретация:");
    let delta_gita = engine.trace_count() as isize - traces_after_poetry as isize;
    if delta_gita < 50 {
        println!("  → Гита вписалась в существующий буфер (переиспользование биграмм)");
    } else {
        println!("  → Гита добавила новые паттерны (расширение / вытеснение)");
    }

    assert!(engine.trace_count() > 0, "traces должны быть после обеих фаз");
}

// Диагностика FrameWeaver: запускаем с быстрым DREAM (idle_threshold=10).
// Цель: выяснить, пойдут ли frames при достаточном количестве DREAM-циклов.
// Три фазы: инъекция → idle-пауза (DREAM срабатывает) → проверка frames.
//
// Запуск: cargo test -p axiom-agent --test ingest_cross_buffer_test -- --nocapture --ignored
#[test]
#[ignore]
fn test_frameweaver_dream_diagnostic() {
    let poetry_path = Path::new(POETRY_PATH);
    if !poetry_path.exists() {
        eprintln!("skip: {} not found", POETRY_PATH);
        return;
    }

    let config_path = Path::new("../../config");
    let anchor_set = Arc::new(AnchorSet::load_or_empty(config_path));
    let ingester = FileIngester::with_anchors(Arc::clone(&anchor_set));
    let tick_cmd = UclCommand::new(OpCode::TickForward, 0, 100, 0);

    let mut engine = AxiomEngine::new();
    // Заменяем DreamScheduler: idle_threshold=10, min_wake_ticks=0 → DREAM срабатывает быстро
    engine.dream_scheduler = DreamScheduler::new(
        DreamSchedulerConfig {
            min_wake_ticks: 0,
            idle_threshold: 10,
            fatigue_threshold: 200,
        },
        FatigueWeights::default(),
    );

    let (poetry_cmds, poetry_info) = ingester.load_md(poetry_path).unwrap();
    println!("\n=== DREAM DIAGNOSTIC: стихи ===");
    println!("  чанков: {}, C1 биграмм: {}", poetry_info.chunks_total, poetry_info.c1_seeds_total);

    // Фаза 1: инъекция стихов (50 раундов × 5 тиков)
    println!("\n--- Фаза 1: инъекция (50 раундов × 5 тиков) ---");
    for round in 1..=50usize {
        for cmd in &poetry_cmds {
            if cmd.opcode == axiom_ucl::OpCode::InjectToken as u16 {
                engine.process_and_observe(cmd);
            } else {
                engine.process_command(cmd);
            }
        }
        for _ in 0..5usize {
            engine.process_command(&tick_cmd);
        }
        if round == 1 || round == 10 || round == 50 {
            println!("  [round {:>2}] traces={} frames_exp={} candidates={} dreams={}",
                round,
                engine.trace_count(),
                engine.frame_weaver.stats.frames_in_experience,
                engine.frame_weaver.candidates_count(),
                engine.dream_phase_stats.total_sleeps,
            );
        }
    }

    let traces_after_inject = engine.trace_count();
    let frames_after_inject = engine.frame_weaver.stats.frames_in_experience;
    let candidates_after_inject = engine.frame_weaver.candidates_count();
    println!("\n  После инъекции: traces={traces_after_inject}, frames_exp={frames_after_inject}, candidates={candidates_after_inject}");

    // Фаза 2: idle-пауза — 500 тиков без инъекций → DREAM должен сработать (idle_threshold=10)
    println!("\n--- Фаза 2: idle 500 тиков (DREAM phase) ---");
    println!("{:>6} {:>8} {:>10} {:>10} {:>8} {:>8}",
        "tick", "traces", "frames_exp", "candidates", "dreams", "phase");

    for i in 1..=500u64 {
        engine.process_command(&tick_cmd);
        if i % 50 == 0 {
            let phase = format!("{:?}", engine.dream_phase_state);
            println!("{:>6} {:>8} {:>10} {:>10} {:>8} {:>8}",
                i,
                engine.trace_count(),
                engine.frame_weaver.stats.frames_in_experience,
                engine.frame_weaver.candidates_count(),
                engine.dream_phase_stats.total_sleeps,
                phase,
            );
        }
    }

    // Итог
    println!("\n=== ИТОГ DREAM DIAGNOSTIC ===");
    println!("  traces:            {} → {}", traces_after_inject, engine.trace_count());
    println!("  frames_exp:        {} → {}", frames_after_inject, engine.frame_weaver.stats.frames_in_experience);
    println!("  reactivations:     {}", engine.frame_weaver.stats.frame_reactivations);
    println!("  candidates:        {} → {}", candidates_after_inject, engine.frame_weaver.candidates_count());
    println!("  DREAM-циклов:     {}", engine.dream_phase_stats.total_sleeps);
    println!("  dream_ticks:      {}", engine.dream_phase_stats.total_dream_ticks);
    println!("  crystallized:     {}", engine.frame_weaver.stats.crystallizations_approved);
    println!("  vetoed:           {}", engine.frame_weaver.stats.crystallizations_vetoed);
    println!("  frames_in_sutra:  {}", engine.frame_weaver.stats.frames_in_sutra);

    println!("\n  Интерпретация:");
    let frames_exp_final = engine.frame_weaver.stats.frames_in_experience;
    let dreams = engine.dream_phase_stats.total_sleeps;
    let approved = engine.frame_weaver.stats.crystallizations_approved;
    let reactivations = engine.frame_weaver.stats.frame_reactivations;
    if dreams == 0 {
        println!("  → DREAM не сработал — проблема в DreamScheduler или конфиге");
    } else if approved == 0 {
        println!("  → DREAM сработал ({dreams}x), но кристаллизаций нет — кандидаты не достигают порога");
    } else if frames_exp_final == 0 && approved > 0 {
        println!("  → BROKEN WIRING: crystallizations_approved={approved} но frames_exp=0");
        println!("     InjectFrameAnchor команды генерируются но провалы при исполнении (capacity? guardian?)");
        println!("     Нужно: проверить EXPERIENCE domain raw capacity vs trace_count источник");
    } else if frames_exp_final > 0 && reactivations > 0 {
        println!("  → Кристаллизация работает! frames_exp={frames_exp_final}, reactivations={reactivations}");
    } else {
        println!("  → DREAM={dreams}x, approved={approved}, frames_exp={frames_exp_final}, reactiv={reactivations}");
    }

    assert!(engine.dream_phase_stats.total_sleeps > 0, "DREAM должен сработать при idle_threshold=10 и 500 idle тиках");
}
