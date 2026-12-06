// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2024-2026 Chernov Denys
//
// Прогон D: модель с подсказкой из памяти. Корпуса идут в одно ядро через axmg
// (как накопление); затем на каждый вопрос строятся подсказки разными путями и
// модель отвечает с каждой. Ответ сверяется с корпусом.
//
// Пути подсказки:
// - без подсказки — как прогон C;
// - окно по месту — куски вопроса, узнанные axmg (только чтение), ищутся в
//   тексте корпусов; окно текста, где сошлось больше редких кусков;
// - Сутра без головы — куски вопроса, лежащие в Сутре;
// - Сутра с головой — от куска вверх по связям «часть → целое» Сутры до самых
//   высоких целых; целые разворачивает в текст axmg;
// - Сутра с двумя головами — целые, к которым поднимаются два разных куска вопроса.
//
// Сверка ответа: доля ответа в совпадениях с корпусом длиной не меньше
// `grounding_chars` символов (без совпадений с текстом вопроса) и самый длинный
// такой кусок.

use crate::accumulate::sleep_through_session_end;
use crate::encoder::{key_of, AxmgEncoder, Encoder};
use crate::run_a::{budget_line, deliver, RunAConfig};
use crate::{is_empty_answer, score, Llm, Question, QuestionPack, QuestionSet, StandConfig};
use axiom_port::{node_kind, Node, Port, SutraLinks};
use axmg::{StreamingRecognizer, TokenId};
use memchr::memmem;
use serde::Deserialize;
use std::collections::{HashMap, HashSet, VecDeque};
use std::time::Instant;

/// Настройки прогона D (`stand/stand.yaml`, раздел `d`).
#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct DConfig {
    /// Окно текста по месту, байт.
    pub window_bytes: usize,
    /// Сколько окон в подсказку.
    pub windows: usize,
    /// Кусок вопроса короче (байт) — не ищется и не идёт в Сутру.
    pub min_piece_bytes: usize,
    /// Кусок встречается в корпусе чаще — слишком обычный, не ищется.
    pub max_piece_hits: usize,
    /// На сколько ступеней подниматься к целым.
    pub head_depth: usize,
    /// У куска целых больше — слишком обычный, вверх от него не идём.
    pub head_fanout: usize,
    /// Сколько целых в подсказку.
    pub heads: usize,
    /// Сверка: длина совпадения с корпусом, символов.
    pub grounding_chars: usize,
    /// Ответ считается цитатой корпуса, если самый длинный совпавший кусок не короче (символов).
    pub quote_chars: usize,
}

impl Default for DConfig {
    fn default() -> Self {
        Self {
            window_bytes: 600,
            windows: 3,
            min_piece_bytes: 4,
            max_piece_hits: 3000,
            head_depth: 8,
            head_fanout: 400,
            heads: 8,
            grounding_chars: 12,
            quote_chars: 30,
        }
    }
}

/// Путь подсказки.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Variant {
    Plain,
    Window,
    Bare,
    Head,
    TwoHeads,
}

impl Variant {
    pub const ALL: [Variant; 5] = [Variant::Plain, Variant::Window, Variant::Bare, Variant::Head, Variant::TwoHeads];

    pub fn name(self) -> &'static str {
        match self {
            Variant::Plain => "без подсказки",
            Variant::Window => "окно по месту",
            Variant::Bare => "Сутра без головы",
            Variant::Head => "Сутра с головой",
            Variant::TwoHeads => "Сутра с двумя головами",
        }
    }
}

// ── Память: текст корпусов, axmg, Сутра ─────────────────────────────────────

/// Всё, из чего строятся подсказки.
pub struct Memory {
    /// Тексты корпусов подряд (между корпусами — пустая строка).
    pub text: Vec<u8>,
    /// Тот же текст для сверки: строчные буквы и цифры, прочее — один пробел.
    pub norm: String,
    pub axmg: AxmgEncoder,
    /// Ключ axmg → номер узла в сторе axmg.
    pub token_of: HashMap<u64, TokenId>,
    pub sutra: SutraLinks,
}

