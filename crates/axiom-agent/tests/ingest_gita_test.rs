// Тест: инжектировать Бхагавад-гиту через FileIngester, наблюдать начальную динамику.
//
// Запуск: cargo test -p axiom-agent --test ingest_gita_test -- --nocapture --ignored
//
// Параметры урезаны vs poetry_test: 10 раундов (vs 200), 5 тиков (vs 20).
// Цель: dry-run детекция + начальное накопление traces без многочасового прогона.

use axiom_agent::ingester::FileIngester;
use axiom_config::AnchorSet;
use axiom_runtime::AxiomEngine;
use axiom_ucl::{OpCode, UclCommand};
use std::path::Path;
use std::sync::Arc;

const GITA_PATH: &str = "../../corpora/texts/Бхагавад_гита.md";
const ROUNDS: usize = 10;
const TICKS_PER_ROUND: usize = 5;

#[test]
#[ignore]
fn test_ingest_gita() {
    let gita_path = Path::new(GITA_PATH);
    if !gita_path.exists() {
        eprintln!("skip: {} not found", GITA_PATH);
        return;
    }

    let config_path = Path::new("../../config");
    let anchor_set = AnchorSet::load_or_empty(config_path);
    let crystal_count = anchor_set.crystal.len();
    let anchor_count = anchor_set.total_count();

    let ingester = FileIngester::with_anchors(Arc::new(anchor_set));
    let mut engine = AxiomEngine::new();
    let tick_cmd = UclCommand::new(OpCode::TickForward, 0, 100, 0);

    // Dry-run: детекция подсистем без инъекции
    let report = ingester.dry_run_md(gita_path).unwrap();
    println!("\n=== БХАГАВАД-ГИТА: dry-run ===");
    print!("{report}");
    println!("  якоря: {anchor_count}, crystal: {crystal_count}");

    // Загружаем команды один раз
    let (commands, info) = ingester.load_md(gita_path).unwrap();
    println!("\n=== КОМАНДЫ ===");
    println!("  чанков: {}", info.chunks_total);
    println!("  UCL команд: {}", commands.len());
    println!("  C1 биграмм: {}", info.c1_seeds_total);

    println!("\n=== ПРОГОН {} РАУНДОВ (по {} тиков) ===", ROUNDS, TICKS_PER_ROUND);
    println!("{:>6} {:>8} {:>8} {:>10} {:>10} {:>8}",
        "round", "traces", "tension", "frames_exp", "candidates", "matched");

    for round in 1..=ROUNDS {
        for cmd in &commands {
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
        let tension = engine.tension_count();
        let frames_exp = engine.frame_weaver.stats.frames_in_experience;
        let candidates = engine.frame_weaver.candidates_count();
        let matched = engine.last_matched();
        println!("{:>6} {:>8} {:>8} {:>10} {:>10} {:>8}",
            round, traces, tension, frames_exp, candidates, matched);
    }

    println!("\n=== ФИНАЛ ({} раундов, {} тиков) ===", ROUNDS, ROUNDS * TICKS_PER_ROUND);
    println!("  Experience traces:  {}", engine.trace_count());
    println!("  Frames in EXPERIENCE: {}", engine.frame_weaver.stats.frames_in_experience);
    println!("  Candidates active:  {}", engine.frame_weaver.candidates_count());
    println!("  Reactivations:      {}", engine.frame_weaver.stats.frame_reactivations);
    println!("  Last matched:       {}", engine.last_matched());
    println!("  Tick count:         {}", engine.tick_count);

    println!("\n=== ДОМИНИРУЮЩИЕ ПОДСИСТЕМЫ ===");
    let report2 = ingester.dry_run_md(gita_path).unwrap();
    let mut subs: Vec<_> = report2.subsystems.iter().collect();
    subs.sort_by(|a, b| b.1.cmp(a.1));
    for (sub, count) in &subs {
        let bar = "#".repeat((**count).min(40usize));
        println!("  {:20} {:>4} {}", sub, count, bar);
    }

    assert!(engine.trace_count() > 0, "должны быть traces после {ROUNDS} раундов");
}
