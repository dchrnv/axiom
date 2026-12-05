// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2024-2026 Chernov Denys
//
// Прогон A — Аксиом на сырых корпусах (stand/PASSPORT.md). Корпус идёт через
// сито юникода и порт; стенд считает, что видно снаружи: новые сущности по
// порциям, отказы двери, сны и переносы, размеры приёмной и Сутры, скорость.

use crate::encoder::{is_bad_byte, AxmgStats, Encoder};
use axiom_port::{Answer, Node, Port, Refusal, View};
use std::collections::{BTreeMap, HashMap};
use std::time::Instant;

/// Домен Сутры.
const SUTRA: u16 = 100;

/// Простой после подачи: три просмотра ткача кадров (просмотр раз в 20 тиков,
/// кадр — группа связей, простоявшая 3 просмотра). Без него узоры конца корпуса
/// не успевают стать кадрами, а малый корпус (MIDI, 40 тиков подачи) — ни один.
pub const IDLE_TICKS: u32 = 60;

/// Настройки прогона A.
#[derive(Debug, Clone)]
pub struct RunAConfig {
    /// Сколько узлов на один тик.
    pub nodes_per_tick: u32,
    /// На сколько порций делить корпус для кривой роста.
    pub portions: usize,
    /// Узлы идут и медленным путём (маршрутизация, ткач).
    pub slow_path: bool,
    /// Сколько тиков ждать после отказа, прежде чем бросить узел.
    pub max_wait_ticks: u32,
    /// Тиков простоя после подачи, до сна перед выключением.
    pub idle_ticks: u32,
}

impl Default for RunAConfig {
    fn default() -> Self {
        Self { nodes_per_tick: 64, portions: 10, slow_path: false, max_wait_ticks: 10_000, idle_ticks: IDLE_TICKS }
    }
}

/// Отказы двери: первый отказ на узел, по видам.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Refusals {
    pub tired: u64,
    pub full: u64,
    pub asleep: u64,
    pub other: u64,
}

impl Refusals {
    fn count(&mut self, r: Refusal) {
        match r {
            Refusal::Tired => self.tired += 1,
            Refusal::Full => self.full += 1,
            Refusal::Asleep => self.asleep += 1,
            _ => self.other += 1,
        }
    }
    pub fn total(&self) -> u64 {
        self.tired + self.full + self.asleep + self.other
    }
}

/// Срез в конце порции.
#[derive(Debug, Clone)]
pub struct Portion {
    /// Сколько кусков сита пройдено к концу порции.
    pub pieces: u64,
    /// Новых сущностей в этой порции (ответ двери NEW).
    pub new: u64,
    /// Различных ключей впервые в этой порции (считает стенд).
    pub first_seen: u64,
    pub receiving: usize,
    pub sutra: usize,
    pub sleeps: u64,
    pub ticks: u64,
}

/// Итог по одному корпусу.
#[derive(Debug, Clone)]
pub struct CorpusResult {
    pub name: String,
    /// Описание энкодера для отчёта.
    pub encoder: &'static str,
    /// Счётчики axmg, если энкодер — axmg.
    pub axmg: Option<AxmgStats>,
    /// Различных ключей по полкам.
    pub by_shelf: BTreeMap<u8, u64>,
    pub bytes: usize,
    /// Узлов подано, кроме байтов вне UTF-8 (у сита — символов).
    pub chars: u64,
    /// Байтов вне UTF-8 (только сито).
    pub bad_bytes: u64,
    /// Ответов NEW всего.
    pub new_total: u64,
    /// Различных ключей в корпусе.
    pub distinct: u64,
    /// Узлов, получивших отказ хотя бы раз.
    pub refused_nodes: u64,
    pub refusals: Refusals,
    /// Тиков ожидания после отказов.
    pub wait_ticks: u64,
    /// Узлов, брошенных после `max_wait_ticks`.
    pub dropped: u64,
    /// Подача остановлена: причина и байт корпуса.
    pub stopped: Option<(String, u64)>,
    pub secs: f64,
    pub curve: Vec<Portion>,
    /// Вид после последней порции, до сна перед выключением.
    pub view_fed: View,
    /// Вид после сна перед выключением.
    pub view_end: View,
}

impl CorpusResult {
    /// Кадров ткача (строки реестра вида Frame).
    pub fn frames(&self) -> usize {
        self.view_end.registry_by_kind.get("Frame").copied().unwrap_or(0)
    }

    /// Сущностей сита в Сутре: токены Сутры без якорей и кадров.
    pub fn corpus_in_sutra(&self) -> usize {
        let anchors = self.view_end.registry_by_kind.get("Anchor").copied().unwrap_or(0);
        sutra_of(&self.view_end).saturating_sub(anchors + self.frames())
    }

