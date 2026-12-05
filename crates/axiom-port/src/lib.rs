// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2024-2026 Chernov Denys
//
// Порт Аксиома — внешняя сторона двери приёмной (docs/specs/spec-port.md,
// crates/axiom-runtime/src/receiving/PASSPORT.md). Паспорт: PASSPORT.md рядом.
//
// Энкодер даёт узлы, порт собирает из них команду UCL `InjectNode` и отдаёт ядру
// прямым вызовом, без шлюза. Внутренности ядра (реестр, домены, поля токена)
// наружу не выходят — только узлы, тики и вид.

use axiom_runtime::{AxiomEngine, SleepTransfer, SourceKind};
use axiom_ucl::{fatigue, node_answer, node_flags, InjectNodePayload, OpCode, UclCommand};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

pub use axiom_config::{BudgetSetting, MemoryConfig};
pub use axiom_runtime::DreamPhaseState;
pub use axiom_ucl::node_kind;

/// Версия порта.
pub const PORT_VERSION: &str = "0.1.0";

/// Узел от энкодера.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Node {
    /// Вид источника (`node_kind::*`).
    pub kind: u8,
    /// Ключ узла у энкодера (хеш, код символа).
    pub key: u64,
    /// Полка — уровень узла у энкодера (0 — первая).
    pub shelf: u8,
    /// Вес — счётчик энкодера.
    pub weight: u32,
    /// До двух частей — ключи уже пришедших узлов того же вида.
    pub parts: [Option<u64>; 2],
    /// Подсказка позиции, если энкодер знает место.
    pub position: Option<[i16; 3]>,
    /// Место во входном потоке (байты).
    pub stream_offset: u64,
    /// Пометка «безопасность».
    pub safety: bool,
}

impl Node {
    /// Команда `InjectNode` (раскладка — spec-port §5).
    pub fn to_command(&self) -> UclCommand {
        let parts: Vec<u64> = self.parts.iter().flatten().copied().collect();
        let mut flags = 0;
        if self.position.is_some() {
            flags |= node_flags::HAS_POSITION;
        }
        if self.safety {
            flags |= node_flags::SAFETY;
        }
        let payload = InjectNodePayload {
            kind: self.kind,
            shelf: self.shelf,
            part_count: parts.len() as u8,
            flags,
            weight: self.weight,
            key: self.key,
            part1: parts.first().copied().unwrap_or(0),
            part2: parts.get(1).copied().unwrap_or(0),
            position: self.position.unwrap_or([0, 0, 0]),
            domain_id: 0,
            stream_offset: self.stream_offset,
        };
        UclCommand::new(OpCode::InjectNode, 100, 100, 0).with_payload(&payload)
    }
}

/// Режим усталости приёмной (из ответа двери).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Fatigue {
    Rested,
    Tired,
    Sleepy,
    Reserve,
}

impl Fatigue {
    fn from_byte(b: u8) -> Self {
        match b {
            fatigue::TIRED => Fatigue::Tired,
            fatigue::SLEEPY => Fatigue::Sleepy,
            fatigue::RESERVE => Fatigue::Reserve,
            _ => Fatigue::Rested,
        }
    }
}

/// Сутра по ключам одного вида (`Port::sutra_links`).
#[derive(Debug, Clone, Default)]
pub struct SutraLinks {
    /// Ключи, чьи сущности лежат в Сутре.
    pub in_sutra: HashSet<u64>,
    /// Часть → целые, в которые она входит (обе в Сутре).
    pub wholes: HashMap<u64, Vec<u64>>,
}

/// Ответ двери на узел.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Answer {
    /// Номер узла.
    pub id: u32,
    /// Узел новый (иначе — уже был).
    pub new: bool,
    /// Режим приёмной после приёма.
    pub fatigue: Fatigue,
}

/// Громкий отказ двери.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// Запас приёмной — только «безопасность».
    Tired,
    /// Приёмная полна или бюджет памяти исчерпан.
    Full,
    /// Сплю: во сне внешний поток не пишется.
    Asleep,
    /// Вид узла не принимается снаружи.
    Invalid,
    /// Другой отказ ядра (код).
    Other(u16),
}