impl Memory {
    pub fn new(text: Vec<u8>, axmg: AxmgEncoder, sutra: SutraLinks) -> Self {
        let norm = normalize(&String::from_utf8_lossy(&text));
        let store = axmg.memory().store();
        let token_of = (0..store.len() as TokenId).map(|id| (key_of(&store.hash_of(id)), id)).collect();
        Self { text, norm, axmg, token_of, sutra }
    }

    fn bytes_of(&self, id: TokenId) -> Vec<u8> {
        self.axmg.memory().store().bytes_of(id)
    }

    /// Куски вопроса, узнанные axmg (только чтение): (номер, байты).
    pub fn pieces(&self, question: &str) -> Vec<(TokenId, Vec<u8>)> {
        let store = self.axmg.memory().store();
        StreamingRecognizer::recognize(store, question.as_bytes())
            .into_iter()
            .map(|t| (t, store.bytes_of(t)))
            .collect()
    }

    /// Подсказка по пути `v` (пустая — подсказки нет).
    pub fn context(&self, v: Variant, question: &str, cfg: &DConfig) -> String {
        match v {
            Variant::Plain => String::new(),
            Variant::Window => self.window(question, cfg),
            Variant::Bare => self.bare(question, cfg),
            Variant::Head => self.heads(question, cfg, false),
            Variant::TwoHeads => self.heads(question, cfg, true),
        }
    }

    /// Слова поиска: куски вопроса от `min_piece_bytes` и пары соседних кусков.
    fn terms(&self, question: &str, cfg: &DConfig) -> Vec<Vec<u8>> {
        let pieces = self.pieces(question);
        let mut terms: Vec<Vec<u8>> = Vec::new();
        for (i, (_, b)) in pieces.iter().enumerate() {
            if b.len() >= cfg.min_piece_bytes {
                terms.push(b.clone());
            }
            if let Some((_, next)) = pieces.get(i + 1) {
                if b.len() + next.len() >= 2 * cfg.min_piece_bytes {
                    terms.push([b.as_slice(), next.as_slice()].concat());
                }
            }
        }
        terms.sort();
        terms.dedup();
        terms
    }

    /// Редкость слова в тексте корпусов: ln(1 + окон / вхождений); `None` — нет или слишком обычное.
    fn rarity(&self, term: &[u8], cfg: &DConfig) -> Option<f64> {
        let hits = memmem::find_iter(&self.text, term).take(cfg.max_piece_hits + 1).count();
        if hits == 0 || hits > cfg.max_piece_hits {
            return None;
        }
        let bins = (self.text.len() / (cfg.window_bytes / 2).max(1) + 1) as f64;
        Some((1.0 + bins / hits as f64).ln())
    }

    fn window(&self, question: &str, cfg: &DConfig) -> String {
        let terms = self.terms(question, cfg);
        let stride = (cfg.window_bytes / 2).max(1);
        let bins = (self.text.len() / stride + 1) as f64;
        // окно → (оценка, куски)
        let mut score: HashMap<usize, (f64, HashSet<usize>)> = HashMap::new();
        for (ti, term) in terms.iter().enumerate() {
            let hits: Vec<usize> = memmem::find_iter(&self.text, term).take(cfg.max_piece_hits + 1).collect();
            if hits.is_empty() || hits.len() > cfg.max_piece_hits {
                continue;
            }
            let w = (1.0 + bins / hits.len() as f64).ln();
            for p in hits {
                let b = p / stride;
                for bin in [b, b.saturating_sub(1)] {
                    let e = score.entry(bin).or_insert((0.0, HashSet::new()));
                    if e.1.insert(ti) {
                        e.0 += w;
                    }
                }
            }
        }
        let mut ranked: Vec<(usize, f64)> = score.into_iter().map(|(b, (s, _))| (b, s)).collect();
        ranked.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        let mut chosen: Vec<usize> = Vec::new();
        for (b, _) in ranked {
            if chosen.len() >= cfg.windows {
                break;
            }
            if chosen.iter().all(|&c| c.abs_diff(b) >= 2) {
                chosen.push(b);
            }
        }
        chosen
            .iter()
            .map(|&b| {
                let start = b * stride;
                let end = (start + cfg.window_bytes).min(self.text.len());
                one_line(&String::from_utf8_lossy(&self.text[start..end]))
            })
            .collect::<Vec<_>>()
            .join("\n---\n")
    }