    pub fn nodes_per_sec(&self) -> f64 {
        if self.secs > 0.0 {
            (self.chars + self.bad_bytes) as f64 / self.secs
        } else {
            0.0
        }
    }
}

/// Сутра полна: последний сон не смог перенести часть сущностей. Подача дальше
/// только копит ожидание у двери, поэтому стенд останавливается и пишет, где.
pub fn sutra_full(port: &Port) -> Option<String> {
    let v = port.view();
    v.last_transfer.filter(|t| t.refused > 0).map(|t| {
        format!(
            "Сутра полна ({} токенов): сон не перенёс {} сущностей, приёмная {}",
            sutra_of(&v),
            t.refused,
            v.receiving
        )
    })
}

/// Что вышло с одним узлом у двери.
#[derive(Debug, Clone, Copy)]
pub struct Delivery {
    /// Ответ двери; `None` — узел брошен.
    pub answer: Option<Answer>,
    /// Узел получал отказ хотя бы раз.
    pub refused: bool,
    /// Первый отказ.
    pub first_refusal: Option<Refusal>,
    /// Тиков ожидания после отказов.
    pub waited: u32,
}

/// Отдать узел; на отказ «устала / полна / сплю» — прожить тик и повторить,
/// до `max_wait_ticks`. Прочий отказ — узел брошен сразу.
pub fn deliver(port: &mut Port, node: &Node, cfg: &RunAConfig) -> Delivery {
    let mut d = Delivery { answer: None, refused: false, first_refusal: None, waited: 0 };
    loop {
        match port.node(node) {
            Ok(a) => {
                d.answer = Some(a);
                return d;
            }
            Err((r, _)) => {
                if !d.refused {
                    d.refused = true;
                    d.first_refusal = Some(r);
                }
                if matches!(r, Refusal::Invalid | Refusal::Other(_)) || d.waited >= cfg.max_wait_ticks {
                    return d;
                }
                port.tick(1);
                d.waited += 1;
            }
        }
    }
}

/// Строка отчёта: бюджет памяти и ёмкость Сутры.
pub fn budget_line(v: &View) -> String {
    let (t, c) = v.sutra_capacity;
    match v.memory_budget {
        Some(b) => format!(
            "- **Бюджет памяти:** {} МБ (`config/memory.yaml`); Сутре мест {t}, связей {c}.\n",
            b >> 20
        ),
        None => format!("- **Бюджет памяти:** нет; Сутра фабричная — мест {t}, связей {c}.\n"),
    }
}

fn sutra_of(v: &View) -> usize {
    v.tokens_by_domain.get(&SUTRA).copied().unwrap_or(0)
}

/// Прогнать один корпус через свежее ядро и свежий энкодер.
pub fn run_corpus(mut port: Port, name: &str, bytes: &[u8], cfg: &RunAConfig, mut enc: Encoder) -> CorpusResult {
    let started = Instant::now();
    let total = bytes.len().max(1);
    let portion_bytes = total.div_ceil(cfg.portions.max(1));
    let mut next_cut = portion_bytes;

    let mut seen: HashMap<u64, u8> = HashMap::new();
    let (mut chars, mut bad, mut new_total, mut sent) = (0u64, 0u64, 0u64, 0u64);
    let (mut refused_nodes, mut wait_ticks, mut dropped) = (0u64, 0u64, 0u64);
    let mut refusals = Refusals::default();
    let (mut p_new, mut p_first) = (0u64, 0u64);
    let mut curve = Vec::new();

    let mut cut = |port: &Port, pieces: u64, p_new: &mut u64, p_first: &mut u64| {
        let v = port.view();
        curve.push(Portion {
            pieces,
            new: *p_new,
            first_seen: *p_first,
            receiving: v.receiving,
            sutra: sutra_of(&v),
            sleeps: v.sleeps,
            ticks: v.ticks,
        });
        *p_new = 0;
        *p_first = 0;
    };

    let mut stopped = None;
    enc.each(bytes, |node: &Node| {
        let off = node.stream_offset as usize;
        while off >= next_cut {
            cut(&port, chars + bad, &mut p_new, &mut p_first);
            next_cut += portion_bytes;
        }
        if is_bad_byte(node) {
            bad += 1;
        } else {
            chars += 1;
        }
        if seen.insert(node.key, node.shelf).is_none() {
            p_first += 1;
        }
        let d = deliver(&mut port, node, cfg);
        if let Some(r) = d.first_refusal {
            refused_nodes += 1;
            refusals.count(r);
            if let Some(why) = sutra_full(&port) {
                stopped = Some((why, node.stream_offset));
            }
        }
        wait_ticks += d.waited as u64;
        match d.answer {
            Some(a) if a.new => {
                new_total += 1;
                p_new += 1;
            }
            Some(_) => {}
            None => dropped += 1,
        }
        sent += 1;
        if sent % cfg.nodes_per_tick.max(1) as u64 == 0 {
            port.tick(1);
        }
        stopped.is_none()
    });
    port.tick(cfg.idle_ticks);
    cut(&port, chars + bad, &mut p_new, &mut p_first);
    let secs = started.elapsed().as_secs_f64();

    let view_fed = port.view();
    port.sleep_before_shutdown(1_000_000);
    let view_end = port.view();

    let mut by_shelf = BTreeMap::new();
    for shelf in seen.values() {
        *by_shelf.entry(*shelf).or_insert(0) += 1;
    }
    let axmg = match &enc {
        Encoder::Axmg(a) => Some(a.stats),
        Encoder::Sieve => None,
    };
    CorpusResult {
        name: name.to_string(),
        encoder: enc.describe(),
        axmg,
        by_shelf,
        bytes: bytes.len(),
        chars,
        bad_bytes: bad,
        new_total,
        distinct: seen.len() as u64,
        refused_nodes,
        refusals,
        wait_ticks,
        dropped,
        stopped,
        secs,
        curve,
        view_fed,
        view_end,
    }
}