/// Вид: что видно снаружи — счётчики и состояние.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct View {
    pub port_version: &'static str,
    pub memory_format: &'static str,
    /// Строки реестра по видам источника.
    pub registry_by_kind: BTreeMap<String, usize>,
    /// Токены по доменам (номер домена → число).
    pub tokens_by_domain: BTreeMap<u16, usize>,
    /// Сущностей в приёмной.
    pub receiving: usize,
    /// Состояние сна.
    pub sleep_state: DreamPhaseState,
    /// Снов всего.
    pub sleeps: u64,
    /// Итог последнего переноса сном.
    pub last_transfer: Option<SleepTransfer>,
    /// Тиков прожито.
    pub ticks: u64,
    /// Бюджет памяти ядра, байт (`config/memory.yaml`); `None` — бюджета нет.
    pub memory_budget: Option<u64>,
    /// Ёмкость Сутры: мест для токенов и для связей.
    pub sutra_capacity: (usize, usize),
}

/// Кадр, как его видно снаружи: номер и участники (номера узлов).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrameView {
    pub id: u32,
    /// Номера участников по связям ролей кадра в опыте и Сутре, по возрастанию, без повторов.
    pub participants: Vec<u32>,
}

/// Порт: держит ядро и говорит с ним только узлами, тиками и видом.
pub struct Port {
    engine: AxiomEngine,
    /// Узел идёт и медленным путём (маршрутизация, ткач кадров) — дорого.
    slow_path: bool,
}

impl Port {
    /// Ядро с якорями из `config_dir` (папка `config/` репозитория).
    pub fn new(config_dir: &Path) -> Result<Self, String> {
        let anchors = axiom_config::AnchorSet::load(config_dir).map_err(|e| format!("якоря: {e:?}"))?;
        let memory = axiom_config::MemoryConfig::load(config_dir)?;
        let mut engine = AxiomEngine::new();
        engine.inject_anchor_tokens(&anchors);
        engine.apply_memory_config(&memory);
        Ok(Self { engine, slow_path: false })
    }

    /// Бюджет памяти и доли Сутры (по умолчанию — из `config/memory.yaml` в `new`).
    pub fn with_memory(mut self, cfg: &axiom_config::MemoryConfig) -> Self {
        self.engine.apply_memory_config(cfg);
        self
    }

    /// Чистое ядро без якорей (тесты).
    pub fn bare() -> Self {
        Self { engine: AxiomEngine::new(), slow_path: false }
    }

    /// Узлы — и медленным путём (маршрутизация по доменам, ткач кадров).
    pub fn with_slow_path(mut self, on: bool) -> Self {
        self.slow_path = on;
        self
    }

    /// Отдать узел ядру.
    pub fn node(&mut self, n: &Node) -> Result<Answer, (Refusal, Fatigue)> {
        let cmd = n.to_command();
        let r = if self.slow_path {
            self.engine.process_and_observe(&cmd).ucl_result
        } else {
            self.engine.process_command(&cmd)
        };
        let fat = Fatigue::from_byte(node_answer::fatigue(&r.reserved));
        match r.error_code {
            0 => {
                let (id, flag) = node_answer::read(&r.reserved);
                Ok(Answer { id, new: flag == node_answer::NEW, fatigue: fat })
            }
            1005 => Err((Refusal::Tired, fat)),
            1006 => Err((Refusal::Full, fat)),
            1007 => Err((Refusal::Asleep, fat)),
            1004 => Err((Refusal::Invalid, fat)),
            c => Err((Refusal::Other(c), fat)),
        }
    }

    /// Прожить `n` тиков.
    pub fn tick(&mut self, n: u32) {
        let cmd = UclCommand::new(OpCode::TickForward, 0, 100, 0);
        for _ in 0..n {
            self.engine.process_command(&cmd);
        }
    }