    /// Куски вопроса, лежащие в Сутре (составные, не короче `min_piece_bytes`).
    fn supports(&self, question: &str, cfg: &DConfig) -> Vec<(u64, Vec<u8>)> {
        let store = self.axmg.memory().store();
        let mut seen = HashSet::new();
        self.pieces(question)
            .into_iter()
            .filter(|(t, b)| store.level_of(*t) > 0 && b.len() >= cfg.min_piece_bytes)
            .map(|(t, b)| (key_of(&store.hash_of(t)), b))
            .filter(|(k, _)| self.sutra.in_sutra.contains(k) && seen.insert(*k))
            .collect()
    }

    fn bare(&self, question: &str, cfg: &DConfig) -> String {
        self.supports(question, cfg)
            .iter()
            .map(|(_, b)| String::from_utf8_lossy(b).trim().to_string())
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// Целые над ключом в Сутре: все предки (до `head_depth` ступеней) и верхние из них.
    fn ancestors(&self, key: u64, cfg: &DConfig) -> (HashSet<u64>, HashSet<u64>) {
        let mut all = HashSet::new();
        let mut top = HashSet::new();
        if self.sutra.wholes.get(&key).map_or(0, |w| w.len()) > cfg.head_fanout {
            return (all, top);
        }
        let mut queue = VecDeque::from([(key, 0usize)]);
        while let Some((k, depth)) = queue.pop_front() {
            let up: Vec<u64> = self
                .sutra
                .wholes
                .get(&k)
                .map(|w| w.iter().copied().filter(|_| depth < cfg.head_depth).collect())
                .unwrap_or_default();
            if up.is_empty() && k != key {
                top.insert(k);
            }
            for w in up {
                if all.len() >= 5000 {
                    break;
                }
                if all.insert(w) {
                    queue.push_back((w, depth + 1));
                }
            }
        }
        (all, top)
    }

    /// Целые над кусками вопроса в Сутре. Целое оценивается по редким словам
    /// вопроса в его тексте; «две головы» — в тексте не меньше двух разных слов.
    fn heads(&self, question: &str, cfg: &DConfig, two: bool) -> String {
        let supports = self.supports(question, cfg);
        let mut candidates: HashSet<u64> = HashSet::new();
        for (k, _) in &supports {
            let (all, top) = self.ancestors(*k, cfg);
            if two {
                candidates.extend(all);
            } else {
                candidates.extend(top);
            }
        }
        let weighted: Vec<(Vec<u8>, f64)> = self
            .terms(question, cfg)
            .into_iter()
            .filter_map(|t| self.rarity(&t, cfg).map(|w| (t, w)))
            .collect();
        let mut texts: Vec<(f64, usize, String)> = Vec::new();
        for k in candidates {
            let Some(&t) = self.token_of.get(&k) else { continue };
            let b = self.bytes_of(t);
            let mut score = 0.0;
            let mut n = 0;
            for (term, w) in &weighted {
                if memmem::find(&b, term).is_some() {
                    score += w;
                    n += 1;
                }
            }
            if n == 0 || (two && n < 2) {
                continue;
            }
            texts.push((score, b.len(), one_line(&String::from_utf8_lossy(&b))));
        }
        // выше оценка, потом длиннее
        texts.sort_by(|a, b| b.0.total_cmp(&a.0).then(b.1.cmp(&a.1)).then(a.2.cmp(&b.2)));
        let mut out: Vec<String> = Vec::new();
        for (_, _, t) in texts {
            if out.len() >= cfg.heads {
                break;
            }
            if t.trim().is_empty() || out.iter().any(|o| o.contains(&t)) {
                continue;
            }
            out.push(t);
        }
        out.join("\n---\n")
    }

    /// Сверка ответа с корпусом.
    pub fn grounding(&self, answer: &str, question: &str, k: usize) -> Grounding {
        let a: Vec<char> = normalize(answer).chars().collect();
        let q = normalize(question);
        let n = a.len();
        let mut g = Grounding::default();
        if n < k || k == 0 {
            return g;
        }
        let mut covered = vec![false; n];
        let mut found = vec![false; n - k + 1];
        for i in 0..=n - k {
            let w: String = a[i..i + k].iter().collect();
            if w.trim().len() < k / 2 || q.contains(&w) {
                continue;
            }
            if memmem::find(self.norm.as_bytes(), w.as_bytes()).is_some() {
                found[i] = true;
                covered[i..i + k].iter_mut().for_each(|c| *c = true);
            }
        }
        let letters = a.iter().filter(|c| !c.is_whitespace()).count().max(1);
        let cov = a.iter().zip(&covered).filter(|(c, &v)| v && !c.is_whitespace()).count();
        g.share = cov as f64 / letters as f64;
        // самый длинный кусок — цепочка подряд найденных окон
        let (mut best, mut run_start) = ((0usize, 0usize), None);
        for i in 0..found.len() + 1 {
            let f = found.get(i).copied().unwrap_or(false);
            match (f, run_start) {
                (true, None) => run_start = Some(i),
                (false, Some(s)) => {
                    let len = i - 1 - s + k;
                    if len > best.1 {
                        best = (s, len);
                    }
                    run_start = None;
                }
                _ => {}
            }
        }
        if best.1 > 0 {
            g.longest = a[best.0..best.0 + best.1].iter().collect::<String>().trim().to_string();
            g.longest_len = g.longest.chars().count();
        }
        g
    }
}

/// Итог сверки ответа.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Grounding {
    /// Доля букв ответа в совпадениях с корпусом (без совпадений с вопросом).
    pub share: f64,
    /// Самый длинный такой кусок.
    pub longest: String,
    /// Его длина, символов.
    pub longest_len: usize,
}

