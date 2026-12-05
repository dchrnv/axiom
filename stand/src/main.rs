// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2024-2026 Chernov Denys
//
// Стенд Аксиома — точка входа. Паспорт: stand/PASSPORT.md.
//
//   cargo run -p axiom-stand -- check   связь с LM Studio, список моделей
//   cargo run -p axiom-stand -- c       прогон C: модель отдельно

use axiom_stand::*;
use std::io::Write;

fn main() {
    let cmd = std::env::args().nth(1).unwrap_or_default();
    let result = match cmd.as_str() {
        "check" => check(),
        "c" | "C" => run_c(),
        "a" | "A" | "b" | "B" | "d" | "D" | "e" | "E" => Err(format!(
            "прогон {} ещё не собран. Готов: c (модель отдельно).",
            cmd.to_uppercase()
        )),
        _ => Err("команды: check — связь с моделью; c — прогон C (модель отдельно)".into()),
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