    /// Состояние сна.
    pub fn sleep_state(&self) -> DreamPhaseState {
        self.engine.sleep_state()
    }

    /// Конец сессии: сон, отдых, пробуждение обычным порядком.
    pub fn end_session(&mut self) {
        self.engine.end_session();
    }

    /// Перед выключением: сон до конца, без отдыха.
    pub fn sleep_before_shutdown(&mut self, max_ticks: u32) -> Option<SleepTransfer> {
        self.engine.sleep_before_shutdown(max_ticks)
    }

    /// Вид: счётчики и состояние.
    pub fn view(&self) -> View {
        let mut registry_by_kind = BTreeMap::new();
        for row in self.engine.receiving().registry().rows() {
            *registry_by_kind.entry(format!("{:?}", row.kind)).or_insert(0) += 1;
        }
        let tokens_by_domain: BTreeMap<u16, usize> =
            self.engine.ashti.all_states().into_iter().map(|(id, st)| (id, st.token_count())).collect();
        View {
            port_version: PORT_VERSION,
            memory_format: axiom_persist::FORMAT_VERSION,
            registry_by_kind,
            tokens_by_domain,
            receiving: self.engine.receiving().len(),
            sleep_state: self.engine.sleep_state(),
            sleeps: self.engine.dream_phase_stats.total_sleeps,
            last_transfer: self.engine.last_sleep_transfer(),
            ticks: self.engine.tick_count,
            memory_budget: self.engine.memory_budget().map(|b| b.budget),
            sutra_capacity: (self.engine.sutra_capacity(), self.engine.sutra_connection_capacity()),
        }
    }

    /// Кадры уровня и их участники (связи от якоря кадра в опыте и в Сутре).
    pub fn frames(&self) -> Vec<FrameView> {
        let mut frames: BTreeMap<u32, std::collections::BTreeSet<u32>> = self
            .engine
            .receiving()
            .registry()
            .rows()
            .into_iter()
            .filter(|r| r.kind == SourceKind::Frame)
            .map(|r| (r.id, Default::default()))
            .collect();
        for d in self.engine.snapshot().domains {
            if d.domain_id != 100 && d.domain_id != 109 {
                continue;
            }
            for c in &d.connections {
                if let Some(set) = frames.get_mut(&c.source_id) {
                    if c.target_id != c.source_id {
                        set.insert(c.target_id);
                    }
                }
            }
        }
        frames
            .into_iter()
            .map(|(id, set)| FrameView { id, participants: set.into_iter().collect() })
            .collect()
    }

    /// Сутра по ключам одного вида (только чтение): какие ключи лежат в Сутре и
    /// связи «часть → целое» между ними. Текста в Сутре нет — ключи разворачивает
    /// в текст тот, кто их выдал (энкодер).
    pub fn sutra_links(&self, kind: u8) -> SutraLinks {
        let want = match kind {
            node_kind::AXMG => SourceKind::Axmg,
            node_kind::MAYA_UP => SourceKind::MayaUp,
            node_kind::MAYA_DOWN => SourceKind::MayaDown,
            node_kind::EXTERNAL => SourceKind::External,
            _ => return SutraLinks::default(),
        };
        let key_of: HashMap<u32, u64> = self
            .engine
            .receiving()
            .registry()
            .rows()
            .into_iter()
            .filter(|r| r.kind == want)
            .map(|r| (r.id, r.key))
            .collect();
        let mut out = SutraLinks::default();
        let sutra = self.engine.ashti.level_id() * 100;
        for (id, st) in self.engine.ashti.all_states() {
            if id != sutra {
                continue;
            }
            for t in st.tokens.iter() {
                if let Some(&k) = key_of.get(&t.sutra_id) {
                    out.in_sutra.insert(k);
                }
            }
            for c in st.connections.iter() {
                if c.link_type >> 8 != axiom_runtime::LINK_PART_OF >> 8 {
                    continue;
                }
                if let (Some(&part), Some(&whole)) = (key_of.get(&c.source_id), key_of.get(&c.target_id)) {
                    out.wholes.entry(part).or_default().push(whole);
                }
            }
        }
        out
    }