/// Строчные буквы и цифры, прочее — один пробел.
pub fn normalize(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut space = true;
    for c in s.chars() {
        if c.is_alphanumeric() {
            out.extend(c.to_lowercase());
            space = false;
        } else if !space {
            out.push(' ');
            space = true;
        }
    }
    out.trim_end().to_string()
}

fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

// ── Заливка корпусов ─────────────────────────────────────────────────────────

/// Корпуса подряд в одно ядро через axmg; в конце — сон перед выключением.
pub fn load(mut port: Port, corpora: &[(String, Vec<u8>)], cfg: &RunAConfig) -> (Port, Memory, String) {
    let mut enc = Encoder::axmg();
    let mut text = Vec::new();
    for (ci, (name, bytes)) in corpora.iter().enumerate() {
        let started = Instant::now();
        let mut sent = 0u64;
        enc.each(bytes, |node: &Node| {
            sent += 1;
            let _ = deliver(&mut port, node, cfg);
            if sent % cfg.nodes_per_tick.max(1) as u64 == 0 {
                port.tick(1);
            }
            true
        });
        port.tick(cfg.idle_ticks);
        if ci + 1 < corpora.len() {
            sleep_through_session_end(&mut port, 200_000);
        }
        println!("  {name}: {sent} узлов, {:.1} с", started.elapsed().as_secs_f64());
        if !text.is_empty() {
            text.extend_from_slice(b"\n\n");
        }
        text.extend_from_slice(bytes);
    }
    port.sleep_before_shutdown(200_000);
    let budget = budget_line(&port.view());
    let sutra = port.sutra_links(node_kind::AXMG);
    let axmg = match enc {
        Encoder::Axmg(e) => *e,
        Encoder::Sieve => unreachable!("D идёт через axmg"),
    };
    (port, Memory::new(text, axmg, sutra), budget)
}

// ── Вопросы и отчёт ──────────────────────────────────────────────────────────

/// Ответ по одному пути.
#[derive(Debug, Clone)]
pub struct DAnswer {
    pub variant: Variant,
    pub context: String,
    /// Подсказка содержит ожидаемую строку (только in_corpus).
    pub hint_has_answer: bool,
    pub answer: Option<String>,
    pub passed: bool,
    pub grounding: Grounding,
    pub secs: f64,
}

#[derive(Debug, Clone)]
pub struct DQuestion {
    pub q: Question,
    pub pieces: Vec<String>,
    pub answers: Vec<DAnswer>,
}

/// Сообщение модели: подсказка и вопрос.
pub fn user_message(intro: &str, context: &str, question: &str) -> String {
    if context.is_empty() {
        question.to_string()
    } else {
        format!("{intro}\n{context}\n\n{question}")
    }
}

