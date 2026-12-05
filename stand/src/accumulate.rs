// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2024-2026 Chernov Denys
//
// Прогон A, накопление: одно ядро на все корпуса подряд, между корпусами — конец
// сессии (сон, отдых, пробуждение). Стенд считает, что каждый корпус добавил к
// памяти и что взял из прежних: знакомые с прошлых корпусов сущности, кадры,
// сведённые общими точками ролей с кадрами сущностей из других корпусов.
//
// Кадр ткача — сущность-голова и точки ролей: куда она легла в восьми доменах
// ASHTI (номер `RolePoint` — «домен + позиция»). Две сущности, легшие в одну
// точку, — соседи по осям этого домена; так кадры сводят сущности между собой.

use crate::encoder::Encoder;
use crate::run_a::{budget_line, deliver, sutra_full, Delivery, RunAConfig};
use axiom_port::{DreamPhaseState, Node, Port};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::time::Instant;

const SUTRA: u16 = 100;

/// Итог одного корпуса в накоплении.
#[derive(Debug, Clone)]
pub struct AccStep {
    pub name: String,
    pub bytes: usize,
    pub pieces: u64,
    /// Различных сущностей в корпусе.
    pub distinct: u64,
    /// Из них знакомы по прежним корпусам.
    pub known_before: u64,
    /// Из знакомых — составные (полка выше нулевой; у сита их нет).
    pub known_before_composite: u64,
    /// Различных составных узлов прежних корпусов, вошедших частью в узлы этого.
    pub earlier_reused: u64,
    /// Новых в корпусе узлов, у которых составная часть (не байт) пришла из прежних корпусов.
    pub parts_from_earlier: u64,
    /// Кадров родилось за корпус (с его простоем).
    pub frames_born: usize,
    /// Из рождённых — с головой, знакомой по прежним корпусам.
    pub frames_old_head: usize,
    /// Из рождённых — делят точку роли с кадром, чья голова из другого корпуса.
    pub frames_shared_point: usize,
    /// Реактиваций кадров ткачом за корпус (кадр с тем же узором уже был).
    pub reactivations: u64,
    pub sutra_after_sleep: usize,
    pub receiving_after_sleep: usize,
    pub refused: u64,
    pub dropped: u64,
    /// Подача остановлена: причина и байт корпуса.
    pub stopped: Option<(String, u64)>,
    pub sleeps: u64,
    pub secs: f64,
}

/// Итог накопления.
#[derive(Debug, Clone)]
pub struct AccResult {
    /// Описание энкодера для отчёта.
    pub encoder: &'static str,
    pub is_sieve: bool,
    /// Бюджет памяти и ёмкость Сутры (строка отчёта).
    pub budget: String,
    pub steps: Vec<AccStep>,
    /// Точки ролей: из скольких корпусов головы кадров, легших в точку → число точек.
    pub points_by_corpus_count: BTreeMap<usize, usize>,
    /// Пары корпусов, сведённые общими точками: (i, j) → число точек.
    pub pairs: BTreeMap<(usize, usize), usize>,
    pub frames_total: usize,
    pub frames_without_participants: usize,
}

/// Прожить тики, пока ядро не проснётся после конца сессии.
pub fn sleep_through_session_end(port: &mut Port, limit: u32) {
    port.end_session();
    for _ in 0..limit {
        if port.sleep_state() == DreamPhaseState::Wake {
            break;
        }
        port.tick(1);
    }
}

