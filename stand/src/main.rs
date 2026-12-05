// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2024-2026 Chernov Denys
//
// Стенд Аксиома — точка входа. Паспорт: stand/PASSPORT.md.
//
//   cargo run -p axiom-stand -- check   связь с LM Studio, список моделей
//   cargo run -p axiom-stand -- c       прогон C: модель отдельно
//   cargo run --release -p axiom-stand -- a <файлы…> [--slow] [--per-tick N] [--idle N]
//                                       прогон A: Аксиом на сырых корпусах
//   cargo run --release -p axiom-stand -- b <файлы…> [--slow] [--per-tick N] [--idle N]
//                                       прогон B: то же, что A, энкодер — axmg
//   cargo run --release -p axiom-stand -- acc <файлы…> [--axmg] [--slow] [--per-tick N] [--idle N]
//                                       накопление: корпуса подряд в одно ядро
//   cargo run --release -p axiom-stand -- d <вопросы.yaml> <файлы…> [--no-model] [--per-tick N] [--idle N]
//                                       прогон D: модель с подсказкой из памяти (axmg и Сутра)

use axiom_stand::*;
use std::io::Write;

fn main() {
    let cmd = std::env::args().nth(1).unwrap_or_default();
    let result = match cmd.as_str() {
        "check" => check(),
        "c" | "C" => run_c(),
        "a" | "A" => run_a(false),
        "b" | "B" => run_a(true),
        "acc" | "ACC" => run_acc(),
        "d" | "D" => run_d(),
        "e" | "E" => Err(format!(
            "прогон {} ещё не собран. Готовы: a (сырые корпуса, сито), b (сырые корпуса, axmg), acc (накопление), c (модель отдельно), d (модель с подсказкой из памяти).",
            cmd.to_uppercase()
        )),
        _ => Err("команды: check — связь с моделью; a <файлы…> — прогон A (сито); b <файлы…> — прогон B (axmg); acc <файлы…> [--axmg] — накопление; c — прогон C (модель отдельно); d <вопросы.yaml> <файлы…> [--no-model] — прогон D".into()),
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

fn parse_a_args() -> Result<(axiom_stand::run_a::RunAConfig, Vec<std::path::PathBuf>, bool), String> {
    use axiom_stand::run_a::*;
    let args: Vec<String> = std::env::args().skip(2).collect();
    let mut cfg = RunAConfig::default();
    let mut files = Vec::new();
    let mut axmg = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--slow" => cfg.slow_path = true,
            "--axmg" => axmg = true,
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
        return Err("укажи файлы корпусов".into());
    }
    Ok((cfg, files, axmg))
}

fn stamp_now() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    utc_stamp(secs)
}

fn write_report(suffix: &str, report: &str, stamp: &str) -> Result<(), String> {
    let dir = repo_root().join("stand/reports");
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let path = dir.join(format!("{}-{suffix}.md", stamp.replace([' ', ':'], "-")));
    std::fs::write(&path, report).map_err(|e| format!("{}: {e}", path.display()))?;
    println!("Отчёт: {}", path.display());
    Ok(())
}

fn run_acc() -> Result<(), String> {
    use axiom_stand::accumulate::*;
    use axiom_stand::encoder::Encoder;
    let (cfg, files, axmg) = parse_a_args()?;
    let mut corpora = Vec::new();
    for f in &files {
        let bytes = std::fs::read(f).map_err(|e| format!("{}: {e}", f.display()))?;
        let name = f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        corpora.push((name, bytes));
    }
    let enc = if axmg { Encoder::axmg() } else { Encoder::sieve() };
    println!("Накопление: {} корпусов в одно ядро, энкодер — {} …", corpora.len(), enc.name());
    let port = axiom_port::Port::new(&repo_root().join("config"))?.with_slow_path(cfg.slow_path);
    let r = run_accumulate(port, &corpora, &cfg, enc);
    for t in &r.steps {
        println!(
            "  {}: различных {}, знакомы по прежним {} (составных {}), собраны из частей прежних {}, прежних составных в деле {}, кадров {} (общая точка с другим корпусом {}), Сутра {} — {:.1} с",
            t.name,
            t.distinct,
            t.known_before,
            t.known_before_composite,
            t.parts_from_earlier,
            t.earlier_reused,
            t.frames_born,
            t.frames_shared_point,
            t.sutra_after_sleep,
            t.secs
        );
    }
    let stamp = stamp_now();
    let suffix = format!("ACC{}{}", if axmg { "-axmg" } else { "" }, if cfg.slow_path { "-slow" } else { "" });
    write_report(&suffix, &render_accumulate(&format!("{stamp} UTC"), &cfg, &r), &stamp)
}

