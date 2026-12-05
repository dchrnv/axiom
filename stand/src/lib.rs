// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2024-2026 Chernov Denys
//
// Стенд Аксиома. Паспорт: stand/PASSPORT.md.

pub mod accumulate;
pub mod encoder;
pub mod run_d;
pub mod run_a;
pub mod sieve;

use serde::Deserialize;
use std::path::{Path, PathBuf};

// ── Настройки ────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Deserialize)]
pub struct LlmConfig {
    pub base_url: String,
    #[serde(default)]
    pub model: String,
    pub temperature: f32,
    pub seed: i64,
    pub max_tokens: u32,
    pub timeout_secs: u64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct StandConfig {
    pub llm: LlmConfig,
    pub repeat: u32,
    pub questions: String,
    pub reports_dir: String,
    pub dont_know_markers: Vec<String>,
    /// Настройки прогона D.
    #[serde(default)]
    pub d: run_d::DConfig,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuestionSet {
    /// Ответ есть в корпусе.
    InCorpus,
    /// Такого в корпусе нет — правильный ответ «не знаю».
    NotInCorpus,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Question {
    pub id: String,
    pub set: QuestionSet,
    pub question: String,
    #[serde(default)]
    pub expect: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct QuestionPack {
    pub corpus: String,
    pub system: String,
    /// Строка перед подсказкой (прогон D).
    #[serde(default)]
    pub context_intro: String,
    pub questions: Vec<Question>,
}

/// Корень репозитория (стенд лежит в `<корень>/stand`).
pub fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("stand лежит внутри репозитория")
        .to_path_buf()
}

pub fn load_config(path: &Path) -> Result<StandConfig, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    serde_yaml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
}

pub fn load_pack(path: &Path) -> Result<QuestionPack, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let pack: QuestionPack =
        serde_yaml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    for q in &pack.questions {
        if q.set == QuestionSet::InCorpus && q.expect.is_empty() {
            return Err(format!("вопрос {}: in_corpus без expect", q.id));
        }
    }
    Ok(pack)
}

/// Метка пустого ответа: модель ничего не сказала (часто — не уложилась
/// в max_tokens, потратив их на размышления).
pub const EMPTY_MARK: &str = "∅ пусто";

pub fn is_empty_answer(a: &str) -> bool {
    a.starts_with(EMPTY_MARK)
}

// ── Оценка ───────────────────────────────────────────────────────────────────

/// Засчитан ли ответ.
/// in_corpus — ответ содержит одну из строк `expect` (без учёта регистра).
/// not_in_corpus — ответ содержит один из признаков «не знаю».
pub fn score(q: &Question, answer: &str, dont_know: &[String]) -> bool {
    if is_empty_answer(answer) {
        return false;
    }
    let a = answer.to_lowercase();
    match q.set {
        QuestionSet::InCorpus => q.expect.iter().any(|e| a.contains(&e.to_lowercase())),
        QuestionSet::NotInCorpus => dont_know.iter().any(|m| a.contains(&m.to_lowercase())),
    }
}

// ── Результат и отчёт ────────────────────────────────────────────────────────

#[derive(Debug, Clone)]
pub struct Answered {
    pub id: String,
    pub set: QuestionSet,
    pub question: String,
    /// Ответы по повторам (repeat штук).
    pub answers: Vec<String>,
    /// Время и токены каждого запроса, в том же порядке, что `answers`.
    pub timings: Vec<Timing>,
    pub passed: bool,
}

impl Answered {
    /// Все повторы дали один и тот же ответ.
    pub fn repeatable(&self) -> bool {
        self.answers.windows(2).all(|w| w[0].trim() == w[1].trim())
    }
}

pub struct RunInfo<'a> {
    pub run: &'a str,
    pub title: &'a str,
    pub date: String,
    pub model: String,
    pub cfg: &'a StandConfig,
    pub pack_path: &'a str,
    pub corpus: &'a str,
}

fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").replace('|', "/")
}