/// Ответить на вопросы всеми путями. `llm = None` — только подсказки.
pub fn ask_all(
    mem: &Memory,
    pack: &QuestionPack,
    cfg: &StandConfig,
    llm: Option<&Llm>,
) -> Result<Vec<DQuestion>, String> {
    let mut out = Vec::new();
    for q in &pack.questions {
        print!("  {} ", q.id);
        let pieces = mem
            .pieces(&q.question)
            .into_iter()
            .filter(|(_, b)| b.len() >= cfg.d.min_piece_bytes)
            .map(|(_, b)| String::from_utf8_lossy(&b).to_string())
            .collect();
        let mut answers = Vec::new();
        for v in Variant::ALL {
            let context = mem.context(v, &q.question, &cfg.d);
            let hint_has_answer = q.set == QuestionSet::InCorpus && {
                let c = context.to_lowercase();
                q.expect.iter().any(|e| c.contains(&e.to_lowercase()))
            };
            let (answer, secs) = match llm {
                Some(l) => {
                    let (a, t) = l.ask_timed(&pack.system, &user_message(&pack.context_intro, &context, &q.question))?;
                    (Some(a), t.secs)
                }
                None => (None, 0.0),
            };
            let passed = answer.as_deref().is_some_and(|a| score(q, a, &cfg.dont_know_markers));
            let grounding = answer
                .as_deref()
                .filter(|a| !is_empty_answer(a))
                .map(|a| mem.grounding(a, &q.question, cfg.d.grounding_chars))
                .unwrap_or_default();
            print!("{}", if llm.is_none() { if hint_has_answer { "+" } else { "·" } } else if passed { "✓" } else { "✗" });
            answers.push(DAnswer { variant: v, context, hint_has_answer, answer, passed, grounding, secs });
        }
        println!();
        out.push(DQuestion { q: q.clone(), pieces, answers });
    }
    Ok(out)
}

/// Сведения о прогоне для отчёта.
pub struct DInfo<'a> {
    pub date: String,
    pub model: Option<String>,
    pub pack_path: &'a str,
    pub corpora: Vec<String>,
    pub budget: String,
    pub sutra_keys: usize,
    pub sutra_links: usize,
    pub load_secs: f64,
    pub cfg: &'a DConfig,
}

fn pct(a: usize, b: usize) -> String {
    if b == 0 {
        "—".into()
    } else {
        format!("{a} из {b}")
    }
}

fn mean(xs: &[f64]) -> String {
    if xs.is_empty() {
        "—".into()
    } else {
        format!("{:.0} %", 100.0 * xs.iter().sum::<f64>() / xs.len() as f64)
    }
}

fn cut(s: &str, n: usize) -> String {
    let s = one_line(s).replace('|', "\\|");
    if s.chars().count() > n {
        format!("{}…", s.chars().take(n).collect::<String>())
    } else {
        s
    }
}

