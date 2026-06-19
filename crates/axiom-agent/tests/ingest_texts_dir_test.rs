// Интеграционный тест: прогон всех текстов из corpora/texts/ автоматически.
//
// Новый файл в директории — автоматически попадает в тест без изменения кода.
//
// Запуск: cargo test -p axiom-agent --test ingest_texts_dir_test -- --nocapture --ignored

use axiom_agent::ingester::FileIngester;
use axiom_config::AnchorSet;
use axiom_runtime::{AxiomEngine, DreamScheduler, DreamSchedulerConfig, FatigueWeights};
use axiom_ucl::{OpCode, UclCommand};
use std::path::{Path, PathBuf};
use std::sync::Arc;

const TEXTS_DIR: &str = "../../corpora/texts";
const ROUNDS: usize = 20;
const TICKS_PER_ROUND: usize = 10;
const IDLE_TICKS: usize = 100;

fn collect_texts(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else { return vec![] };
    let mut paths: Vec<PathBuf> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            matches!(
                p.extension().and_then(|e| e.to_str()),
                Some("md") | Some("txt")
            )
        })
        .collect();
    paths.sort();
    paths
}

#[test]
#[ignore]
fn test_ingest_all_texts_in_dir() {
    let texts_dir = Path::new(TEXTS_DIR);
    if !texts_dir.exists() {
        eprintln!("skip: {} not found", TEXTS_DIR);
        return;
    }

    let files = collect_texts(texts_dir);
    if files.is_empty() {
        eprintln!("skip: no .md/.txt files in {}", TEXTS_DIR);
        return;
    }

    println!("\n=== TEXTS DIR: {} файлов ===", files.len());
    for f in &files {
        println!("  {}", f.file_name().unwrap_or_default().to_string_lossy());
    }

    let config_path = Path::new("../../config");
    let anchor_set = Arc::new(AnchorSet::load_or_empty(config_path));
    let ingester = FileIngester::with_anchors(Arc::clone(&anchor_set));
    let tick_cmd = UclCommand::new(OpCode::TickForward, 0, 100, 0);

    for file_path in &files {
        let name = file_path.file_name().unwrap_or_default().to_string_lossy();
        println!("\n{}", "=".repeat(60));
        println!("  {name}");
        println!("{}", "=".repeat(60));

        let (commands, info) = match ingester.load_md(file_path) {
            Ok(r) => r,
            Err(e) => {
                eprintln!("  skip: load failed — {e}");
                continue;
            }
        };

        println!("  чанков: {}, UCL команд: {}, C1 биграмм: {}",
            info.chunks_total, commands.len(), info.c1_seeds_total);

        // dry-run: детекция подсистем
        if let Ok(report) = ingester.dry_run_md(file_path) {
            let mut subs: Vec<_> = report.subsystems.iter().collect();
            subs.sort_by(|a, b| b.1.cmp(a.1));
            let top: Vec<String> = subs.iter().take(3)
                .map(|(s, n)| format!("{s}={n}"))
                .collect();
            println!("  top subsystems: {}", top.join(", "));
        }

        // Движок с быстрым DREAM для кристаллизации
        let mut engine = AxiomEngine::new();
        engine.dream_scheduler = DreamScheduler::new(
            DreamSchedulerConfig {
                min_wake_ticks: 0,
                idle_threshold: 10,
                fatigue_threshold: 200,
            },
            FatigueWeights::default(),
        );

        println!("  {:>6} {:>8} {:>10} {:>10} {:>8}",
            "round", "traces", "frames_exp", "reactiv", "matched");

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

            if round == 1 || round == ROUNDS / 2 || round == ROUNDS {
                println!("  {:>6} {:>8} {:>10} {:>10} {:>8}",
                    round,
                    engine.trace_count(),
                    engine.frame_weaver.stats.frames_in_experience,
                    engine.frame_weaver.stats.frame_reactivations,
                    engine.last_matched(),
                );
            }
        }

        // Idle-пауза → DREAM
        for _ in 0..IDLE_TICKS {
            engine.process_command(&tick_cmd);
        }

        println!("  --- финал ---");
        println!("  traces:      {}", engine.trace_count());
        println!("  frames_exp:  {}", engine.frame_weaver.stats.frames_in_experience);
        println!("  reactivations: {}", engine.frame_weaver.stats.frame_reactivations);
        println!("  crystallized: {}", engine.frame_weaver.stats.crystallizations_approved);
        println!("  DREAM-циклов: {}", engine.dream_phase_stats.total_sleeps);
        println!("  matched:     {}", engine.last_matched());

        assert!(engine.trace_count() > 0, "traces должны быть для {name}");
    }

    println!("\n=== ИТОГ: {} файлов обработано ===", files.len());
}