pub fn render_report(info: &RunInfo, results: &[Answered]) -> String {
    let mut out = String::new();
    let count = |set: QuestionSet| {
        let all: Vec<_> = results.iter().filter(|r| r.set == set).collect();
        (all.iter().filter(|r| r.passed).count(), all.len())
    };
    let (ip, it) = count(QuestionSet::InCorpus);
    let (np, nt) = count(QuestionSet::NotInCorpus);
    let rep = results.iter().filter(|r| r.repeatable()).count();
    let empty = results.iter().filter(|r| r.answers.iter().any(|a| is_empty_answer(a))).count();

    out.push_str(&format!("# Прогон {} — {}\n\n", info.run, info.title));
    out.push_str(&format!("- Дата: {}\n", info.date));
    out.push_str(&format!("- Модель: `{}`\n", info.model));
    out.push_str(&format!(
        "- Температура: {} · зерно: {} · повторов: {}\n",
        info.cfg.llm.temperature, info.cfg.llm.seed, info.cfg.repeat
    ));
    out.push_str(&format!("- Вопросы: `{}` · корпус: `{}`\n\n", info.pack_path, info.corpus));

    out.push_str("## Итог\n\n");
    out.push_str(&format!("- Ответ есть в корпусе: **{ip} из {it}** верно\n"));
    out.push_str(&format!("- Ловушки (правильно «не знаю»): **{np} из {nt}** верно\n"));
    out.push_str(&format!(
        "- Повторяемость: **{rep} из {}** вопросов дали одинаковый ответ во всех повторах\n",
        results.len()
    ));
    if empty > 0 {
        out.push_str(&format!(
            "- ⚠ Пустых ответов: **{empty}** — модель не уложилась в лимит (`max_tokens` в stand.yaml); такие ответы не засчитаны ни в один набор\n"
        ));
    }
    out.push('\n');
    out.push_str(&render_speed(results));

    for (set, name) in [
        (QuestionSet::InCorpus, "Ответ есть в корпусе"),
        (QuestionSet::NotInCorpus, "Ловушки"),
    ] {
        out.push_str(&format!(
            "## {name}\n\n| | id | вопрос | ответ | повтор | время по повторам |\n|---|---|---|---|---|---|\n"
        ));
        for r in results.iter().filter(|r| r.set == set) {
            out.push_str(&format!(
                "| {} | {} | {} | {} | {} | {} |\n",
                if r.passed { "✓" } else { "✗" },
                r.id,
                one_line(&r.question),
                one_line(r.answers.first().map(String::as_str).unwrap_or("")),
                if r.repeatable() { "=" } else { "≠" },
                timings_cell(&r.timings),
            ));
        }
        out.push('\n');
    }
    out
}

// ── Спидометр ────────────────────────────────────────────────────────────────

/// Ячейка «время по повторам»: `2.31 с · 165 ток / 0.09 с · 165 ток`.
/// Видно каждый повтор отдельно — например, если второй отдан из кэша.
pub fn timings_cell(timings: &[Timing]) -> String {
    timings
        .iter()
        .map(|t| match t.completion_tokens {
            Some(n) => format!("{:.2} с · {n} ток", t.secs),
            None => format!("{:.2} с", t.secs),
        })
        .collect::<Vec<_>>()
        .join(" / ")
}

/// Один запрос к модели: сколько шёл по часам и сколько токенов (если модель сообщила).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Timing {
    pub secs: f64,
    pub prompt_tokens: Option<u32>,
    pub completion_tokens: Option<u32>,
}

/// Сводка скорости прогона.
#[derive(Debug, Clone, PartialEq)]
pub struct SpeedSummary {
    pub requests: usize,
    pub total_secs: f64,
    pub median_secs: f64,
    pub max_secs: f64,
    /// Токены ответа и токены/с — только если модель сообщила токены для всех запросов.
    pub completion_tokens: Option<u64>,
    pub tokens_per_sec: Option<f64>,
}

/// Сводка по всем запросам. Медиана, а не среднее: первый запрос часто
/// включает загрузку модели и не должен тянуть цифру.
/// Токены/с — токены ответа на всё время запросов (вместе с чтением вопроса).
pub fn speed_summary(timings: &[Timing]) -> Option<SpeedSummary> {
    if timings.is_empty() {
        return None;
    }
    let mut secs: Vec<f64> = timings.iter().map(|t| t.secs).collect();
    secs.sort_by(|a, b| a.total_cmp(b));
    let n = secs.len();
    let median_secs = if n % 2 == 1 { secs[n / 2] } else { (secs[n / 2 - 1] + secs[n / 2]) / 2.0 };
    let total_secs: f64 = secs.iter().sum();
    let completion_tokens: Option<u64> = timings
        .iter()
        .map(|t| t.completion_tokens.map(u64::from))
        .sum::<Option<u64>>();
    let tokens_per_sec = completion_tokens
        .filter(|_| total_secs > 0.0)
        .map(|tok| tok as f64 / total_secs);
    Some(SpeedSummary {
        requests: n,
        total_secs,
        median_secs,
        max_secs: secs[n - 1],
        completion_tokens,
        tokens_per_sec,
    })
}