/// Накопление: корпуса по очереди в одно ядро.
/// Энкодер один на все корпуса: у axmg память тоже копится.
pub fn run_accumulate(mut port: Port, corpora: &[(String, Vec<u8>)], cfg: &RunAConfig, mut enc: Encoder) -> AccResult {
    // ключ → корпус, где он пришёл впервые
    let mut key_origin: HashMap<u64, usize> = HashMap::new();
    // ключ → полка (у сита всё на нулевой)
    let mut key_shelf: HashMap<u64, u8> = HashMap::new();
    // номер сущности → корпус, где она пришла впервые
    let mut origin: HashMap<u32, usize> = HashMap::new();
    let mut steps = Vec::new();

    for (ci, (name, bytes)) in corpora.iter().enumerate() {
        let started = Instant::now();
        let frames_before: BTreeSet<u32> = port.frames().iter().map(|f| f.id).collect();
        let react_before = port.engine().frame_weaver.stats.frame_reactivations;
        let sleeps_before = port.view().sleeps;
        let mut here: HashSet<u64> = HashSet::new();
        let mut cross: HashSet<u64> = HashSet::new();
        let mut reused: HashSet<u64> = HashSet::new();
        let (mut pieces, mut known_before, mut refused, mut dropped) = (0u64, 0u64, 0u64, 0u64);
        let mut known_before_composite = 0u64;
        let mut stopped = None;
        enc.each(bytes, |node: &Node| {
            pieces += 1;
            let earlier = key_origin.contains_key(&node.key);
            if here.insert(node.key) && earlier {
                known_before += 1;
                if node.shelf > 0 {
                    known_before_composite += 1;
                }
            }
            key_shelf.insert(node.key, node.shelf);
            // Часть-байт общая у всех корпусов; связь по смыслу — составная часть из прежнего корпуса.
            let mut composite_part_from_earlier = false;
            for p in node.parts.iter().flatten() {
                if key_origin.contains_key(p) && key_shelf.get(p).is_some_and(|&sh| sh > 0) {
                    composite_part_from_earlier = true;
                    reused.insert(*p);
                }
            }
            if !earlier && composite_part_from_earlier {
                cross.insert(node.key);
            }
            match deliver(&mut port, node, cfg) {
                Delivery { answer: Some(a), refused: r, .. } => {
                    origin.entry(a.id).or_insert(ci);
                    if r {
                        refused += 1;
                        if let Some(why) = sutra_full(&port) {
                            stopped = Some((why, node.stream_offset));
                        }
                    }
                }
                Delivery { answer: None, .. } => {
                    refused += 1;
                    dropped += 1;
                }
            }
            if pieces % cfg.nodes_per_tick.max(1) as u64 == 0 {
                port.tick(1);
            }
            stopped.is_none()
        });
        port.tick(cfg.idle_ticks);
        let frames_now = port.frames();
        let points = point_corpora(&frames_now, &origin);
        let born: Vec<_> = frames_now.iter().filter(|f| !frames_before.contains(&f.id)).collect();
        let mut frames_old_head = 0;
        let mut frames_shared_point = 0;
        for f in &born {
            let heads: BTreeSet<usize> = f.participants.iter().filter_map(|p| origin.get(p).copied()).collect();
            if heads.iter().any(|&c| c < ci) {
                frames_old_head += 1;
            }
            let shared = f
                .participants
                .iter()
                .filter_map(|p| points.get(p))
                .any(|cs| cs.iter().any(|c| !heads.contains(c)));
            if shared {
                frames_shared_point += 1;
            }
        }
        let reactivations = port.engine().frame_weaver.stats.frame_reactivations - react_before;
        sleep_through_session_end(&mut port, 1_000_000);
        let v = port.view();
        for k in &here {
            key_origin.entry(*k).or_insert(ci);
        }
        steps.push(AccStep {
            name: name.clone(),
            bytes: bytes.len(),
            pieces,
            distinct: here.len() as u64,
            known_before,
            known_before_composite,
            parts_from_earlier: cross.len() as u64,
            earlier_reused: reused.len() as u64,
            frames_born: born.len(),
            frames_old_head,
            frames_shared_point,
            reactivations,
            sutra_after_sleep: v.tokens_by_domain.get(&SUTRA).copied().unwrap_or(0),
            receiving_after_sleep: v.receiving,
            refused,
            dropped,
            stopped: stopped.clone(),
            sleeps: v.sleeps - sleeps_before,
            secs: started.elapsed().as_secs_f64(),
        });
        if stopped.is_some() {
            break;
        }
    }

    let frames = port.frames();
    let points = point_corpora(&frames, &origin);
    let mut points_by_corpus_count = BTreeMap::new();
    let mut pairs = BTreeMap::new();
    for cs in points.values() {
        *points_by_corpus_count.entry(cs.len()).or_insert(0) += 1;
        let cs: Vec<usize> = cs.iter().copied().collect();
        for i in 0..cs.len() {
            for j in i + 1..cs.len() {
                *pairs.entry((cs[i], cs[j])).or_insert(0) += 1;
            }
        }
    }
    let without = frames.iter().filter(|f| f.participants.is_empty()).count();
    let is_sieve = matches!(enc, Encoder::Sieve);
    AccResult {
        encoder: enc.describe(),
        is_sieve,
        budget: budget_line(&port.view()),
        steps,
        points_by_corpus_count, pairs, frames_total: frames.len(), frames_without_participants: without,
    }
}