pub fn render(info: &DInfo, qs: &[DQuestion]) -> String {
    let with_model = info.model.is_some();
    let mut s = String::from("# Прогон D — модель с подсказкой из памяти\n\n");
    s += &format!("- **Дата:** {}\n", info.date);
    s += &format!(
        "- **Модель:** {}\n",
        info.model.as_deref().map(|m| format!("`{m}`")).unwrap_or_else(|| "нет (только подсказки)".into())
    );
    s += &format!("- **Вопросы:** `{}` · **корпуса:** {}\n", info.pack_path, info.corpora.join(", "));
    s += &info.budget;
    s += &format!(
        "- **Память:** корпуса залиты через axmg в одно ядро за {:.0} с; в Сутре ключей axmg {}, связей «часть → целое» {}.\n",
        info.load_secs, info.sutra_keys, info.sutra_links
    );
    let c = info.cfg;
    s += &format!(
        "- **Настройки D:** окно {} байт × {}; кусок от {} байт, не чаще {} раз; к целым — до {} ступеней, не от кусков с целыми больше {}; целых в подсказке до {}; сверка — совпадения от {} символов.\n",
        c.window_bytes, c.windows, c.min_piece_bytes, c.max_piece_hits, c.head_depth, c.head_fanout, c.heads, c.grounding_chars
    );
    s += "\nПути подсказки: **без подсказки** — вопрос как есть; **окно по месту** — куски вопроса, узнанные axmg, ищутся в тексте корпусов, берутся окна, где сошлось больше редких кусков; **Сутра без головы** — куски вопроса, лежащие в Сутре; **Сутра с головой** — от куска вверх по связям «часть → целое» до самых высоких целых, целые разворачивает в текст axmg; **Сутра с двумя головами** — целые, к которым поднимаются два разных куска вопроса.\n\n";
    s += "«Ответ в подсказке» — подсказка содержит ожидаемую строку. «Сверка» — доля букв ответа в совпадениях с корпусом (без совпадений с текстом вопроса). «Цитата» — самый длинный совпавший кусок не короче порога: ответ взят из корпуса слово в слово; шаблонные фразы отказа короче.\n\n## Итог\n\n";
    if with_model {
        s += &format!("| путь | ответ в подсказке | верно (ответ в корпусе) | верно (ловушки) | сверка: верные ответы | сверка: ловушки | цитата ≥ {n}: верные ответы | цитата ≥ {n}: ответы на ловушки | подсказка, символов (медиана) |\n|---|---|---|---|---|---|---|---|---|\n", n = info.cfg.quote_chars);
    } else {
        s += "| путь | ответ в подсказке | подсказка, символов (медиана) |\n|---|---|---|\n";
    }
    let inc: Vec<&DQuestion> = qs.iter().filter(|q| q.q.set == QuestionSet::InCorpus).collect();
    let traps: Vec<&DQuestion> = qs.iter().filter(|q| q.q.set == QuestionSet::NotInCorpus).collect();
    for (vi, v) in Variant::ALL.iter().enumerate() {
        let hint = inc.iter().filter(|q| q.answers[vi].hint_has_answer).count();
        let mut lens: Vec<usize> = qs.iter().map(|q| q.answers[vi].context.chars().count()).collect();
        lens.sort();
        let median = lens.get(lens.len() / 2).copied().unwrap_or(0);
        let hint_cell = if *v == Variant::Plain { "—".into() } else { pct(hint, inc.len()) };
        if with_model {
            let ok_in = inc.iter().filter(|q| q.answers[vi].passed).count();
            let ok_tr = traps.iter().filter(|q| q.answers[vi].passed).count();
            let g_in: Vec<f64> = inc.iter().filter(|q| q.answers[vi].passed).map(|q| q.answers[vi].grounding.share).collect();
            let g_tr: Vec<f64> = traps.iter().map(|q| q.answers[vi].grounding.share).collect();
            let qc = info.cfg.quote_chars;
            let quote_in = inc.iter().filter(|q| q.answers[vi].passed && q.answers[vi].grounding.longest_len >= qc).count();
            let quote_tr = traps.iter().filter(|q| q.answers[vi].grounding.longest_len >= qc).count();
            s += &format!(
                "| {} | {} | {} | {} | {} | {} | {} | {} | {} |\n",
                v.name(),
                hint_cell,
                pct(ok_in, inc.len()),
                pct(ok_tr, traps.len()),
                mean(&g_in),
                mean(&g_tr),
                format!("{} из {}", quote_in, ok_in),
                format!("{} из {}", quote_tr, traps.len()),
                median
            );
        } else {
            s += &format!("| {} | {} | {} |\n", v.name(), hint_cell, median);
        }
    }
    s += "\n## Вопросы\n";
    for q in qs {
        let set = if q.q.set == QuestionSet::InCorpus { "ответ в корпусе" } else { "ловушка" };
        s += &format!("\n### {} — {}\n\n{set}", q.q.id, q.q.question);
        if !q.q.expect.is_empty() {
            s += &format!("; ожидается: {}", q.q.expect.join(" / "));
        }
        s += &format!("\n\nКуски вопроса (axmg, от {} байт): {}\n\n", info.cfg.min_piece_bytes, cut(&q.pieces.iter().map(|p| format!("[{p}]")).collect::<Vec<_>>().join(" "), 400));
        if with_model {
            s += "| путь | | ответ | в подсказке | сверка | самый длинный кусок |\n|---|---|---|---|---|---|\n";
        } else {
            s += "| путь | в подсказке | подсказка |\n|---|---|---|\n";
        }
        for a in &q.answers {
            let hint = if q.q.set == QuestionSet::InCorpus && a.variant != Variant::Plain {
                if a.hint_has_answer { "да" } else { "нет" }
            } else {
                "—"
            };
            if with_model {
                s += &format!(
                    "| {} | {} | {} | {} | {:.0} % | {} |\n",
                    a.variant.name(),
                    if a.passed { "✓" } else { "✗" },
                    cut(a.answer.as_deref().unwrap_or(""), 160),
                    hint,
                    100.0 * a.grounding.share,
                    cut(&a.grounding.longest, 80)
                );
            } else {
                s += &format!("| {} | {} | {} |\n", a.variant.name(), hint, cut(&a.context, 300));
            }
        }
    }
    if with_model {
        s += "\n## Подсказки\n";
        for q in qs {
            s += &format!("\n### {}\n\n", q.q.id);
            for a in q.answers.iter().filter(|a| a.variant != Variant::Plain) {
                s += &format!("- **{}:** {}\n", a.variant.name(), if a.context.is_empty() { "пусто".into() } else { cut(&a.context, 500) });
            }
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn memory_of(text: &str) -> Memory {
        let mut enc = AxmgEncoder::new();
        for chunk in text.as_bytes().chunks(axmg::REVOLUTION_CHUNK_BYTES) {
            enc.turn(chunk, 0);
        }
        Memory::new(text.as_bytes().to_vec(), enc, SutraLinks::default())
    }

    #[test]
    fn normalize_keeps_letters_and_digits() {
        assert_eq!(normalize("  Дата: 07,07,25 — «Время»!"), "дата 07 07 25 время");
    }

    #[test]
    fn grounding_tells_quote_from_invention_and_ignores_the_question() {
        let text = "Старый мельник жил у реки и каждое утро считал мешки муки. ".repeat(40);
        let m = memory_of(&text);
        let q = "Что делал старый мельник?";
        let quote = m.grounding("Каждое утро считал мешки муки.", q, 12);
        let made_up = m.grounding("Он летал на воздушном шаре над пустыней.", q, 12);
        let echo = m.grounding("Старый мельник.", q, 12);
        assert!(quote.share > 0.8, "{quote:?}");
        assert!(quote.longest.contains("считал мешки муки"), "{quote:?}");
        assert!(made_up.share < 0.2, "{made_up:?}");
        assert_eq!(echo.share, 0.0, "слова вопроса не в счёт: {echo:?}");
    }

    #[test]
    fn window_finds_the_place_of_rare_pieces() {
        let filler = "обычные слова идут здесь подряд и ничего не значат. ".repeat(300);
        let text = format!("{filler}Под стихотворением Перекрёсток стоит дата 11 ноября. {filler}");
        let m = memory_of(&text);
        let cfg = DConfig { windows: 1, ..DConfig::default() };
        let ctx = m.window("Какой датой подписано стихотворение Перекрёсток?", &cfg);
        assert!(ctx.contains("11 ноября"), "{ctx}");
    }

    #[test]
    fn sutra_paths_climb_from_parts_to_wholes() {
        let text = "абвгдежз ".repeat(20_000);
        let mut m = memory_of(&text);
        // Сутра из стора axmg: всё, что составное, лежит в Сутре со связями к целым.
        let store = m.axmg.memory().store();
        let mut sutra = SutraLinks::default();
        for id in 256..store.len() as TokenId {
            let (_, children) = store.get(id);
            let k = key_of(&store.hash_of(id));
            sutra.in_sutra.insert(k);
            for &c in children {
                sutra.wholes.entry(key_of(&store.hash_of(c))).or_default().push(k);
            }
        }
        m.sutra = sutra;
        let cfg = DConfig { min_piece_bytes: 2, max_piece_hits: usize::MAX / 2, ..DConfig::default() };
        let q = "где жз аб";
        let bare = m.context(Variant::Bare, q, &cfg);
        let head = m.context(Variant::Head, q, &cfg);
        assert!(!bare.is_empty(), "куски вопроса в Сутре");
        let longest = |s: &str| s.split(['\n', ',']).map(|p| p.trim().chars().count()).max().unwrap_or(0);
        assert!(longest(&head) > longest(&bare), "целые длиннее кусков: {head} / {bare}");
        assert!(m.context(Variant::Plain, q, &cfg).is_empty());
    }
}