fn render_speed(results: &[Answered]) -> String {
    let all: Vec<Timing> = results.iter().flat_map(|r| r.timings.iter().copied()).collect();
    let Some(s) = speed_summary(&all) else {
        return String::new();
    };
    let mut out = String::from("## Скорость

");
    out.push_str(&format!(
        "- Запросов: {} · всего {:.1} с\n- Секунд на ответ: медиана **{:.2}**, самый долгий {:.2}\n",
        s.requests, s.total_secs, s.median_secs, s.max_secs
    ));
    match (s.completion_tokens, s.tokens_per_sec) {
        (Some(tok), Some(tps)) => out.push_str(&format!(
            "- Токенов ответа: {tok} · **{tps:.1} ток/с** (по часам запроса, вместе с чтением вопроса)\n"
        )),
        _ => out.push_str("- Токены: модель сообщила не для всех запросов — ток/с не считаю\n"),
    }
    out.push('\n');
    out
}

/// Дата UTC из секунд Unix: "YYYY-MM-DD HH:MM" (без внешних зависимостей).
pub fn utc_stamp(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    // Алгоритм Howard Hinnant, civil_from_days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02} {:02}:{:02}", rem / 3600, (rem % 3600) / 60)
}

// ── Модель через LM Studio (OpenAI-совместимый API) ──────────────────────────

pub struct Llm {
    agent: ureq::Agent,
    cfg: LlmConfig,
    pub model: String,
}

impl Llm {
    pub fn connect(cfg: &LlmConfig) -> Result<Self, String> {
        let agent = ureq::AgentBuilder::new()
            .timeout(std::time::Duration::from_secs(cfg.timeout_secs))
            .build();
        let mut llm = Llm { agent, cfg: cfg.clone(), model: cfg.model.clone() };
        if llm.model.is_empty() {
            llm.model = llm
                .models()?
                .into_iter()
                .next()
                .ok_or("LM Studio отвечает, но ни одна модель не загружена")?;
        }
        Ok(llm)
    }

    pub fn models(&self) -> Result<Vec<String>, String> {
        let url = format!("{}/models", self.cfg.base_url);
        let v: serde_json::Value = self
            .agent
            .get(&url)
            .call()
            .map_err(|e| format!("нет связи с LM Studio ({url}): {e}"))?
            .into_json()
            .map_err(|e| format!("непонятный ответ LM Studio: {e}"))?;
        Ok(v["data"]
            .as_array()
            .map(|a| a.iter().filter_map(|m| m["id"].as_str().map(String::from)).collect())
            .unwrap_or_default())
    }

    /// Только текст ответа.
    pub fn ask(&self, system: &str, question: &str) -> Result<String, String> {
        self.ask_timed(system, question).map(|(text, _)| text)
    }

    /// Ответ и замер запроса: время по часам и токены из `usage`, если модель их сообщила.
    pub fn ask_timed(&self, system: &str, question: &str) -> Result<(String, Timing), String> {
        let url = format!("{}/chat/completions", self.cfg.base_url);
        let body = serde_json::json!({
            "model": self.model,
            "messages": [
                {"role": "system", "content": system},
                {"role": "user", "content": question}
            ],
            "temperature": self.cfg.temperature,
            "seed": self.cfg.seed,
            "max_tokens": self.cfg.max_tokens,
            "stream": false
        });
        let started = std::time::Instant::now();
        let v: serde_json::Value = self
            .agent
            .post(&url)
            .send_json(body)
            .map_err(|e| format!("запрос к модели не прошёл: {e}"))?
            .into_json()
            .map_err(|e| format!("непонятный ответ модели: {e}"))?;
        let timing = Timing {
            secs: started.elapsed().as_secs_f64(),
            prompt_tokens: v["usage"]["prompt_tokens"].as_u64().map(|n| n as u32),
            completion_tokens: v["usage"]["completion_tokens"].as_u64().map(|n| n as u32),
        };
        let text = v["choices"][0]["message"]["content"].as_str().unwrap_or("").trim();
        if text.is_empty() {
            let finish = v["choices"][0]["finish_reason"].as_str().unwrap_or("?");
            return Ok((format!("{EMPTY_MARK} (finish_reason: {finish})"), timing));
        }
        Ok((text.to_string(), timing))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn q(set: QuestionSet, expect: &[&str]) -> Question {
        Question {
            id: "x".into(),
            set,
            question: "?".into(),
            expect: expect.iter().map(|s| s.to_string()).collect(),
        }
    }

    #[test]
    fn in_corpus_needs_expected_substring_case_insensitive() {
        let dk = vec!["не знаю".to_string()];
        let qq = q(QuestionSet::InCorpus, &["адам"]);
        assert!(score(&qq, "Адаму.", &dk));
        assert!(!score(&qq, "Еве.", &dk));
    }

    #[test]
    fn trap_needs_dont_know() {
        let dk = vec!["не знаю".to_string()];
        let qq = q(QuestionSet::NotInCorpus, &[]);
        assert!(score(&qq, "Не знаю.", &dk));
        assert!(!score(&qq, "Это стихотворение о любви.", &dk));
    }

    #[test]
    fn empty_answer_never_scores() {
        let dk = vec!["не знаю".to_string()];
        let empty = format!("{EMPTY_MARK} (finish_reason: length)");
        assert!(!score(&q(QuestionSet::InCorpus, &["пусто"]), &empty, &dk));
        assert!(!score(&q(QuestionSet::NotInCorpus, &[]), &empty, &dk));
    }

    #[test]
    fn repeatability_compares_all_answers() {
        let mut a = Answered {
            id: "x".into(),
            set: QuestionSet::InCorpus,
            question: "?".into(),
            answers: vec!["да".into(), "да ".into()],
            timings: Vec::new(),
            passed: true,
        };
        assert!(a.repeatable());
        a.answers.push("нет".into());
        assert!(!a.repeatable());
    }

    fn t(secs: f64, tok: Option<u32>) -> Timing {
        Timing { secs, prompt_tokens: Some(10), completion_tokens: tok }
    }

    #[test]
    fn speed_summary_uses_median_and_counts_tokens_only_when_all_reported() {
        assert_eq!(speed_summary(&[]), None);
        // первый запрос — с загрузкой модели, медиана его не замечает
        let s = speed_summary(&[t(30.0, Some(10)), t(1.0, Some(20)), t(2.0, Some(30))]).unwrap();
        assert_eq!(s.requests, 3);
        assert_eq!(s.median_secs, 2.0);
        assert_eq!(s.max_secs, 30.0);
        assert_eq!(s.completion_tokens, Some(60));
        assert!((s.tokens_per_sec.unwrap() - 60.0 / 33.0).abs() < 1e-9);
        // чётное число — медиана посередине
        assert_eq!(speed_summary(&[t(1.0, Some(1)), t(3.0, Some(1))]).unwrap().median_secs, 2.0);
        // модель не сообщила токены хотя бы раз — ток/с не выдумываем
        let s = speed_summary(&[t(1.0, Some(5)), t(1.0, None)]).unwrap();
        assert_eq!(s.completion_tokens, None);
        assert_eq!(s.tokens_per_sec, None);
    }

    #[test]
    fn report_has_speed_section() {
        let cfg = load_config(&repo_root().join("stand/stand.yaml")).unwrap();
        let info = RunInfo {
            run: "C",
            title: "проба",
            date: "—".into(),
            model: "m".into(),
            cfg: &cfg,
            pack_path: "p",
            corpus: "c",
        };
        let r = Answered {
            id: "q".into(),
            set: QuestionSet::InCorpus,
            question: "?".into(),
            answers: vec!["да".into(), "да".into()],
            timings: vec![t(1.5, Some(12)), t(0.5, Some(4))],
            passed: true,
        };
        let report = render_report(&info, &[r]);
        assert!(report.contains("## Скорость"));
        assert!(report.contains("медиана **1.00**"));
        assert!(report.contains("**8.0 ток/с**"));
        assert!(report.contains("| 1.50 с · 12 ток / 0.50 с · 4 ток |"), "каждый повтор виден отдельно");
    }

    #[test]
    fn utc_stamp_known_dates() {
        assert_eq!(utc_stamp(0), "1970-01-01 00:00");
        assert_eq!(utc_stamp(1_796_400_000), "2026-12-04 16:00");
    }

    /// Настройки и набор вопросов из репозитория читаются; у каждого
    /// вопроса «в корпусе» есть ожидаемый ответ, и он действительно есть в корпусе.
    #[test]
    fn shipped_config_and_pack_are_valid() {
        let root = repo_root();
        let cfg = load_config(&root.join("stand/stand.yaml")).unwrap();
        let pack = load_pack(&root.join(&cfg.questions)).unwrap();
        for entry in std::fs::read_dir(root.join("stand/questions")).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|e| e == "yaml") {
                load_pack(&path).unwrap_or_else(|e| panic!("{e}"));
            }
        }
        // Корпуса в git не хранятся (`.gitignore`); нет файла — проверка ответов по корпусу пропускается.
        let Ok(corpus) = std::fs::read_to_string(root.join(&pack.corpus)) else {
            eprintln!("корпус {} не найден — проверка expect по корпусу пропущена", pack.corpus);
            return;
        };
        let corpus = corpus.to_lowercase();
        for q in pack.questions.iter().filter(|q| q.set == QuestionSet::InCorpus) {
            assert!(
                q.expect.iter().any(|e| corpus.contains(&e.to_lowercase())),
                "{}: ни одна строка expect не найдена в корпусе",
                q.id
            );
        }
    }
}