/// Точка роли → корпуса голов кадров, легших в неё. Голова — участник с корпусом
/// (сущность входа), точка — участник без него.
fn point_corpora(frames: &[axiom_port::FrameView], origin: &HashMap<u32, usize>) -> HashMap<u32, BTreeSet<usize>> {
    let mut points: HashMap<u32, BTreeSet<usize>> = HashMap::new();
    for f in frames {
        let heads: Vec<usize> = f.participants.iter().filter_map(|p| origin.get(p).copied()).collect();
        for p in f.participants.iter().filter(|p| !origin.contains_key(p)) {
            points.entry(*p).or_default().extend(heads.iter().copied());
        }
    }
    points
}

/// Отчёт накопления (markdown).
pub fn render_accumulate(date: &str, cfg: &RunAConfig, r: &AccResult) -> String {
    let mut s = String::new();
    s += "# Прогон A, накопление — корпуса подряд в одно ядро\n\n";
    s += &format!("- **Дата:** {date}\n");
    s += &format!("- **Энкодер:** {}\n", r.encoder);
    s += &r.budget;
    s += "- Одно ядро с якорями из `config/` и один энкодер на все корпуса; между корпусами — простой, конец сессии (сон, отдых, пробуждение).\n";
    s += &format!(
        "- **Подача:** {} узлов на тик; путь — {}; простой после корпуса — {} тиков.\n",
        cfg.nodes_per_tick,
        if cfg.slow_path { "медленный (маршрутизация, ткач)" } else { "дверь (process_command)" },
        cfg.idle_ticks
    );
    s += "- Корпус сущности — тот, где она пришла впервые.\n";
    if r.is_sieve {
        s += "- Общие символы (пробел, знаки, латиница) приходят с первым корпусом: на сите «знакомы по прежним» — это общие символы, не общий смысл.\n";
    } else {
        s += "- Байты нижнего уровня общие у всех корпусов; знакомство по смыслу — составные узлы, знакомые по прежним корпусам. «Собраны из частей прежних» — новые в корпусе узлы, хотя бы одна составная часть которых (не байт) пришла из прежнего корпуса: связь «часть → целое» между корпусами. «Прежних составных в деле» — различные составные узлы прежних корпусов, вошедшие частью в узлы этого. «Знакомы по прежним» у axmg считает только узлы, поданные заново (рождённые или встречи свёртки); знакомый узел внутри нового целого виден как часть, а не как повторная подача.\n";
    }
    s += "- Кадр ткача — сущность-голова и её точки ролей: куда она легла в восьми доменах (точка — «домен + позиция»). Сущности, легшие в одну точку, — соседи по осям домена. Связь между корпусами здесь — общая точка у кадров, чьи головы пришли из разных корпусов.\n\n";

    s += "## По корпусам\n\n";
    s += "| # | корпус | размер | различных | знакомы по прежним | из них составных | новых | собраны из частей прежних | прежних составных в деле | кадров родилось | голова из прежних | общая точка с другим корпусом | реактиваций | Сутра после сна | приёмная после сна | снов | отказов | брошено | с |\n";
    s += "|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|\n";
    for (i, t) in r.steps.iter().enumerate() {
        s += &format!(
            "| {} | {} | {:.2} МБ | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {:.1} |\n",
            i + 1,
            t.name,
            t.bytes as f64 / 1_048_576.0,
            t.distinct,
            t.known_before,
            t.known_before_composite,
            t.distinct - t.known_before,
            t.parts_from_earlier,
            t.earlier_reused,
            t.frames_born,
            t.frames_old_head,
            t.frames_shared_point,
            t.reactivations,
            t.sutra_after_sleep,
            t.receiving_after_sleep,
            t.sleeps,
            t.refused,
            t.dropped,
            t.secs
        );
    }
    s += "\n«Реактивация» — ткач снова собрал узор, кадр которого уже есть.\n\n";
    if let Some(t) = r.steps.iter().find(|t| t.stopped.is_some()) {
        let (why, at) = t.stopped.as_ref().expect("есть");
        s += &format!(
            "**Накопление остановлено на корпусе {}, байт {} из {}.** {}. Следующие корпуса не подавались.\n\n",
            t.name, at, t.bytes, why
        );
    }

    s += "## Кадры в конце\n\n";
    s += &format!(
        "Кадров всего {}, без участников {}, различных точек ролей у всех кадров {}.\n\n",
        r.frames_total,
        r.frames_without_participants,
        r.points_by_corpus_count.values().sum::<usize>()
    );
    s += "Точки ролей по числу корпусов, чьи сущности в них легли:\n\n| корпусов | точек |\n|---|---|\n";
    for (n, c) in &r.points_by_corpus_count {
        s += &format!("| {n} | {c} |\n");
    }
    if !r.pairs.is_empty() {
        s += "\nПары корпусов, сведённые общими точками ролей:\n\n| корпус | корпус | общих точек |\n|---|---|---|\n";
        let mut pairs: Vec<_> = r.pairs.iter().collect();
        pairs.sort_by(|a, b| b.1.cmp(a.1));
        for ((i, j), c) in pairs.into_iter().take(20) {
            s += &format!("| {} | {} | {} |\n", r.steps[*i].name, r.steps[*j].name, c);
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accumulate_counts_what_earlier_corpora_brought() {
        let corpora = vec![
            ("один".to_string(), "абв абв абв ".repeat(30).into_bytes()),
            ("два".to_string(), "абв где абв где ".repeat(30).into_bytes()),
        ];
        let cfg = RunAConfig { slow_path: true, ..Default::default() };
        let r = run_accumulate(Port::bare().with_slow_path(true), &corpora, &cfg, Encoder::sieve());
        assert_eq!(r.steps.len(), 2);
        assert_eq!(r.steps[0].known_before, 0);
        assert_eq!(r.steps[0].distinct, 4); // а б в пробел
        assert_eq!(r.steps[1].distinct, 7); // а б в г д е пробел
        assert_eq!(r.steps[1].known_before, 4);
        assert_eq!(r.steps.iter().map(|t| t.dropped).sum::<u64>(), 0);
        assert!(r.steps[0].frames_born > 0, "медленный путь с простоем рождает кадры");
        assert_eq!(r.frames_without_participants, 0, "связи кадров переживают сверку и сон");
        let report = render_accumulate("сегодня", &cfg, &r);
        assert!(report.contains("## По корпусам") && report.contains("## Кадры в конце"));
    }

    #[test]
    fn axmg_accumulation_finds_composites_shared_between_corpora() {
        let corpora = vec![
            ("один".to_string(), "the quick brown fox jumps over the lazy dog. ".repeat(20).into_bytes()),
            ("два".to_string(), "a lazy dog sleeps; the quick brown fox runs. ".repeat(20).into_bytes()),
            ("три".to_string(), "один два три четыре пять ".repeat(20).into_bytes()),
        ];
        let cfg = RunAConfig::default();
        let r = run_accumulate(Port::bare(), &corpora, &cfg, Encoder::axmg());
        assert_eq!(r.steps[0].known_before, 0);
        assert!(r.steps[1].parts_from_earlier > 0, "новое целое из старой части");
        assert!(r.steps[1].earlier_reused > 0, "общие слова — прежние составные в деле");
        assert_eq!(r.steps[2].earlier_reused, 0, "другой алфавит — общих составных нет");
        assert!(r.steps.iter().all(|t| t.stopped.is_none() && t.dropped == 0));
    }
}