    /// Ядро — для замеров стенда, которым мало вида (только чтение).
    pub fn engine(&self) -> &AxiomEngine {
        &self.engine
    }

    /// Ядро для настройки (ёмкость приёмной, расписание тиков).
    pub fn engine_mut(&mut self) -> &mut AxiomEngine {
        &mut self.engine
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(key: u64) -> Node {
        Node { kind: node_kind::EXTERNAL, key, weight: 1, ..Default::default() }
    }

    #[test]
    fn inject_node_payload_round_trip() {
        let node = Node {
            kind: node_kind::AXMG,
            key: 0xDEAD_BEEF_0102_0304,
            shelf: 3,
            weight: 77,
            parts: [Some(5), Some(6)],
            position: Some([1, -2, 3]),
            stream_offset: 123_456,
            safety: true,
        };
        let cmd = node.to_command();
        let p = &cmd.payload;
        assert_eq!(p[0], node_kind::AXMG);
        assert_eq!(p[1], 3);
        assert_eq!(p[2], 2);
        assert_eq!(p[3], node_flags::HAS_POSITION | node_flags::SAFETY);
        assert_eq!(u32::from_le_bytes(p[4..8].try_into().unwrap()), 77);
        assert_eq!(u64::from_le_bytes(p[8..16].try_into().unwrap()), node.key);
        assert_eq!(u64::from_le_bytes(p[16..24].try_into().unwrap()), 5);
        assert_eq!(u64::from_le_bytes(p[24..32].try_into().unwrap()), 6);
        assert_eq!(i16::from_le_bytes(p[34..36].try_into().unwrap()), -2);
        assert_eq!(u64::from_le_bytes(p[40..48].try_into().unwrap()), 123_456);
    }

    #[test]
    fn same_node_twice_same_id_not_new() {
        let mut port = Port::bare();
        let a = port.node(&n(42)).unwrap();
        let b = port.node(&n(42)).unwrap();
        assert!(a.new && !b.new);
        assert_eq!(a.id, b.id);
    }

    #[test]
    fn parts_become_connections() {
        let mut port = Port::bare();
        let a = port.node(&n(1)).unwrap().id;
        let b = port.node(&n(2)).unwrap().id;
        let whole = Node { parts: [Some(1), Some(2)], ..n(3) };
        let c = port.node(&whole).unwrap().id;
        let maya = port.engine().snapshot().domains.into_iter().find(|d| d.domain_id == 110).unwrap();
        let mut links: Vec<u32> = maya
            .connections
            .iter()
            .filter(|l| l.target_id == c && (l.link_type >> 8) == 0x06)
            .map(|l| l.source_id)
            .collect();
        links.sort();
        assert_eq!(links, vec![a, b]);
    }

    #[test]
    fn sutra_links_show_confirmed_parts_and_wholes() {
        let mut port = Port::bare();
        let whole = Node { parts: [Some(1), Some(2)], ..n(3) };
        for _ in 0..2 {
            port.node(&n(1)).unwrap();
            port.node(&n(2)).unwrap();
            port.node(&whole).unwrap();
            port.node(&n(4)).unwrap();
            port.tick(1);
        }
        port.node(&n(5)).unwrap(); // один раз — не подтверждён
        port.sleep_before_shutdown(100_000);
        let s = port.sutra_links(node_kind::EXTERNAL);
        for k in [1, 2, 3, 4] {
            assert!(s.in_sutra.contains(&k), "ключ {k} в Сутре");
        }
        assert!(!s.in_sutra.contains(&5), "разовый отпущен");
        assert_eq!(s.wholes.get(&1), Some(&vec![3]));
        assert_eq!(s.wholes.get(&2), Some(&vec![3]));
        assert!(s.wholes.get(&3).is_none());
        assert!(port.sutra_links(node_kind::AXMG).in_sutra.is_empty(), "другой вид — пусто");
    }

    #[test]
    fn capacity_refusal_is_loud() {
        let mut port = Port::bare();
        port.engine_mut().set_receiving_capacity(10);
        for k in 1..=9 {
            port.node(&n(k)).unwrap();
        }
        assert_eq!(port.node(&n(10)), Err((Refusal::Tired, Fatigue::Reserve)));
        let mut safe = n(10);
        safe.safety = true;
        assert!(port.node(&safe).is_ok());
        safe.key = 11;
        assert_eq!(port.node(&safe).unwrap_err().0, Refusal::Full);
    }

    #[test]
    fn same_stream_twice_same_view() {
        let run = || {
            let mut port = Port::bare();
            for k in [3u64, 1, 4, 1, 5, 9, 2, 6, 5, 3, 5] {
                port.node(&n(k)).unwrap();
                port.tick(1);
            }
            port.view()
        };
        assert_eq!(run(), run());
    }

    #[test]
    fn frames_show_their_participants() {
        let mut port = Port::bare().with_slow_path(true);
        let mut ids = std::collections::BTreeSet::new();
        for k in [1u64, 2, 3, 1, 2, 3, 4, 1, 2].iter().cycle().take(300) {
            ids.insert(port.node(&n(*k)).unwrap().id);
            port.tick(1);
        }
        port.tick(60);
        let frames = port.frames();
        assert!(!frames.is_empty(), "медленный путь с простоем рождает кадры");
        for f in &frames {
            assert!(!f.participants.is_empty(), "у кадра есть участники");
            assert!(f.participants.windows(2).all(|w| w[0] < w[1]));
        }
        assert!(frames.iter().flat_map(|f| &f.participants).any(|p| ids.contains(p)), "участники — узлы входа");
    }

    #[test]
    fn view_reports_versions() {
        let v = Port::bare().view();
        assert_eq!(v.port_version, PORT_VERSION);
        assert_eq!(v.memory_format, axiom_persist::FORMAT_VERSION);
    }

    #[test]
    fn sutra_capacity_follows_the_memory_budget() {
        let bare = Port::bare().view();
        assert_eq!(bare.memory_budget, None, "без бюджета");
        let cfg = MemoryConfig { budget: BudgetSetting::Bytes(64 << 20), sutra_tokens_pct: 20, sutra_links_pct: 40 };
        let v = Port::bare().with_memory(&cfg).view();
        assert_eq!(v.memory_budget, Some(64 << 20));
        // 64 МБ: 20 % / 64 байта и 40 % / 64 байта
        let per_pct = (64u64 << 20) / 100;
        assert_eq!(v.sutra_capacity, ((per_pct * 20 / 64) as usize, (per_pct * 40 / 64) as usize));
        assert_ne!(v.sutra_capacity, bare.sutra_capacity);
        let off = Port::bare().with_memory(&MemoryConfig::default()).view();
        assert_eq!(off.sutra_capacity, bare.sutra_capacity, "off — фабричная ёмкость");
    }

    #[test]
    fn full_budgeted_sutra_still_refuses_loudly() {
        // Крошечный бюджет: Сутре мало мест; сон не переносит лишнее — отказ виден в итоге.
        let cfg = MemoryConfig { budget: BudgetSetting::Bytes(1 << 20), sutra_tokens_pct: 1, sutra_links_pct: 1 };
        let mut p = Port::bare().with_memory(&cfg);
        let cap = p.view().sutra_capacity.0;
        for round in 0..2 {
            for k in 0..(cap as u64 + 50) {
                let _ = p.node(&n(1000 + k));
                if round == 0 && k % 64 == 0 {
                    p.tick(1);
                }
            }
        }
        p.sleep_before_shutdown(100_000);
        let v = p.view();
        assert!(v.tokens_by_domain[&100] <= cap);
        assert!(v.last_transfer.is_some_and(|t| t.refused > 0) || v.receiving > 0, "лишнее не молча пропало");
    }
}
