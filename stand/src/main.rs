// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2024-2026 Chernov Denys
//
// Стенд Аксиома — точка входа. Паспорт: stand/PASSPORT.md.
//
//   cargo run -p axiom-stand -- check   связь с LM Studio, список моделей
//   cargo run -p axiom-stand -- c       прогон C: модель отдельно
//   cargo run --release -p axiom-stand -- a <файлы…> [--slow] [--per-tick N] [--idle N]
//                                       прогон A: Аксиом на сырых корпусах

use axiom_stand::*;
use std::io::Write;

fn main() {
    let cmd = std::env::args().nth(1).unwrap_or_default();
    let result = match cmd.as_str() {
        "check" => check(),
        "c" | "C" => run_c(),
        "a" | "A" => run_a(),
        "b" | "B" | "d" | "D" | "e" | "E" => Err(format!(
            "прогон {} ещё не собран. Готовы: a (сырые корпуса), c (модель отдельно).",
            cmd.to_uppercase()
        )),
        _ => Err("команды: check — связь с моделью; a <файлы…> — прогон A; c — прогон C (модель отдельно)".into()),
    };
    if let Err(e) = result {
        eprintln!("\n✗ {e}");
        std::process::exit(1);
    }
}

fn config() -> Result<StandConfig, String> {
    load_config(&repo_root().join("stand/stand.yaml"))
}

fn check() -> Result<(), String> {
    let cfg = config()?;
    let llm = Llm::connect(&cfg.llm)?;
    println!("✓ LM Studio отвечает: {}", cfg.llm.base_url);
    for m in llm.models()? {
        let mark = if m == llm.model { "  ← будет использована" } else { "" };
        println!("  · {m}{mark}");
    }
    let a = llm.ask("Отвечай одним словом.", "Скажи «готов».")?;
    println!("✓ Пробный вопрос, ответ модели: {a}");
    Ok(())
}

fn run_c() -> Result<(), String> {
    let cfg = config()?;
    let root = repo_root();
    let pack = load_pack(&root.join(&cfg.questions))?;
    let llm = Llm::connect(&cfg.llm)?;
    println!(
        "Прогон C — модель отдельно · {} · {} вопросов × {} повтора",
        llm.model,
        pack.questions.len(),
        cfg.repeat
    );

    let mut results = Vec::new();
    for q in &pack.questions {
        print!("  {} … ", q.id);
        let _ = std::io::stdout().flush();
        let mut answers = Vec::new();
        let mut timings = Vec::new();
        for _ in 0..cfg.repeat.max(1) {
            let (a, t) = llm.ask_timed(&pack.system, &q.question)?;
            answers.push(a);
            timings.push(t);
        }
        let passed = score(q, &answers[0], &cfg.dont_know_markers);
        let secs: f64 = timings.iter().map(|t| t.secs).sum();
        println!("{} ({secs:.1} с)", if passed { "✓" } else { "✗" });
        results.push(Answered {
            id: q.id.clone(),
            set: q.set,
            question: q.question.clone(),
            answers,
            timings,
            passed,
        });
    }

    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let info = RunInfo {
        run: "C",
        title: "модель отдельно",
        date: format!("{} UTC", utc_stamp(secs)),
        model: llm.model.clone(),
        cfg: &cfg,
        pack_path: &cfg.questions,
        corpus: &pack.corpus,
    };
    let report = render_report(&info, &results);
    let dir = root.join(&cfg.reports_dir);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let name = format!("{}-C.md", utc_stamp(secs).replace([' ', ':'], "-"));
    let path = dir.join(&name);
    std::fs::write(&path, &report).map_err(|e| format!("{}: {e}", path.display()))?;

    println!("\n{}", report.split("## Ответ есть").next().unwrap_or(""));
    println!("Отчёт: {}", path.display());
    Ok(())
}

fn run_a() -> Result<(), String> {
    use axiom_stand::run_a::*;
    let args: Vec<String> = std::env::args().skip(2).collect();
    let mut cfg = RunAConfig::default();
    let mut files = Vec::new();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--slow" => cfg.slow_path = true,
            "--idle" => {
                i += 1;
                cfg.idle_ticks = args.get(i).and_then(|v| v.parse().ok()).ok_or("--idle N")?;
            }
            "--per-tick" => {
                i += 1;
                cfg.nodes_per_tick = args.get(i).and_then(|v| v.parse().ok()).ok_or("--per-tick N")?;
            }
            f => files.push(std::path::PathBuf::from(f)),
        }
        i += 1;
    }
    if files.is_empty() {
        return Err("прогон A: укажи файлы корпусов".into());
    }
    let root = repo_root();
    let mut results = Vec::new();
    for f in &files {
        let bytes = std::fs::read(f).map_err(|e| format!("{}: {e}", f.display()))?;
        let name = f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        print!("  {name} ({} байт) … ", bytes.len());
        let _ = std::io::stdout().flush();
        let port = axiom_port::Port::new(&root.join("config"))?.with_slow_path(cfg.slow_path);
        let r = run_corpus(port, &name, &bytes, &cfg);
        println!(
            "{:.1} с, {:.0} узлов/с, различных {}, NEW {}, снов {}",
            r.secs,
            r.nodes_per_sec(),
            r.distinct,
            r.new_total,
            r.view_end.sleeps
        );
        results.push(r);
    }
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let report = render_report_a(&format!("{} UTC", utc_stamp(secs)), &cfg, &results);
    let dir = root.join("stand/reports");
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let path = dir.join(format!("{}-A.md", utc_stamp(secs).replace([' ', ':'], "-")));
    std::fs::write(&path, &report).map_err(|e| format!("{}: {e}", path.display()))?;
    println!("Отчёт: {}", path.display());
    Ok(())
}