fn mb(bytes: usize) -> String {
    format!("{:.2} МБ", bytes as f64 / 1_048_576.0)
}

/// Отчёт прогона A (markdown).
pub fn render_report_a(date: &str, cfg: &RunAConfig, results: &[CorpusResult]) -> String {
    let mut s = String::new();
    s += if results.first().is_some_and(|r| r.axmg.is_some()) { "# Прогон B — Аксиом на корпусах через axmg\n\n" } else { "# Прогон A — Аксиом на сырых корпусах\n\n" };
    s += &format!("- **Дата:** {date}\n");
    if let Some(r) = results.first() {
        s += &format!("- **Порт:** {} · **формат памяти:** {}\n", r.view_end.port_version, r.view_end.memory_format);
        s += &budget_line(&r.view_end);
    }
    if let Some(r) = results.first() {
        s += &format!("- **Энкодер:** {}\n", r.encoder);
    }
    s += &format!(
        "- **Подача:** {} узлов на тик; путь — {}; ожидание после отказа — до {} тиков; простой после подачи — {} тиков.\n",
        cfg.nodes_per_tick,
        if cfg.slow_path { "медленный (маршрутизация, ткач)" } else { "дверь (process_command)" },
        cfg.max_wait_ticks,
        cfg.idle_ticks
    );
    s += "- Число кадров ткача зависит от плотности подачи: кадр — группа связей Майи, простоявшая 3 просмотра; чем реже узлы, тем больше промежуточных состояний успевают стать кадрами. Сравнивать кадры можно только при одной плотности.\n";
    s += "- Каждый корпус — свежее ядро с якорями из `config/`. В конце — сон перед выключением.\n\n";

    s += "## Итог\n\n";
    s += "| корпус | размер | узлов подано | из них байт вне UTF-8 | различных | ответов NEW | из них в Сутре | отпущено разовых | кадров ткача | отказов | брошено | снов | Сутра в конце | приёмная в конце | узлов/с |\n";
    s += "|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|\n";
    for r in results {
        s += &format!(
            "| {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {:.0} |\n",
            r.name,
            mb(r.bytes),
            r.chars + r.bad_bytes,
            r.bad_bytes,
            r.distinct,
            r.new_total,
            r.corpus_in_sutra(),
            r.distinct.saturating_sub(r.corpus_in_sutra() as u64),
            r.frames(),
            r.refused_nodes,
            r.dropped,
            r.view_end.sleeps,
            sutra_of(&r.view_end),
            r.view_end.receiving,
            r.nodes_per_sec()
        );
    }
    for r in results {
        if let Some((why, at)) = &r.stopped {
            s += &format!("\n**{}: подача остановлена на байте {} из {}.** {}.\n", r.name, at, r.bytes, why);
        }
    }
    s += "\n«Из них в Сутре» — различных сущностей корпуса, перенесённых сном в Сутру (токены Сутры без якорей и кадров). «Отпущено разовых» — остальные: сон отпустил их как неподтверждённые (встречены один раз). «Кадров ткача» — кадры, рождённые внутри уровня; есть только на медленном пути, сон переносит их в Сутру всегда. Номер отпущенной сущности остаётся в реестре; если она придёт снова, дверь ответит KNOWN, поэтому ответов NEW всегда столько же, сколько различных ключей.\n\n";

    for r in results {
        s += &format!("## {}\n\n", r.name);
        s += &format!(
            "Подано {} узлов за {:.1} с ({:.0} узлов/с), тиков {}. Отказы: усталость {}, полна {}, сон {}, прочие {}; тиков ожидания {}.\n\n",
            r.chars + r.bad_bytes,
            r.secs,
            r.nodes_per_sec(),
            r.view_fed.ticks,
            r.refusals.tired,
            r.refusals.full,
            r.refusals.asleep,
            r.refusals.other,
            r.wait_ticks
        );
        if let Some(a) = r.axmg {
            s += &format!(
                "axmg: оборотов {}, байтов нижнего уровня {}, рождённых узлов {}, встреч {}, наибольшая полка {}.\n\n",
                a.turns, a.leaves, a.born, a.meetings, a.max_shelf
            );
        }
        if r.by_shelf.len() > 1 {
            let rows: Vec<String> = r.by_shelf.iter().map(|(k, n)| format!("{k}: {n}")).collect();
            s += &format!("Различных по полкам: {}.\n\n", rows.join(", "));
        }
        s += "Кривая роста по порциям:\n\n";
        s += "| порция | пройдено кусков | NEW в порции | впервые в корпусе | приёмная | Сутра | снов | тиков |\n";
        s += "|---|---|---|---|---|---|---|---|\n";
        for (i, p) in r.curve.iter().enumerate() {
            s += &format!(
                "| {} | {} | {} | {} | {} | {} | {} | {} |\n",
                i + 1,
                p.pieces,
                p.new,
                p.first_seen,
                p.receiving,
                p.sutra,
                p.sleeps,
                p.ticks
            );
        }
        s += "\nПеред выключением:\n\n";
        s += &format!(
            "- до сна: приёмная {}, Сутра {}; после: приёмная {}, Сутра {}.\n",
            r.view_fed.receiving,
            sutra_of(&r.view_fed),
            r.view_end.receiving,
            sutra_of(&r.view_end)
        );
        if let Some(t) = r.view_end.last_transfer {
            s += &format!(
                "- последний перенос: перенесено {}, отпущено {}, отказано {}, прерван — {}.\n",
                t.moved,
                t.released,
                t.refused,
                if t.interrupted { "да" } else { "нет" }
            );
        }
        let rows: Vec<String> = r.view_end.registry_by_kind.iter().map(|(k, n)| format!("{k} {n}")).collect();
        s += &format!("- реестр по видам: {}.\n", rows.join(", "));
        let doms: Vec<String> = r.view_end.tokens_by_domain.iter().filter(|(_, n)| **n > 0).map(|(d, n)| format!("{d}: {n}")).collect();
        s += &format!("- токены по доменам: {}.\n\n", doms.join(", "));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_tail_lets_the_weaver_finish_a_small_corpus() {
        let text = "ab cd ab cd ef ab ".repeat(40);
        let frames = |idle| {
            let cfg = RunAConfig { slow_path: true, idle_ticks: idle, ..Default::default() };
            let port = Port::bare().with_slow_path(true);
            run_corpus(port, "мал", text.as_bytes(), &cfg, Encoder::sieve()).frames()
        };
        assert_eq!(frames(0), 0, "подача короче трёх просмотров — кадров нет");
        assert!(frames(IDLE_TICKS) > 0, "простой даёт ткачу досмотреть");
    }

    #[test]
    fn run_a_counts_new_and_distinct_on_a_small_text() {
        let text = "абракадабра abracadabra ".repeat(50);
        let cfg = RunAConfig { nodes_per_tick: 8, portions: 4, ..Default::default() };
        let r = run_corpus(Port::bare(), "мал", text.as_bytes(), &cfg, Encoder::sieve());
        assert_eq!(r.chars, text.chars().count() as u64);
        assert_eq!(r.bad_bytes, 0);
        assert_eq!(r.distinct, 11); // а б р к д a b r c d пробел
        assert!(r.new_total >= r.distinct);
        assert_eq!(r.dropped, 0);
        assert_eq!(r.curve.len(), 4);
        assert_eq!(r.curve.iter().map(|p| p.first_seen).sum::<u64>(), r.distinct);
        let report = render_report_a("сегодня", &cfg, &[r]);
        assert!(report.contains("## Итог") && report.contains("Кривая роста"));
    }
}