fn run_a(axmg_flag: bool) -> Result<(), String> {
    use axiom_stand::encoder::Encoder;
    use axiom_stand::run_a::*;
    let (cfg, files, axmg_arg) = parse_a_args()?;
    let axmg = axmg_flag || axmg_arg;
    let root = repo_root();
    let mut results = Vec::new();
    for f in &files {
        let bytes = std::fs::read(f).map_err(|e| format!("{}: {e}", f.display()))?;
        let name = f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        print!("  {name} ({} байт) … ", bytes.len());
        let _ = std::io::stdout().flush();
        let port = axiom_port::Port::new(&root.join("config"))?.with_slow_path(cfg.slow_path);
        let enc = if axmg { Encoder::axmg() } else { Encoder::sieve() };
        let r = run_corpus(port, &name, &bytes, &cfg, enc);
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
    let stamp = stamp_now();
    let suffix = format!("{}{}", if axmg { "B" } else { "A" }, if cfg.slow_path { "-slow" } else { "" });
    write_report(&suffix, &render_report_a(&format!("{stamp} UTC"), &cfg, &results), &stamp)
}

fn run_d() -> Result<(), String> {
    use axiom_stand::run_d::*;
    let mut args: Vec<String> = std::env::args().skip(2).collect();
    let no_model = args.iter().any(|a| a == "--no-model");
    args.retain(|a| a != "--no-model");
    if args.is_empty() {
        return Err("d <вопросы.yaml> <файлы…> [--no-model]".into());
    }
    let pack_arg = args.remove(0);
    let root = repo_root();
    let pack_path = if std::path::Path::new(&pack_arg).exists() { pack_arg.clone().into() } else { root.join(&pack_arg) };
    let pack = load_pack(&pack_path)?;
    let cfg = config()?;
    // остальные флаги — как у a / b
    let mut a_cfg = axiom_stand::run_a::RunAConfig::default();
    let mut files = Vec::new();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--idle" => {
                i += 1;
                a_cfg.idle_ticks = args.get(i).and_then(|v| v.parse().ok()).ok_or("--idle N")?;
            }
            "--per-tick" => {
                i += 1;
                a_cfg.nodes_per_tick = args.get(i).and_then(|v| v.parse().ok()).ok_or("--per-tick N")?;
            }
            f => files.push(std::path::PathBuf::from(f)),
        }
        i += 1;
    }
    if files.is_empty() {
        return Err("укажи файлы корпусов".into());
    }
    let llm = if no_model { None } else { Some(Llm::connect(&cfg.llm)?) };
    let mut corpora = Vec::new();
    for f in &files {
        let bytes = std::fs::read(f).map_err(|e| format!("{}: {e}", f.display()))?;
        let name = f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        corpora.push((name, bytes));
    }
    println!("Прогон D: заливка {} корпусов через axmg …", corpora.len());
    let started = std::time::Instant::now();
    let port = axiom_port::Port::new(&root.join("config"))?;
    let (_port, mem, budget) = load(port, &corpora, &a_cfg);
    let load_secs = started.elapsed().as_secs_f64();
    let sutra_links: usize = mem.sutra.wholes.values().map(|w| w.len()).sum();
    println!(
        "Память: {:.0} с; в Сутре ключей axmg {}, связей {}. Вопросы ({}):",
        load_secs,
        mem.sutra.in_sutra.len(),
        sutra_links,
        if llm.is_some() { "✓/✗ по путям" } else { "+ — ответ в подсказке, по путям" }
    );
    let qs = ask_all(&mem, &pack, &cfg, llm.as_ref())?;
    let stamp = stamp_now();
    let info = DInfo {
        date: format!("{stamp} UTC"),
        model: llm.as_ref().map(|l| l.model.clone()),
        pack_path: &pack_arg,
        corpora: corpora.iter().map(|(n, _)| n.clone()).collect(),
        budget,
        sutra_keys: mem.sutra.in_sutra.len(),
        sutra_links,
        load_secs,
        cfg: &cfg.d,
    };
    let report = render(&info, &qs);
    println!("\n{}", report.split("## Вопросы").next().unwrap_or(""));
    write_report(if no_model { "D-hints" } else { "D" }, &report, &stamp)
}
