// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2024-2026 Chernov Denys
//
// AxiomEngine — главный оркестратор: AshtiCore + Guardian
//
// Архитектура после введения AshtiCore:
//   AxiomEngine
//     ├── AshtiCore (11 доменов + Arbiter + Experience)
//     └── Guardian  (CODEX-валидация рефлексов)

use crate::adaptive::AdaptiveTickRate;
use crate::guardian::{Guardian, GuardianConfig, RoleStats};
use crate::orchestrator;
use crate::over_domain::{
    cluster_emergent_primitives, restore_frame_from_anchor, AdvisorySource, AxialEvaluator,
    ContextRecognizer, DreamCycle, DreamPhaseState, DreamPhaseStats, DreamProposalKind,
    DreamScheduler, FatigueSnapshot, FrameWeaver, GatewayPriority, NeuralAdvisor,
    OverDomainArbiter, OverDomainComponent, Sensorium, SensoriumView, SleepDecision, SleepTrigger,
    SleepTriggerKind, SubsystemCandidateStore, WakeReason, Waves, WavesView,
    WAVES_TICK_INTERVAL, WeaverId,
};
use crate::snapshot::{DomainSnapshot, EngineSnapshot};
use crate::receiving::{Fatigue, MemoryBudget, NoRoom, Receiving};
use crate::sutra_registry::{SharedSutraRegistry, SourceKind, SutraRegistry};
use axiom_config::DomainConfig;
use axiom_core::{Connection, Event, Token, FLAG_ACTIVE};
use axiom_domain::AshtiCore;
use axiom_experience::SubsystemId;
use axiom_genome::Genome;
use axiom_ucl::{
    flags as ucl_flags, ucl_preset_to_structural_role, BondTokensPayload, CommandStatus,
    InjectFrameAnchorPayload, InjectTokenPayload, OpCode, ReinforceFramePayload,
    SpawnDomainPayload, UclCommand, UclResult, UnfoldFramePayload,
};
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, OnceLock};

/// Имя домена по domain_id (используется в диагностике и broadcast-типах).
pub fn domain_name(id: u16) -> &'static str {
    match id % 100 {
        0 => "SUTRA",
        1 => "EXECUTION",
        2 => "SHADOW",
        3 => "CODEX",
        4 => "MAP",
        5 => "PROBE",
        6 => "LOGIC",
        7 => "DREAM",
        8 => "VOID",
        9 => "EXPERIENCE",
        10 => "MAYA",
        _ => "UNKNOWN",
    }
}

/// Ошибки инициализации AxiomEngine.
#[derive(Debug, Clone, PartialEq)]
pub enum AxiomError {
    /// GENOME не прошёл валидацию
    InvalidGenome(String),
}

impl std::fmt::Display for AxiomError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AxiomError::InvalidGenome(msg) => write!(f, "Invalid GENOME: {msg}"),
        }
    }
}

/// Коды ошибок UclResult
pub mod error_codes {
    /// Успешное выполнение команды
    pub const OK: u16 = 0;
    /// Домен не найден
    pub const DOMAIN_NOT_FOUND: u16 = 1001;
    /// Превышена ёмкость домена
    pub const CAPACITY_EXCEEDED: u16 = 1002;
    /// Недопустимый payload команды
    pub const INVALID_PAYLOAD: u16 = 1004;
    /// Приёмная устала: запас последних 10 % — только под «безопасность»
    pub const RECEIVING_TIRED: u16 = 1005;
    /// Приёмная полна: новое не принимается
    pub const RECEIVING_FULL: u16 = 1006;
    /// Сплю: во сне внешний поток не пишется (кроме пометки «безопасность»)
    pub const RECEIVING_ASLEEP: u16 = 1007;
    /// Arbiter не готов к обработке
    pub const ARBITER_NOT_READY: u16 = 2001;
    /// Нарушение правил CODEX Guardian
    pub const GUARDIAN_VIOLATION: u16 = 3001;
    /// Неизвестный OpCode команды
    pub const UNKNOWN_OPCODE: u16 = 9001;
}

/// Расписание периодических задач TickForward.
///
/// Каждое поле — интервал в тиках (0 = задача отключена).
/// Задача выполняется когда `tick_count % interval == 0`.
#[derive(Debug, Clone)]
pub struct TickSchedule {
    /// Адаптация порогов Guardian (default: 50)
    pub adaptation_interval: u32,
    /// GC следов Experience по causal horizon (default: 500)
    pub horizon_gc_interval: u32,
    /// Snapshot + pruning (default: 5000)
    pub snapshot_interval: u32,
    /// DREAM-предложения CODEX — только для OBS/тестов, в production = 0.
    /// N6: DREAM наступает по состоянию (idle), не по интервалу тиков.
    pub dream_interval: u32,
    /// Проверка TensionTrace (Cognitive Depth) (default: 10)
    pub tension_check_interval: u32,
    /// Проверка GoalPersistence (Cognitive Depth) (default: 10)
    pub goal_check_interval: u32,
    /// Shell reconcile (default: 200)
    pub reconcile_interval: u32,
    /// Subsystem gravity pass: Values pull/push + Abstractions pull (default: 500).
    /// 0 = отключено. Медленное смысловое смещение — не каждый тик.
    pub subsystem_gravity_interval: u32,
    /// Автосохранение состояния на диск (default: 0 = отключено).
    /// При ненулевом значении — сохраняет каждые N тиков.
    pub persist_check_interval: u32,
    /// Адаптивная частота тиков (Axiom Sentinel V1.0, Фаза 3).
    /// Управляет частотой главного цикла CliChannel при включённом adaptive mode.
    pub adaptive_tick: AdaptiveTickRate,
    /// Интервалы сканирования Weavers (WeaverId → тики между сканами).
    /// Пустой HashMap = все Weavers используют внутренний default.
    pub weaver_scan_intervals: HashMap<WeaverId, u32>,
    /// Интервалы проверки промоции Weavers (WeaverId → тики между проверками).
    /// Promotion check реже, чем scan (тяжёлая операция с вовлечением CODEX).
    pub weaver_promotion_intervals: HashMap<WeaverId, u32>,
    /// Порог давления памяти: при превышении — немедленный horizon GC минуя интервал (S2).
    /// 0 = отключено. Default: 1_932_735_283 (1.8 GiB).
    pub memory_pressure_threshold_bytes: u64,
    /// Включить приоритет семантических слоёв (S5). Default: false (обратная совместимость).
    /// При true: когда budget_used_fraction > 0.8, роли 4–8 пропускаются.
    pub enable_layer_priority: bool,
    /// Целевая длительность тика в наносекундах для TickBudget (S5).
    /// Default: 1_000_000 (1 ms = 1000 Hz max rate).
    pub target_tick_ns: u64,
    /// Очистка Майи: каждые N тиков отпускаются взгляды без внимания (default: 500;
    /// порядок 100–1000; 0 = отключено). docs/specs/spec-one-token.md, шаг 6.
    pub maya_cleanup_interval: u32,
    /// Проверка доступной памяти для приёмной: каждые N тиков, если бюджет задан
    /// (default: 500; 0 = отключено). docs/specs/spec-receiving.md §7.
    pub memory_check_interval: u32,
    /// Перенос сном: сущностей за тик сна (default: 64; 0 — всё за один тик).
    /// docs/specs/spec-sleep.md.
    pub sleep_transfer_batch: u32,
    /// Отдых после сна: k × время сна в тиках (default: 2; 0 — без отдыха).
    pub rest_factor: u32,
}

impl Default for TickSchedule {
    fn default() -> Self {
        Self {
            adaptation_interval: 50,
            horizon_gc_interval: 500,
            snapshot_interval: 5000,
            dream_interval: 0, // N6: DREAM по состоянию (idle), не по тику. Только OBS/тесты.

            tension_check_interval: 10,
            goal_check_interval: 10,
            reconcile_interval: 200,
            subsystem_gravity_interval: 500,
            persist_check_interval: 0,
            adaptive_tick: AdaptiveTickRate::default(),
            weaver_scan_intervals: HashMap::new(),
            weaver_promotion_intervals: HashMap::new(),
            memory_pressure_threshold_bytes: 1_932_735_283,
            enable_layer_priority: false,
            target_tick_ns: 1_000_000,
            maya_cleanup_interval: 500,
            memory_check_interval: 500,
            sleep_transfer_batch: 64,
            rest_factor: 2,
        }
    }
}

/// Где живёт сущность (`AxiomEngine::place_of`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// Истина уровня.
    Sutra,
    /// Новое до сна: сущность в приёмной (docs/specs/spec-receiving.md).
    Receiving,
    /// Сложившийся след (домен 9).
    Experience,
    /// Увидели (домен 10); живёт до очистки Майи.
    Maya,
    /// Токен есть только в точке ASHTI — вне цепочки Майя → опыт → Сутра.
    Elsewhere(u16),
    /// Токена нет: номер — только имя (связь роли, дилемма, след напряжения)
    /// или сущность отпущена.
    Nowhere,
}

/// Тип связи «часть → целое» (меронимия; архив `Connection v5.0`, семантические ядра:
/// 0x06 MERONYM, 0x07 HOLONYM — обратное чтение). Младший байт — номер части в узле.
pub const LINK_PART_OF: u16 = 0x0600;

/// Узел, принятый дверью приёмной: токен для маршрутизации и ответ (номер, признак).
/// Источник явного засыпания: конец сессии (spec-sleep.md).
pub const SESSION_END_SOURCE: u16 = 0xFFF0;
/// Источник явного засыпания: выключение — сон до конца, без отдыха.
pub const SHUTDOWN_SOURCE: u16 = 0xFFF1;

/// Итог переноса сном из приёмной в Сутру (spec-receiving §8).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SleepTransfer {
    /// Перенесено в Сутру (номер тот же).
    pub moved: u32,
    /// Отпущено разовых (номер остаётся в реестре).
    pub released: u32,
    /// Сутра не приняла — сущность осталась в приёмной.
    pub refused: u32,
    /// Команды цикла сна: выполнено.
    pub cycle_commands_ok: u32,
    /// Команды цикла сна: отказано ядром.
    pub cycle_commands_failed: u32,
    /// Перенос прерван сторожем; недоперенесённое осталось в приёмной.
    pub interrupted: bool,
}

struct AdmittedNode {
    token: Token,
    answer: (u32, u8),
    /// Режим усталости приёмной после приёма (`Fatigue as u8`).
    fatigue: u8,
}

/// Отказ при загрузке якоря: домен полон (ремонт Сутры).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AnchorRefusal {
    /// Домен, который отказал.
    pub domain_id: u16,
    /// Номер якоря из реестра Сутры.
    pub sutra_id: u32,
}

/// Отчёт `inject_anchor_tokens`: сколько якорей вошло и какие получили отказ.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AnchorLoadReport {
    pub injected: usize,
    pub refused: Vec<AnchorRefusal>,
}

/// AxiomEngine — центральный оркестратор всех компонентов AXIOM.
///
/// Содержит один уровень AshtiCore (11 доменов + Arbiter + Experience)
/// и Guardian для CODEX+GENOME-валидации рефлексов.
///
/// Axiom Sentinel V1.0: Hardware-Aware Topology.
/// При создании определяет число аппаратных потоков и создаёт `rayon::ThreadPool`
/// с `worker_count - 1` потоками (один резервируется под ОС/Gateway).
pub struct AxiomEngine {
    /// Genome — конституция системы (заморожена в Arc после boot)
    genome: Arc<Genome>,
    /// Фрактальный уровень Ashti_Core (11 доменов)
    pub ashti: AshtiCore,
    /// Guardian для проверки CODEX + GENOME
    pub guardian: Guardian,
    /// Накопленные события текущего шага
    pending_events: Vec<Event>,
    /// Глобальный COM-счётчик: монотонный источник event_id
    pub com_next_id: u64,
    /// Реестр Сутры уровня — единственное место выдачи sutra_id (AXMONE КТ1).
    /// Приёмная уровня: реестр номеров и сущности до сна (docs/specs/spec-receiving.md).
    receiving: Receiving,
    /// Очистка Майи: отпущено взглядов в последний раз и всего.
    maya_released_last: usize,
    maya_released_total: u64,
    /// Номер события на прошлой очистке Майи: взгляд, чьё последнее событие
    /// раньше этой отметки, за окно внимания не получил.
    maya_cleanup_mark: u64,
    /// Бюджет памяти приёмной; `None` — давление памяти не считается.
    memory_budget: Option<MemoryBudget>,
    /// Итог последнего переноса сном.
    last_sleep_transfer: Option<SleepTransfer>,
    /// Перенос текущего сна: идёт (накопленный итог) или нет.
    sleep_transfer_acc: Option<SleepTransfer>,
    /// Последний обработанный номер переноса текущего сна.
    sleep_transfer_cursor: u32,
    /// Событие переноса текущего сна (одно на сон).
    sleep_transfer_event: u64,
    /// Тик, до которого длится отдых.
    rest_until: u64,
    /// Сколько тиков длился последний сон (засыпание → конец переноса).
    last_sleep_ticks: u64,
    /// Монотонный счётчик тиков (TickForward)
    pub tick_count: u64,
    /// Расписание периодических задач
    pub tick_schedule: TickSchedule,
    /// Параметры адаптации Guardian (скорость обучения модели)
    pub guardian_config: GuardianConfig,
    /// Число аппаратных потоков, определённых при boot (available_parallelism).
    /// Минимум 1.
    pub worker_count: usize,
    /// Rayon ThreadPool для параллельных операций (фазы 2, 3 Sentinel).
    /// Размер пула = max(1, worker_count - 1). Разделяется через Arc (S0).
    pub thread_pool: Arc<rayon::ThreadPool>,
    /// Over-Domain компоненты (Guardians + Weavers).
    /// Создаются при boot после GUARDIAN, хранятся как trait objects.
    /// Конкретные Weavers (FrameWeaver) также хранятся по значению для weaver-specific API.
    pub over_domain_components: Vec<Box<dyn OverDomainComponent>>,
    /// FrameWeaver — хранится по значению (не через dyn) для доступа к drain_commands().
    pub frame_weaver: FrameWeaver,
    /// AxialEvaluator — оценивает Frame по осям X/Y/Z (tick=5).
    pub axial_evaluator: AxialEvaluator,
    /// ContextRecognizer — классифицирует активные подсистемы знания (tick=7).
    pub context_recognizer: ContextRecognizer,
    /// NeuralAdvisor — advisory-only советник, детектирует эмерджентные примитивы (tick=11).
    pub neural_advisor: NeuralAdvisor,
    /// OverDomainArbiter — слушает advisory-источники, действует по TrustConfig (tick=13).
    pub over_domain_arbiter: OverDomainArbiter,
    /// Текущее состояние DREAM-фазы (Wake / FallingAsleep / Dreaming / Waking).
    pub dream_phase_state: DreamPhaseState,
    /// Счётчики DREAM-фазы (дополняются в этапах 2–4).
    pub dream_phase_stats: DreamPhaseStats,
    /// Буфер Critical-приоритетных команд во время DREAMING.
    /// Тип: Vec<UclCommand> — прямая очередь UCL-команд (см. errata E1).
    pub(crate) dream_priority_buffer: VecDeque<UclCommand>,
    /// DreamScheduler — определяет когда переходить в DREAMING.
    pub dream_scheduler: DreamScheduler,
    /// DreamCycle — машина стадий сна (Stabilization → Processing → Consolidation).
    pub dream_cycle: DreamCycle,
    /// Значение causal horizon на предыдущем snapshot-тике (для delta).
    pub(crate) last_horizon_value: u64,
    /// Тик, когда был сделан предыдущий horizon snapshot.
    pub(crate) last_horizon_tick: u64,
    /// Триггер засыпания (сохраняется в FallingAsleep для передачи в DreamCycle).
    pub(crate) falling_asleep_trigger: Option<SleepTrigger>,
    /// Fatigue score в момент засыпания.
    pub(crate) falling_asleep_fatigue: u8,
    /// true — в этом тике был внешний ввод (InjectToken через process_and_observe).
    /// Сбрасывается в начале каждого handle_tick_forward.
    pub(crate) had_intake_this_tick: bool,
    /// Момент начала текущего тика для TickBudget (S5).
    pub(crate) tick_budget_start: std::time::Instant,
    /// Тик последней кристаллизации Frame (0 — ни одной).
    pub last_crystallization_tick: u64,
    /// Базовые счётчики FrameWeaver на момент начала сна (для вычисления дельты в DreamReport).
    pub(crate) fw_base_at_dream_start: (u64, u64, u64),
    /// Тик начала текущего/последнего dream-цикла.
    pub(crate) dream_started_at: u64,
    /// Последний завершённый dream-отчёт.
    pub last_dream_summary: Option<crate::broadcast::LastDreamSummary>,
    /// Shell-профили vocab-seed токенов (sutra_id → [L1..L8]).
    /// Заполняется в inject_anchor_tokens шаге 4. Используется FrameWeaver для
    /// shell-proximity и ContextRecognizer для shell-energy-bonus.
    pub shell_registry: HashMap<u32, [u8; 8]>,
    /// Средний Shell-профиль каждой подсистемы (computed from anchor YAML).
    /// Ключ = SubsystemId, значение = среднеарифметический shell [L1..L8].
    pub subsystem_shell_templates: HashMap<SubsystemId, [u8; 8]>,
    /// Окно совместной активации: sutra_id → тик последнего участия в Frame-кандидате.
    /// Используется для приоритизации DreamProposal (temporal co-activation).
    /// lineage_hash кандидата кадра → последний тик активности.
    pub(crate) co_activation_window: HashMap<u64, u64>,
    /// H1+H2: кандидаты в новые подсистемы (обнаруживаются в DREAM Phase).
    pub subsystem_candidate_store: SubsystemCandidateStore,
    /// Sensorium V1.0 — полный внутренний срез системы. Тикает последним.
    /// Только читает состояние через SensoriumView. GENOME-инвариант: &self навсегда.
    pub sensorium: Sensorium,
    /// Pending cross-modal bond events для axiom-node (CMB-TD-03).
    /// Заполняется в apply_dream_depth_update, дрейнируется в tick.rs.
    pub(crate) pending_cross_modal_bond_events: Vec<(u32, u32, f32)>,
    /// Waves V1.0 — внутренний ветер. Тикает каждые 19 тиков в WAKE.
    /// Поднимает импульсы из трёх источников A/B/C, генерирует UCL реактивации.
    pub waves: Waves,
    /// Правила subsystem-гравитации (PRIM-TD-03). Строятся при boot из AnchorSet,
    /// неизменны в runtime. Пуст до вызова inject_anchor_tokens.
    pub subsystem_gravity_rules: Vec<crate::subsystem_gravity::SubsystemGravityRule>,
}

impl AxiomEngine {
    /// Создать Engine с указанным Genome.
    ///
    /// Genome валидируется перед созданием — невалидный Genome → `Err(AxiomError::InvalidGenome)`.
    /// Это единственный путь boot sequence: Genome создаётся первым, замораживается в `Arc`,
    /// затем передаётся в Guardian (и далее по цепочке в Шаге 4).
    pub fn try_new(genome: Arc<Genome>) -> Result<Self, AxiomError> {
        genome
            .validate()
            .map_err(|e| AxiomError::InvalidGenome(e.to_string()))?;
        let worker_count = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1);
        let mut over_domain_arbiter = OverDomainArbiter::default_v1();
        let _ = over_domain_arbiter.on_boot(&genome);
        let sensorium = {
            let s = Sensorium::new();
            let _ = s.on_boot(&genome);
            s
        };
        let waves = {
            let w = Waves::new();
            let _ = w.on_boot(&genome);
            w
        };
        let mut ashti = AshtiCore::new(1);
        ashti.apply_membrane_profiles(
            genome.membrane_profiles.clone(),
            genome.membrane_blend_factor,
        );

        let mut engine = Self {
            genome: Arc::clone(&genome),
            ashti,
            guardian: Guardian::new(genome),
            pending_events: Vec::new(),
            com_next_id: 1,
            receiving: Receiving::new(),
            maya_released_last: 0,
            maya_released_total: 0,
            maya_cleanup_mark: 0,
            memory_budget: None,
            last_sleep_transfer: None,
            sleep_transfer_acc: None,
            sleep_transfer_cursor: 0,
            sleep_transfer_event: 0,
            rest_until: 0,
            last_sleep_ticks: 0,
            tick_count: 0,
            tick_schedule: TickSchedule::default(),
            guardian_config: GuardianConfig::default(),
            worker_count,
            thread_pool: get_shared_pool(worker_count),
            over_domain_components: Vec::new(),
            frame_weaver: FrameWeaver::with_default_config(),
            axial_evaluator: AxialEvaluator::new(),
            context_recognizer: ContextRecognizer::new(std::collections::HashMap::new()),
            neural_advisor: NeuralAdvisor::with_default_v3(),
            over_domain_arbiter,
            dream_phase_state: DreamPhaseState::default(),
            dream_phase_stats: DreamPhaseStats::default(),
            dream_priority_buffer: VecDeque::new(),
            dream_scheduler: DreamScheduler::with_defaults(),
            dream_cycle: DreamCycle::with_defaults(),
            last_horizon_value: 0,
            last_horizon_tick: 0,
            falling_asleep_trigger: None,
            falling_asleep_fatigue: 0,
            had_intake_this_tick: false,
            tick_budget_start: std::time::Instant::now(),
            last_crystallization_tick: 0,
            fw_base_at_dream_start: (0, 0, 0),
            dream_started_at: 0,
            last_dream_summary: None,
            shell_registry: HashMap::new(),
            subsystem_shell_templates: HashMap::new(),
            co_activation_window: HashMap::new(),
            subsystem_candidate_store: SubsystemCandidateStore::default(),
            sensorium,
            waves,
            pending_cross_modal_bond_events: Vec::new(),
            subsystem_gravity_rules: Vec::new(),
        };
        engine.wire_sutra_registry();
        Ok(engine)
    }

    /// Раздать общую ссылку на реестр Сутры тем, кто выдаёт номера при создании
    /// команд (AXMONE КТ1, шаг 3б): ткачу кадров и распознавателю контекста (дилеммы).
    fn wire_sutra_registry(&mut self) {
        self.frame_weaver.set_sutra_registry(self.receiving.registry.clone());
        self.context_recognizer.set_sutra_registry(self.receiving.registry.clone());
    }

    /// `frame_weaver` и `context_recognizer` — открытые поля, их можно подменить снаружи
    /// (так делают тесты). Подменённый компонент пришёл бы со своим пустым реестром
    /// и повёл бы номера отдельным счётом. Поэтому перед каждой командой — проверка
    /// (два сравнения указателей) и переподключение при расхождении.
    fn ensure_sutra_wiring(&mut self) {
        if !self.frame_weaver.uses_sutra_registry(&self.receiving.registry)
            || !self.context_recognizer.uses_sutra_registry(&self.receiving.registry)
        {
            self.wire_sutra_registry();
        }
    }

    /// Создать новый Engine с захардкоженным Ashti_Core Genome.
    pub fn new() -> Self {
        Self::try_new(Arc::new(Genome::default_ashti_core()))
            .expect("default_ashti_core genome is always valid")
    }

    /// Монотонный COM event_id. Вызывать при каждом создании события на уровне Engine.
    #[inline]
    pub fn next_event_id(&mut self) -> u64 {
        let id = self.com_next_id;
        self.com_next_id += 1;
        id
    }

    /// Реестр Сутры уровня — общая ссылка (клон указывает на тот же реестр).
    pub fn sutra_registry(&self) -> &SharedSutraRegistry {
        &self.receiving.registry
    }

    /// Номер Сутры для (вид, ключ) — единственный путь выдачи sutra_id (AXMONE КТ1).
    ///
    /// Номера кончаются только после 4 млрд узоров; тогда — громкая остановка,
    /// а не тихое переполнение.
    pub(crate) fn sutra_id(&mut self, kind: SourceKind, key: u64) -> u32 {
        self.receiving.number(kind, key)
    }

    /// Приёмная уровня: реестр номеров и сущности до сна.
    pub fn receiving(&self) -> &Receiving {
        &self.receiving
    }

    /// Режим усталости приёмной (по заполнению).
    pub fn receiving_fatigue(&self) -> Fatigue {
        self.receiving.fatigue()
    }

    /// Задать ёмкость приёмной.
    pub fn set_receiving_capacity(&mut self, capacity: usize) {
        self.receiving.set_capacity(capacity);
    }

    /// Задать бюджет памяти приёмной (`None` — давление памяти не считается).
    pub fn set_memory_budget(&mut self, budget: Option<MemoryBudget>) {
        self.memory_budget = budget;
        if budget.is_none() {
            self.receiving.set_memory_pressure(0);
        }
    }

    /// Бюджет `auto` от доступной памяти системы сейчас. Возвращает бюджет;
    /// `None` — доступную память прочитать нельзя (не Linux).
    pub fn enable_memory_budget_auto(&mut self) -> Option<MemoryBudget> {
        let budget = MemoryBudget::auto(crate::receiving::memory::read_mem_available()?);
        self.set_memory_budget(Some(budget));
        Some(budget)
    }

    /// Бюджет памяти по `config/memory.yaml` (`MemoryConfig`): бюджет приёмной и
    /// ёмкость Сутры — доли бюджета на 64 байта токена и связи. Без бюджета (`off`,
    /// или память системы не читается при `auto`) ёмкость Сутры не меняется.
    /// Возвращает бюджет.
    pub fn apply_memory_config(&mut self, cfg: &axiom_config::MemoryConfig) -> Option<MemoryBudget> {
        use axiom_config::BudgetSetting;
        let available = crate::receiving::memory::read_mem_available();
        let budget = match cfg.budget {
            BudgetSetting::Off => None,
            BudgetSetting::Auto => available.map(MemoryBudget::auto),
            BudgetSetting::Bytes(b) => Some(MemoryBudget::fixed(available.unwrap_or(b), b)),
        };
        self.set_memory_budget(budget);
        if let Some(b) = budget {
            const SLOT: u64 = 64;
            let tokens = b.budget / 100 * cfg.sutra_tokens_pct as u64 / SLOT;
            let links = b.budget / 100 * cfg.sutra_links_pct as u64 / SLOT;
            let sutra = self.ashti.level_id() * 100;
            self.ashti.set_capacity(sutra, tokens as usize, links as usize);
        }
        budget
    }

    /// Бюджет памяти, если задан.
    pub fn memory_budget(&self) -> Option<MemoryBudget> {
        self.memory_budget
    }

    /// Ёмкость связей Сутры текущего уровня.
    pub fn sutra_connection_capacity(&self) -> usize {
        let sutra_domain = self.ashti.level_id() * 100;
        self.ashti
            .index_of(sutra_domain)
            .and_then(|i| self.ashti.state(i))
            .map(|s| s.connection_capacity())
            .unwrap_or(0)
    }

    /// Сообщить доступную память системы: приёмная пересчитывает давление.
    /// Без бюджета — ничего не делает.
    pub fn report_available_memory(&mut self, available: u64) {
        if let Some(b) = self.memory_budget {
            self.receiving.set_memory_pressure(b.pressure_pct(available));
        }
    }

    /// Очистка Майи: (отпущено в последний раз, отпущено всего).
    pub fn maya_released(&self) -> (usize, u64) {
        (self.maya_released_last, self.maya_released_total)
    }

    /// Число доменов в Engine (всегда 11 — AshtiCore фиксирован)
    pub fn domain_count(&self) -> usize {
        11
    }

    /// Arbiter готов к маршрутизации (все 11 доменов зарегистрированы)
    pub fn arbiter_ready(&self) -> bool {
        self.ashti.is_ready()
    }

    /// Подтвердить advisory из очереди Arbiter (Workstation API).
    pub fn confirm_pending_advisory(&mut self, advisory_id: u64) {
        let sutra_store = self.context_recognizer.sutra_store_mut();
        self.over_domain_arbiter.confirm_pending(advisory_id, sutra_store);
    }

    /// Отклонить advisory из очереди Arbiter (Workstation API).
    pub fn reject_pending_advisory(&mut self, advisory_id: u64) {
        self.over_domain_arbiter.reject_pending(advisory_id);
    }

    /// Число токенов в домене по domain_id
    pub fn token_count(&self, domain_id: u16) -> usize {
        self.ashti.token_count(domain_id)
    }

    /// Применить TokenDecayed события из списка: перевести токены в STATE_SLEEPING.
    /// Если токен был connection-referenced — сохранить в Experience (eviction hook).
    /// Вызывается из tick_wake после ashti.tick().
    pub fn apply_token_decay_events(&mut self, events: &[axiom_core::Event]) {
        use axiom_core::EventType;
        let event_id = self.next_event_id();
        for event in events {
            if event.event_type != EventType::TokenDecayed as u16 {
                continue;
            }
            let sutra_id = event.source_id;
            if let Some(sleeping_token) = self.ashti.mark_token_sleeping(sutra_id) {
                // Eviction hook: если токен участвовал в структурных связях — сохранить в Experience
                let referenced = (0..11).any(|i| {
                    self.ashti
                        .state(i)
                        .map_or(false, |s| s.is_connection_referenced(sutra_id))
                });
                if referenced {
                    self.ashti.experience_mut().add_trace(sleeping_token, 0.4, event_id);
                }
            }
        }
    }

    // ── DREAM Phase accessors (pub для интеграционных тестов) ─────────────────

    /// true — если в текущем тике был внешний ввод (InjectToken через process_and_observe).
    pub fn had_intake_this_tick(&self) -> bool {
        self.had_intake_this_tick
    }

    /// Доля использованного бюджета текущего тика (S5).
    /// 0.0 = только начали, 1.0 = целевое время истекло.
    pub fn budget_used_fraction(&self) -> f32 {
        let target = self.tick_schedule.target_tick_ns;
        if target == 0 {
            return 0.0;
        }
        let elapsed = self.tick_budget_start.elapsed().as_nanos() as f64;
        (elapsed / target as f64).min(1.0) as f32
    }

    /// Максимальная роль для импульсов в текущем тике (S5 layer priority gate).
    /// Возвращает 3 если бюджет > 80% и gate включён, иначе 8 (все роли).
    #[inline]
    fn layer_priority_max_role(&self) -> u8 {
        if self.tick_schedule.enable_layer_priority && self.budget_used_fraction() > 0.8 {
            3
        } else {
            8
        }
    }

    /// true — если в буфере прерывания есть Critical-команды.
    pub fn has_critical_pending(&self) -> bool {
        !self.dream_priority_buffer.is_empty()
    }

    /// Прямая запись токена в домен, минуя UCL-парсинг (~20 ns vs ~35 ns).
    ///
    /// Горячий путь для сенсорных данных: нет Guardian-валидации, нет десериализации.
    /// Вызывать только для доверенного ввода (сенсоры, внутренние компоненты).
    pub fn inject_token_direct(
        &mut self,
        domain_id: u16,
        token: Token,
    ) -> Result<usize, axiom_domain::CapacityExceeded> {
        self.had_intake_this_tick = true;
        self.ashti.inject_token(domain_id, token)
    }

    // ── DREAM Phase helpers ───────────────────────────────────────────────────

    /// Собирает FatigueSnapshot из текущего состояния Engine.
    ///
    /// Вычисляет delta causal horizon относительно последнего вызова.
    /// Обновляет last_horizon_value и last_horizon_tick.
    pub fn collect_fatigue_snapshot(&mut self) -> FatigueSnapshot {
        let current_horizon = self.ashti.compute_horizon();
        let horizon_delta = current_horizon.saturating_sub(self.last_horizon_value);
        let ticks_since = (self.tick_count.saturating_sub(self.last_horizon_tick)) as u32;

        self.last_horizon_value = current_horizon;
        self.last_horizon_tick = self.tick_count;

        // EXPERIENCE domain: index 9 (level_id*100 + 9)
        let (exp_token_count, exp_capacity) = self
            .ashti
            .state(9)
            .map(|s| (s.token_count() as u32, s.token_capacity() as u32))
            .unwrap_or((0, 1));

        FatigueSnapshot {
            uncrystallized_candidates: self.frame_weaver.candidates_count() as u32,
            experience_token_count: exp_token_count,
            experience_capacity: exp_capacity,
            pending_heavy_proposals: 0, // Этап 3: DreamCycle proposals — пока 0
            causal_horizon_delta: horizon_delta,
            ticks_since_last_check: ticks_since.max(1),
        }
    }

    // ── Convenience accessors (используются адаптерами и диагностикой) ──────

    /// Общее число следов опыта.
    pub fn trace_count(&self) -> usize {
        self.ashti.experience().trace_count()
    }

    /// Число активных tension traces.
    pub fn tension_count(&self) -> usize {
        self.ashti.experience().tension_count()
    }

    /// Число трейсов совпавших при последней маршрутизации (last-seen).
    ///
    /// Значение перезаписывается при каждом `route_token`. Если с момента
    /// последнего broadcast не было inject — возвращает то же значение что раньше.
    pub fn last_matched(&self) -> u32 {
        self.ashti.experience().last_traces_matched.get()
    }

    /// Детальный snapshot одного домена — по явному запросу (dashboard, REST GET /domain/:id).
    #[cfg(feature = "adapters")]
    pub fn domain_detail_snapshot(
        &self,
        domain_id: u16,
    ) -> Option<crate::broadcast::DomainDetailSnapshot> {
        let idx = self.ashti.index_of(domain_id)?;
        let state = self.ashti.state(idx)?;
        let table = self.ashti.domain(idx).map(|d| d.semantic_table);
        let tokens = state
            .tokens
            .iter()
            .map(|t| {
                if let Some(tbl) = table {
                    crate::broadcast::TokenSnapshot::from_token_with_connections(
                        t,
                        &state.connections,
                        tbl,
                    )
                } else {
                    crate::broadcast::TokenSnapshot::from(t)
                }
            })
            .collect();
        Some(crate::broadcast::DomainDetailSnapshot {
            domain_id,
            tokens,
            connections: state
                .connections
                .iter()
                .map(crate::broadcast::ConnectionSnapshot::from)
                .collect(),
        })
    }

    /// Взять накопленные события (очищает буфер)
    pub fn drain_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.pending_events)
    }

    /// Создать snapshot текущего состояния Engine
    pub fn snapshot(&self) -> EngineSnapshot {
        let domains: Vec<DomainSnapshot> = self
            .ashti
            .all_states()
            .into_iter()
            .map(|(id, state)| {
                let config = self
                    .ashti
                    .all_configs()
                    .into_iter()
                    .find(|(cid, _)| *cid == id)
                    .map(|(_, c)| c)
                    .unwrap_or_else(|| DomainConfig::factory_void(id, 0));
                DomainSnapshot {
                    domain_id: id,
                    config,
                    tokens: state.tokens.clone(),
                    connections: state.connections.clone(),
                }
            })
            .collect();

        let horizon = self.ashti.compute_horizon();

        EngineSnapshot {
            domains,
            com_next_id: self.com_next_id,
            tick_count: self.tick_count,
            created_at: horizon,
            sutra_rows: self.receiving.registry.rows(),
            receiving: self.receiving.novices(),
            receiving_parts: self.receiving.all_parts(),
            receiving_marks: self.receiving.all_marks(),
        }
    }

    /// Удалить из Experience следы с `last_used < snapshot.created_at`.
    ///
    /// Безопасно: snapshot уже зафиксировал состояние, стары следы больше не нужны.
    /// Возвращает число удалённых следов.
    pub fn prune_after_snapshot(&mut self, snapshot: &EngineSnapshot) -> usize {
        self.ashti
            .experience_mut()
            .archive_behind_horizon(snapshot.created_at)
    }

    /// Сделать snapshot и сразу выполнить pruning Experience.
    ///
    /// Удобная комбинация: фиксируем состояние → удаляем устаревшие следы.
    /// Возвращает (snapshot, число_удалённых_следов).
    pub fn snapshot_and_prune(&mut self) -> (EngineSnapshot, usize) {
        let snap = self.snapshot();
        let pruned = self.prune_after_snapshot(&snap);
        (snap, pruned)
    }

    /// Восстановить Engine из snapshot
    pub fn restore_from(snapshot: &EngineSnapshot) -> Self {
        let mut engine = Self::new();

        for ds in &snapshot.domains {
            if let Some(idx) = engine.ashti.index_of(ds.domain_id) {
                if let Some(state) = engine.ashti.state_mut(idx) {
                    for &token in &ds.tokens {
                        let _ = state.add_token(token);
                    }
                    for &conn in &ds.connections {
                        let _ = state.add_connection(conn);
                    }
                }
            }
        }

        // Реестр Сутры: без него после загрузки пустой реестр выдал бы номера,
        // уже занятые восстановленными токенами. Строки из snapshot() всегда верны;
        // строки с диска axiom-persist проверяет до вызова restore_from.
        // replace, а не новая ссылка: ткач и дилеммы держат ту же ссылку.
        engine.receiving.registry.replace(
            SutraRegistry::from_rows(snapshot.sutra_rows.iter().copied())
                .expect("строки реестра Сутры в снимке испорчены"),
        );

        // Приёмная: сущности до сна.
        engine.receiving.restore_novices(snapshot.receiving.iter().copied());
        engine.receiving.restore_parts(snapshot.receiving_parts.iter().cloned());
        engine.receiving.restore_marks(snapshot.receiving_marks.iter().copied());

        // Восстанавливаем COM-счётчик и tick_count: монотонность гарантирована
        if snapshot.com_next_id > 0 {
            engine.com_next_id = snapshot.com_next_id;
        }
        engine.tick_count = snapshot.tick_count;

        engine
    }

    /// Обработать UCL-команду
    pub fn process_command(&mut self, cmd: &UclCommand) -> UclResult {
        self.ensure_sutra_wiring();
        let opcode = match opcode_from_u16(cmd.opcode) {
            Some(op) => op,
            None => {
                return make_result(
                    cmd.command_id,
                    CommandStatus::SystemError,
                    error_codes::UNKNOWN_OPCODE,
                    0,
                )
            }
        };

        match opcode {
            OpCode::SpawnDomain => self.handle_spawn_domain(cmd),
            OpCode::CollapseDomain => self.handle_collapse_domain(cmd),
            OpCode::InjectToken => self.handle_inject_token(cmd),
            OpCode::InjectNode => self.handle_inject_node(cmd),
            OpCode::TickForward => self.handle_tick_forward(cmd),
            OpCode::ProcessTokenDualPath => self.handle_dual_path(cmd),
            OpCode::FinalizeComparison => self.handle_finalize(cmd),
            OpCode::BackupState => self.handle_backup(cmd),
            OpCode::RestoreState => self.handle_restore(cmd),
            OpCode::CoreReset => self.handle_reset(cmd),
            OpCode::CoreShutdown => {
                make_result(cmd.command_id, CommandStatus::Success, error_codes::OK, 0)
            }
            OpCode::BondTokens => self.handle_bond_tokens(cmd),
            OpCode::ReinforceFrame => self.handle_reinforce_frame(cmd),
            OpCode::UnfoldFrame => self.handle_unfold_frame(cmd),
            OpCode::ApproveEmergentCandidate => {
                let sutra_id =
                    u32::from_le_bytes([cmd.payload[0], cmd.payload[1], cmd.payload[2], cmd.payload[3]]);
                self.neural_advisor.approve_emergent(sutra_id);
                make_result(cmd.command_id, CommandStatus::Success, error_codes::OK, 0)
            }
            OpCode::ApproveSubsystemCandidate => {
                let candidate_id =
                    u32::from_le_bytes([cmd.payload[0], cmd.payload[1], cmd.payload[2], cmd.payload[3]]);
                let rules = self.genome.emergent_subsystems.as_ref();
                match self.subsystem_candidate_store.approve_with_rules(candidate_id, rules) {
                    Ok(()) => make_result(cmd.command_id, CommandStatus::Success, error_codes::OK, 0),
                    Err(_) => make_result(cmd.command_id, CommandStatus::SystemError, error_codes::INVALID_PAYLOAD, 0),
                }
            }
            // Опкоды протокола, физика которых не реализована — принимаются без ошибки (no-op)
            OpCode::LockMembrane
            | OpCode::ReshapeDomain
            | OpCode::ApplyForce
            | OpCode::AnnihilateToken
            | OpCode::SplitToken
            | OpCode::ChangeTemperature
            | OpCode::ApplyGravity
            | OpCode::PhaseTransition => {
                make_result(cmd.command_id, CommandStatus::Success, error_codes::OK, 0)
            }
            #[allow(unreachable_patterns)]
            _ => make_result(
                cmd.command_id,
                CommandStatus::SystemError,
                error_codes::UNKNOWN_OPCODE,
                0,
            ),
        }
    }

    /// Обработать команду с наблюдением когнитивного конвейера.
    ///
    /// Для `InjectToken`: токен немедленно маршрутизируется через SUTRA→EXPERIENCE→ASHTI→MAYA
    /// и возвращается диагностический `ProcessingResult` с данными о пути, когерентности,
    /// рефлексе, tension traces.
    ///
    /// Для остальных команд: вызывает `process_command()` и возвращает минимальный результат.
    ///
    /// **Не заменяет `process_command()`** — это отдельный путь для CLI/адаптеров.
    /// Overhead ≈ 10 ns (чтение полей RoutingResult и Experience).
    pub fn process_and_observe(&mut self, cmd: &UclCommand) -> crate::result::ProcessingResult {
        use crate::result::{ProcessingPath, ProcessingResult};
        use axiom_ucl::OpCode;

        let opcode = opcode_from_u16(cmd.opcode);
        let is_inject = matches!(opcode, Some(OpCode::InjectToken));
        let is_node = matches!(opcode, Some(OpCode::InjectNode));

        if (is_inject || is_node) && self.arbiter_ready() {
            // Узел отмечает вход сам, когда принят (admit_node).
            if is_inject {
                self.had_intake_this_tick = true;
            }
            // Вход: старый InjectToken (номер по событию) или узел через приёмную.
            let (token, event_id, maya_mass, maya_temperature, target_domain_id, answer) = if is_node {
                match self.admit_node(cmd) {
                    Ok(admitted) => {
                        let t = admitted.token;
                        (t, t.last_event_id, t.mass.max(50), t.temperature, t.domain_id, Some((admitted.answer.0, admitted.answer.1, admitted.fatigue)))
                    }
                    Err(refusal) => return ProcessingResult::from_ucl(refusal),
                }
            } else {
                let p = parse_inject_token_payload(&cmd.payload);
                let event_id = self.next_event_id();
                let sutra_id = self.sutra_id(SourceKind::External, event_id);
                let token = build_token_from_inject(&p, p.target_domain_id, event_id, sutra_id);
                let maya_mass = (p.mass.round() as u8).max(50);
                let maya_temperature = p.temperature.round().clamp(0.0, 255.0) as u8;
                (token, event_id, maya_mass, maya_temperature, p.target_domain_id, None)
            };

            // Захватываем состояние до маршрутизации
            let tension_before = self.ashti.experience().tension_count();
            let total_traces = self.ashti.experience().trace_count() as u32;
            let input_position = token.position;
            let input_shell: [u8; 8] = [
                0,
                0,
                0,
                token.valence.unsigned_abs(),
                token.temperature,
                token.mass,
                0,
                0,
            ];
            let input_hash = fnv1a_token_hash(&token);
            let (max_passes, min_coherence) = self.maya_multipass_params();

            // Сохраняем stable_id до move токена в route_token.
            // Одно слово = один sutra_id везде: в SUTRA, MAYA и EXPERIENCE.
            // Тот же текст → тот же lineage_hash → тот же Frame-анкер → ReinforceFrame вместо дубля.
            let token_stable_id = token.sutra_id;

            let mut ucl_result =
                make_result(cmd.command_id, CommandStatus::Success, error_codes::OK, 1);
            if let Some((id, flag, fatigue)) = answer {
                write_node_answer(&mut ucl_result, id, flag, fatigue);
            }
            let routing = orchestrator::route_token(self, token);

            // Разместить входной токен в MAYA для compute_energies (E1 fix) и FrameWeaver (E2 fix).
            // Используем token_stable_id: одно слово = один sutra_id в MAYA.
            // Тот же паттерн слов → одинаковые participant sutra_id → одинаковый lineage_hash Frame.
            // CR-TD-01: токен добавляется во frontier через push_to_frontier → check_decay работает.
            self.place_maya_view(token_stable_id, input_position, maya_mass, maya_temperature, event_id);
            // Только текстовые инъекции (SUTRA=100) записываются в subsystem-сигнал.
            if target_domain_id == 100 {
                self.context_recognizer.record_injection_signal(input_position, event_id);
            }

            let tension_created = self.ashti.experience().tension_count() > tension_before;
            let reflex_hit = routing.reflex.is_some();
            let confidence = routing.confidence;
            let passes = routing.passes;

            let path = if passes > 1 {
                ProcessingPath::MultiPass(passes)
            } else if reflex_hit {
                ProcessingPath::Reflex
            } else {
                ProcessingPath::SlowPath
            };

            let dominant_domain_id = routing.consolidated.map(|t| t.domain_id).unwrap_or(110); // MAYA

            let output_position = routing
                .consolidated
                .map(|t| t.position)
                .unwrap_or([0, 0, 0]);

            // output_shell: диагностическое приближение из полей выходного токена.
            // L4=эмоциональное(valence), L5=когнитивное(temperature), L6=социальное(mass).
            let output_shell: [u8; 8] = if let Some(t) = routing.consolidated {
                [
                    0,
                    0,
                    0,
                    t.valence.unsigned_abs(),
                    t.temperature,
                    t.mass,
                    0,
                    0,
                ]
            } else {
                [0u8; 8]
            };

            let tension_count = self.ashti.experience().tension_count() as u32;
            let traces_matched = self.ashti.experience().last_traces_matched.get();

            return ProcessingResult {
                ucl_result,
                path,
                dominant_domain_id,
                coherence_score: Some(confidence),
                tension_count,
                output_shell,
                output_position,
                reflex_hit,
                traces_matched,
                passes,
                max_passes,
                min_coherence,
                total_traces,
                event_id: routing.event_id,
                input_position,
                input_shell,
                input_hash,
                tension_created,
            };
        }

        // Все остальные команды — стандартная обработка без диагностики маршрутизации
        let ucl_result = self.process_command(cmd);
        ProcessingResult::from_ucl(ucl_result)
    }

    /// Получить параметры multi-pass из конфига MAYA (domain 110 для level 1).
    pub fn maya_multipass_params(&self) -> (u8, f32) {
        // MAYA = level_id * 100 + 10; для level 1 → 110
        let maya_id = self.ashti.level_id() * 100 + 10;
        if let Some(cfg) = self.ashti.config_of(maya_id) {
            (cfg.max_passes, cfg.min_coherence as f32 / 255.0)
        } else {
            (0, 0.6)
        }
    }

    // --- Обработчики команд ---

    /// SpawnDomain — в AshtiCore домены фиксированы, команда возвращает Success (no-op)
    fn handle_spawn_domain(&mut self, cmd: &UclCommand) -> UclResult {
        // AshtiCore создаётся с 11 доменами. SpawnDomain принимается без ошибки
        // для обратной совместимости UCL-протокола, но физически не меняет состояние.
        let _ = parse_spawn_domain_payload(&cmd.payload);
        make_result(cmd.command_id, CommandStatus::Success, error_codes::OK, 11)
    }

    /// CollapseDomain — no-op в AshtiCore (домены неудаляемы в рамках уровня)
    fn handle_collapse_domain(&mut self, cmd: &UclCommand) -> UclResult {
        make_result(cmd.command_id, CommandStatus::Success, error_codes::OK, 0)
    }

    fn handle_inject_token(&mut self, cmd: &UclCommand) -> UclResult {
        // flags::FRAME_ANCHOR → специальный payload для Frame-анкеров
        if cmd.flags & ucl_flags::FRAME_ANCHOR != 0 {
            return self.handle_inject_frame_anchor(cmd);
        }

        let p = parse_inject_token_payload(&cmd.payload);
        let domain_id = p.target_domain_id;

        if self.ashti.index_of(domain_id).is_none() {
            return make_result(
                cmd.command_id,
                CommandStatus::SystemError,
                error_codes::DOMAIN_NOT_FOUND,
                0,
            );
        }

        let event_id = self.next_event_id();
        let sutra_id = self.sutra_id(SourceKind::External, event_id);
        let token = build_token_from_inject(&p, p.target_domain_id, event_id, sutra_id);

        match self.ashti.inject_token(domain_id, token) {
            Ok(_) => make_result(cmd.command_id, CommandStatus::Success, error_codes::OK, 1),
            Err(_) => make_result(
                cmd.command_id,
                CommandStatus::SystemError,
                error_codes::CAPACITY_EXCEEDED,
                0,
            ),
        }
    }

    /// `InjectNode` через `process_command`: только дверь приёмной (номер, сущность,
    /// взгляды), без медленного пути — медленный путь идёт через `process_and_observe`.
    fn handle_inject_node(&mut self, cmd: &UclCommand) -> UclResult {
        let admitted = match self.admit_node(cmd) {
            Ok(a) => a,
            Err(refusal) => return refusal,
        };
        let t = admitted.token;
        self.place_maya_view(t.sutra_id, t.position, t.mass.max(50), t.temperature, t.last_event_id);
        let mut result = make_result(cmd.command_id, CommandStatus::Success, error_codes::OK, 1);
        write_node_answer(&mut result, admitted.answer.0, admitted.answer.1, admitted.fatigue);
        result
    }

    /// Дверь приёмной (docs/specs/spec-receiving.md, §3): узел → номер.
    /// Знакомый (вид, ключ) — тот же номер и «уже был»; новый — номер и сущность
    /// в приёмной. Взгляд в домене входа ставится, если домен — точка ASHTI или опыт;
    /// в Сутру дверь не пишет никогда, взгляд в Майе ставит вызывающий.
    fn admit_node(&mut self, cmd: &UclCommand) -> Result<AdmittedNode, UclResult> {
        use axiom_ucl::{node_answer, node_flags, node_kind};
        let p = read_inject_node_payload(&cmd.payload);
        let fatigue_now = self.receiving.fatigue() as u8;
        if let Err(code) = self.wake_on_input(p.flags & axiom_ucl::node_flags::SAFETY != 0) {
            let mut r = make_result(cmd.command_id, CommandStatus::SystemError, code, 0);
            r.reserved[5] = fatigue_now;
            return Err(r);
        }
        let refuse = |code: u16| {
            let mut r = make_result(cmd.command_id, CommandStatus::SystemError, code, 0);
            r.reserved[5] = fatigue_now;
            r
        };
        // Внутренние виды (якорь, кадр, дилемма, след, конец связи роли) снаружи не принимаются:
        // номера им выдаёт приёмная по просьбе ядра, а не по слову извне.
        let kind = match p.kind {
            node_kind::AXMG => SourceKind::Axmg,
            node_kind::MAYA_UP => SourceKind::MayaUp,
            node_kind::MAYA_DOWN => SourceKind::MayaDown,
            node_kind::EXTERNAL => SourceKind::External,
            _ => return Err(refuse(error_codes::INVALID_PAYLOAD)),
        };
        let level = self.ashti.level_id();
        let sutra_domain = level * 100;
        let maya_domain = level * 100 + 10;
        let domain_id = if p.domain_id == 0 { sutra_domain } else { p.domain_id };
        if self.ashti.index_of(domain_id).is_none() {
            return Err(refuse(error_codes::DOMAIN_NOT_FOUND));
        }

        let existing = self.receiving.registry.get(kind, p.key);
        let known = existing.is_some();
        // Место занимает только сущность, которой нет ни в Сутре, ни в приёмной.
        // Отказ — до выдачи номера: номер без места не появляется.
        let takes_room = existing.is_none_or(|id| !self.place_is_sutra(id) && !self.receiving.holds(id));
        if takes_room {
            if let Err(no_room) = self.receiving.room_for(p.flags & node_flags::SAFETY != 0) {
                return Err(refuse(match no_room {
                    NoRoom::Tired => error_codes::RECEIVING_TIRED,
                    NoRoom::Full => error_codes::RECEIVING_FULL,
                }));
            }
        }
        let id = self.receiving.number(kind, p.key);
        let event_id = self.next_event_id();
        let hint = (p.flags & node_flags::HAS_POSITION != 0).then_some(p.position);

        let position = match self.entity_position(id) {
            Some(pos) => pos,
            None => self.node_position(kind, &p, hint),
        };
        let mut token = Token::new(id, domain_id, position, event_id);
        token.mass = node_mass(p.weight);
        token.state = axiom_core::STATE_ACTIVE;

        // Сущности нет ни в Сутре, ни в приёмной (новый номер, или прежняя сущность
        // отпущена сном без переноса) — запись сущности заводится в приёмной.
        if !self.place_is_sutra(id) && !self.receiving.holds(id) {
            self.receiving.admit(token);
            // Знакомый, отпущенный прежним сном, пришёл снова — это уже повтор.
            if known {
                self.receiving.mark_seen(id);
            }
        } else if known {
            self.receiving.mark_seen(id);
        }
        if p.flags & node_flags::SAFETY != 0 {
            self.receiving.mark_safety(id);
        }
        // Состав: части — уже пришедшие узлы того же вида. Состав принадлежит сущности
        // (в приёмной до сна); на экране Майи — связь «часть → узел» (меронимия, 0x06),
        // чтобы состав был виден уровню. Целое — обратное чтение той же связи.
        let part_ids: Vec<u32> = [p.part1, p.part2]
            .iter()
            .take(p.part_count.min(2) as usize)
            .filter_map(|&key| self.receiving.registry.get(kind, key))
            .filter(|&pid| pid != id)
            .collect();
        if !part_ids.is_empty() {
            self.receiving.add_parts(id, &part_ids);
            for (i, &pid) in part_ids.iter().enumerate() {
                self.link_part_on_maya(pid, id, i as u16, event_id);
            }
        }

        // Взгляд в домене входа — только в точке ASHTI или опыте.
        if domain_id != sutra_domain && domain_id != maya_domain
            && self.ashti.find_token_by_sutra_id(domain_id, id).is_none()
        {
            let _ = self.ashti.inject_token(domain_id, token);
        }

        let flag = if known { node_answer::KNOWN } else { node_answer::NEW };
        // Вход был — только если узел принят: отказ входом не считается, иначе
        // усталая приёмная никогда не увидит тика без входа и не уснёт.
        self.had_intake_this_tick = true;
        Ok(AdmittedNode { token, answer: (id, flag), fatigue: self.receiving.fatigue() as u8 })
    }

    /// Связь «часть → узел» на экране Майи (тип 0x06 — меронимия, архив
    /// `Connection v5.0`, семантические ядра). Одна связь на пару.
    fn link_part_on_maya(&mut self, part_id: u32, node_id: u32, index: u16, event_id: u64) {
        let maya_id = self.ashti.level_id() * 100 + 10;
        self.link_part_in(maya_id, part_id, node_id, index, event_id);
    }

    /// Связь «часть → узел» в домене (Майя — экран; Сутра — после сна). Одна на пару.
    fn link_part_in(&mut self, maya_id: u16, part_id: u32, node_id: u32, index: u16, event_id: u64) {
        let exists = self
            .ashti
            .index_of(maya_id)
            .and_then(|i| self.ashti.state(i))
            .is_some_and(|st| {
                st.connections.iter().any(|c| {
                    c.source_id == part_id && c.target_id == node_id && (c.link_type >> 8) == (LINK_PART_OF >> 8)
                })
            });
        if exists {
            return;
        }
        self.add_part_link(maya_id, part_id, node_id, index, event_id);
    }

    /// Связь «часть → узел» без проверки на повтор.
    fn add_part_link(&mut self, maya_id: u16, part_id: u32, node_id: u32, index: u16, event_id: u64) {
        let link_type = LINK_PART_OF | (index & 0x00FF);
        let mut conn = Connection::new(part_id, node_id, maya_id, event_id);
        conn.link_type = link_type;
        conn.strength = 1.0;
        conn.flags |= FLAG_ACTIVE;
        let _ = self.ashti.inject_connection(maya_id, conn);
    }

    /// Позиция сущности номера: из Сутры или из приёмной.
    fn entity_position(&self, sutra_id: u32) -> Option<[i16; 3]> {
        let sutra_domain = self.ashti.level_id() * 100;
        if let Some(t) = self.ashti.find_token_by_sutra_id(sutra_domain, sutra_id) {
            return Some(t.position);
        }
        self.receiving.entity(sutra_id).map(|t| t.position)
    }

    /// Стартовая разметка нового узла (docs/specs/spec-receiving.md, §3): между
    /// позициями известных частей; подсказка снаружи уточняет (среднее с ней);
    /// без частей — подсказка; без ничего — начало координат.
    fn node_position(
        &self,
        kind: SourceKind,
        p: &axiom_ucl::InjectNodePayload,
        hint: Option<[i16; 3]>,
    ) -> [i16; 3] {
        let parts = [p.part1, p.part2];
        let known: Vec<[i16; 3]> = parts
            .iter()
            .take(p.part_count.min(2) as usize)
            .filter_map(|&key| self.receiving.registry.get(kind, key))
            .filter_map(|id| self.entity_position(id))
            .collect();
        let mean = |points: &[[i16; 3]]| -> [i16; 3] {
            let n = points.len() as i32;
            let mut acc = [0i32; 3];
            for pt in points {
                for k in 0..3 {
                    acc[k] += pt[k] as i32;
                }
            }
            [(acc[0] / n) as i16, (acc[1] / n) as i16, (acc[2] / n) as i16]
        };
        match (known.is_empty(), hint) {
            (false, Some(h)) => mean(&[mean(&known), h]),
            (false, None) => mean(&known),
            (true, Some(h)) => h,
            (true, None) => [0, 0, 0],
        }
    }

    /// Взгляд номера в Майе: один на номер (правило 3). Если взгляд уже есть,
    /// второй не ставится. Майя полна — засыпает самый старый активный токен.
    fn place_maya_view(&mut self, sutra_id: u32, position: [i16; 3], mass: u8, temperature: u8, event_id: u64) {
        let maya_id = self.ashti.level_id() * 100 + 10;
        if self.ashti.find_token_by_sutra_id(maya_id, sutra_id).is_some() {
            // Взгляд уже есть: внимание к нему; уснувший — просыпается.
            if let Some(idx) = self.ashti.touch_token(maya_id, sutra_id, event_id) {
                self.ashti.push_to_frontier(maya_id, idx);
            }
            return;
        }
        let mut maya_tok = Token::new(sutra_id, maya_id, position, event_id);
        maya_tok.mass = mass;
        maya_tok.temperature = temperature;
        maya_tok.valence = 1;
        maya_tok.state = axiom_core::STATE_ACTIVE;
        match self.ashti.inject_token(maya_id, maya_tok) {
            Ok(token_idx) => {
                // CR-TD-01 fix: добавить во frontier → check_decay → STATE_SLEEPING
                self.ashti.push_to_frontier(maya_id, token_idx);
            }
            Err(_) => {
                // MAYA заполнена — вытесняем самый старый E1-fix токен и повторяем
                self.ashti.sleep_oldest_active_token(maya_id);
                if let Ok(idx) = self.ashti.inject_token(maya_id, maya_tok) {
                    self.ashti.push_to_frontier(maya_id, idx);
                }
            }
        }
    }

    fn handle_inject_frame_anchor(&mut self, cmd: &UclCommand) -> UclResult {
        let p = read_frame_anchor_payload(&cmd.payload);
        let domain_id = p.target_domain_id;

        // GUARDIAN: FRAME_ANCHOR-записи в SUTRA только в состоянии DREAMING
        if let Some(_veto) = self.guardian.check_frame_anchor_sutra_write(
            cmd.flags,
            domain_id,
            self.dream_phase_state,
        ) {
            return make_result(
                cmd.command_id,
                CommandStatus::SystemError,
                error_codes::GUARDIAN_VIOLATION,
                0,
            );
        }

        if self.ashti.index_of(domain_id).is_none() {
            return make_result(
                cmd.command_id,
                CommandStatus::SystemError,
                error_codes::DOMAIN_NOT_FOUND,
                0,
            );
        }

        let event_id = self.next_event_id();
        let sutra_id = if p.proposed_sutra_id != 0 {
            p.proposed_sutra_id
        } else {
            self.sutra_id(SourceKind::External, event_id)
        };

        let mut token = Token::new(sutra_id, domain_id, p.position, event_id);
        token.type_flags = p.type_flags;
        token.state = p.state;
        token.mass = p.mass;
        token.temperature = p.temperature;
        token.valence = p.valence;
        token.lineage_hash = p.lineage_hash;

        let level = self.ashti.level_id();
        // Сущность уже в Сутре (перенесена сном) — второй токен не заводится.
        if domain_id == level * 100 && self.place_is_sutra(sutra_id) {
            self.receiving.release(sutra_id);
            return make_result(cmd.command_id, CommandStatus::Success, error_codes::OK, 0);
        }
        let result = match self.ashti.inject_token(domain_id, token) {
            Ok(_) => {
                // Одна сущность — один токен, приёмная (docs/specs/spec-receiving.md):
                // новый кадр в опыте — сущность в приёмной, токен в опыте — взгляд;
                // кадр, перенесённый сном в Сутру, приёмная отпускает (номер тот же).
                if domain_id == level * 100 + 9 && !self.place_is_sutra(sutra_id) {
                    self.receiving.admit(token);
                } else if domain_id == level * 100 {
                    self.receiving.release(sutra_id);
                }
                make_result(cmd.command_id, CommandStatus::Success, error_codes::OK, 1)
            }
            Err(_) => make_result(
                cmd.command_id,
                CommandStatus::SystemError,
                error_codes::CAPACITY_EXCEEDED,
                0,
            ),
        };

        // Регистрировать модальность Frame-анкера в EXPERIENCE для CrossModalDetector.
        // Позиционная эвристика: L0-перцептуальные якоря → отрицательный X;
        // subsystem-якоря (text) → положительный X. Работает без изменений протокола.
        let exp_domain_id = self.ashti.level_id() * 100 + 9;
        if domain_id == exp_domain_id {
            use axiom_experience::Modality;
            let modality = if p.position[0] < 0 { Modality::Vision } else { Modality::Text };
            self.context_recognizer.register_frame_modality(sutra_id, modality);
        }

        result
    }

    fn handle_bond_tokens(&mut self, cmd: &UclCommand) -> UclResult {
        let p = read_bond_tokens_payload(&cmd.payload);

        if self.ashti.index_of(p.domain_id).is_none() {
            return make_result(
                cmd.command_id,
                CommandStatus::SystemError,
                error_codes::DOMAIN_NOT_FOUND,
                0,
            );
        }

        let event_id = self.next_event_id();
        let mut conn = Connection::new(p.source_id, p.target_id, p.domain_id, event_id);
        conn.link_type = p.link_type;
        conn.strength = p.strength.max(0.001);
        conn.flags = p.conn_flags | FLAG_ACTIVE;
        // Кодируем origin_domain и role_id участника в reserved_gate[0..4]
        conn.reserved_gate[0] = (p.origin_domain >> 8) as u8;
        conn.reserved_gate[1] = (p.origin_domain & 0xFF) as u8;
        conn.reserved_gate[2] = (p.role_id >> 8) as u8;
        conn.reserved_gate[3] = (p.role_id & 0xFF) as u8;

        match self.ashti.inject_connection(p.domain_id, conn) {
            Ok(_) => make_result(cmd.command_id, CommandStatus::Success, error_codes::OK, 1),
            Err(_) => make_result(
                cmd.command_id,
                CommandStatus::SystemError,
                error_codes::CAPACITY_EXCEEDED,
                0,
            ),
        }
    }

    fn handle_reinforce_frame(&mut self, cmd: &UclCommand) -> UclResult {
        let p = read_reinforce_frame_payload(&cmd.payload);
        // Усиливаем Frame-анкер в EXPERIENCE (domain_id=109 для level_id=1)
        let experience_domain = self.ashti.level_id() * 100 + 9;
        if self.ashti.reinforce_token(
            experience_domain,
            p.anchor_id,
            p.delta_mass,
            p.delta_temperature,
        ) {
            make_result(cmd.command_id, CommandStatus::Success, error_codes::OK, 0)
        } else {
            make_result(
                cmd.command_id,
                CommandStatus::SystemError,
                error_codes::DOMAIN_NOT_FOUND,
                0,
            )
        }
    }

    fn handle_unfold_frame(&mut self, cmd: &UclCommand) -> UclResult {
        let p = read_unfold_frame_payload(&cmd.payload);
        let level = self.ashti.level_id();
        let experience_domain = level * 100 + 9;
        let sutra_domain = level * 100;
        let target_domain = p.target_domain_id;

        if self.ashti.index_of(target_domain).is_none() {
            return make_result(
                cmd.command_id,
                CommandStatus::SystemError,
                error_codes::DOMAIN_NOT_FOUND,
                0,
            );
        }

        // Найти Frame: сначала в EXPERIENCE, потом в SUTRA
        let source_domain = if let Some(idx) = self.ashti.index_of(experience_domain) {
            if let Some(state) = self.ashti.state(idx) {
                if state.tokens.iter().any(|t| t.sutra_id == p.frame_anchor_id) {
                    experience_domain
                } else {
                    sutra_domain
                }
            } else {
                sutra_domain
            }
        } else {
            sutra_domain
        };

        let restored = {
            let idx = match self.ashti.index_of(source_domain) {
                Some(i) => i,
                None => {
                    return make_result(
                        cmd.command_id,
                        CommandStatus::SystemError,
                        error_codes::DOMAIN_NOT_FOUND,
                        0,
                    )
                }
            };
            let state = match self.ashti.state(idx) {
                Some(s) => s,
                None => {
                    return make_result(
                        cmd.command_id,
                        CommandStatus::SystemError,
                        error_codes::DOMAIN_NOT_FOUND,
                        0,
                    )
                }
            };
            match restore_frame_from_anchor(p.frame_anchor_id, state) {
                Ok(r) => r,
                Err(_) => {
                    return make_result(
                        cmd.command_id,
                        CommandStatus::SystemError,
                        error_codes::INVALID_PAYLOAD,
                        0,
                    )
                }
            }
        };

        // Взгляд того же кадра в target_domain: номер сущности не меняется
        // (одна сущность — один токен, docs/specs/spec-one-token.md, правило 5).
        // В домене не больше одного взгляда на номер (правило 3): повторная развёртка
        // в тот же домен ничего не добавляет.
        let new_anchor_id = restored.anchor.sutra_id;
        let already_there = self
            .ashti
            .index_of(target_domain)
            .and_then(|i| self.ashti.state(i))
            .is_some_and(|st| st.tokens.iter().any(|t| t.sutra_id == new_anchor_id));
        if already_there {
            return make_result(cmd.command_id, CommandStatus::Success, error_codes::OK, 0);
        }

        let event_id = self.next_event_id();
        let mut new_anchor = restored.anchor;
        new_anchor.domain_id = target_domain;
        new_anchor.last_event_id = event_id;

        if self.ashti.inject_token(target_domain, new_anchor).is_err() {
            return make_result(
                cmd.command_id,
                CommandStatus::SystemError,
                error_codes::CAPACITY_EXCEEDED,
                0,
            );
        }

        // Создать BondTokens к каждому участнику
        let mut bonds_created = 0u16;
        for participant in &restored.participants {
            let bond_event_id = self.next_event_id();
            let mut conn = Connection::new(
                new_anchor_id,
                participant.sutra_id,
                target_domain,
                bond_event_id,
            );
            conn.link_type = participant.role_link_type;
            conn.flags = FLAG_ACTIVE;
            conn.reserved_gate[0] = (participant.origin_domain_id >> 8) as u8;
            conn.reserved_gate[1] = (participant.origin_domain_id & 0xFF) as u8;
            conn.reserved_gate[2] = (participant.role_link_type >> 8) as u8;
            conn.reserved_gate[3] = (participant.role_link_type & 0xFF) as u8;
            if self.ashti.inject_connection(target_domain, conn).is_ok() {
                bonds_created += 1;
            }
        }

        self.frame_weaver.stats.unfold_requests += 1;
        make_result(
            cmd.command_id,
            CommandStatus::Success,
            error_codes::OK,
            bonds_created + 1,
        )
    }

    fn handle_tick_forward(&mut self, cmd: &UclCommand) -> UclResult {
        self.tick_count += 1;
        let had_intake = self.had_intake_this_tick;
        self.had_intake_this_tick = false;

        let count = match self.dream_phase_state {
            DreamPhaseState::Wake => self.tick_wake(had_intake),
            DreamPhaseState::FallingAsleep => self.tick_falling_asleep(),
            DreamPhaseState::Dreaming => self.tick_dreaming(),
            DreamPhaseState::Waking => self.tick_waking(),
            DreamPhaseState::Resting => self.tick_resting(),
        };

        make_result(
            cmd.command_id,
            CommandStatus::Success,
            error_codes::OK,
            count,
        )
    }

    // ── DREAM state ticks ──────────────────────────────────────────────────────

    fn tick_wake(&mut self, had_intake: bool) -> u16 {
        let t = self.tick_count;
        let s = self.tick_schedule.clone();

        // Сброс бюджета тика (S5: TickBudget)
        self.tick_budget_start = std::time::Instant::now();

        // Hot path: физика всех 11 доменов каждый тик
        let events = self.ashti.tick();
        let count = events.len() as u16;
        // Применить TokenDecayed события: перевести состарившиеся токены в STATE_SLEEPING
        self.apply_token_decay_events(&events);
        self.pending_events.extend(events);

        // Warm path: tension traces
        if s.tension_check_interval > 0 && t.is_multiple_of(s.tension_check_interval as u64) {
            let impulses = self.ashti.arbiter_heartbeat_pulse(t, true);
            for mut token in impulses {
                token.type_flags |= axiom_core::TOKEN_FLAG_IMPULSE;
                let max_role = self.layer_priority_max_role();
                if max_role < 8 {
                    let _ = orchestrator::route_token_limited(self, token, max_role);
                } else {
                    let _ = orchestrator::route_token(self, token);
                }
            }
        }

        // Warm path: goal impulses
        if s.goal_check_interval > 0 && t.is_multiple_of(s.goal_check_interval as u64) {
            let goals = self
                .ashti
                .generate_goal_impulses(t, s.goal_check_interval as u64);
            for impulse in goals {
                let mut token = impulse.pattern;
                token.type_flags |= axiom_core::TOKEN_FLAG_IMPULSE;
                let max_role = self.layer_priority_max_role();
                if max_role < 8 {
                    let _ = orchestrator::route_token_limited(self, token, max_role);
                } else {
                    let _ = orchestrator::route_token(self, token);
                }
            }
        }

        // OBS/тест: принудительный DREAM по интервалу (N6 — только тесты, в production dream_interval=0)
        if s.dream_interval > 0 && t.is_multiple_of(s.dream_interval as u64) {
            let _ = self.dream_propose();
        }

        // Cold path: адаптация порогов
        if s.adaptation_interval > 0 && t.is_multiple_of(s.adaptation_interval as u64) {
            let _ = self.run_adaptation();
        }

        // Пределы железа: давление памяти для приёмной (spec-receiving §7).
        if self.memory_budget.is_some()
            && s.memory_check_interval > 0
            && t.is_multiple_of(s.memory_check_interval as u64)
        {
            if let Some(available) = crate::receiving::memory::read_mem_available() {
                self.report_available_memory(available);
            }
        }

        // Cold path: memory pressure GC — срабатывает немедленно, минуя horizon_gc_interval (S2)
        let pressure = s.memory_pressure_threshold_bytes;
        if pressure > 0
            && self.ashti.experience().estimate_memory_bytes() as u64 > pressure
        {
            let _ = self.run_horizon_gc();
        }

        // Cold path: экспорт навыков при накоплении опыта (S2)
        if self.ashti.experience().should_trigger_export() {
            let _ = self.export_skills();
        }

        // Cold path: horizon GC
        if s.horizon_gc_interval > 0 && t.is_multiple_of(s.horizon_gc_interval as u64) {
            let _ = self.run_horizon_gc();
        }

        // Cold path: reconcile
        if s.reconcile_interval > 0 && t.is_multiple_of(s.reconcile_interval as u64) {
            // Живые вне доменов: сущности приёмной и концы связей ролей — точки
            // «домен + позиция» (`RolePoint`, КТ1 шаг 3в): номер реестра без токена.
            let mut alive: std::collections::HashSet<u32> =
                self.receiving.ids_after(0, usize::MAX).into_iter().collect();
            alive.extend(
                self.receiving
                    .registry()
                    .rows()
                    .into_iter()
                    .filter(|r| r.kind == SourceKind::RolePoint)
                    .map(|r| r.id),
            );
            let _ = self.ashti.reconcile_all_with(&alive);
        }

        // Cold path: subsystem gravity (PRIM-TD-03)
        // Очистка Майи раз в N тиков: отпускаются взгляды без внимания за окно
        // (последнее событие раньше прошлой очистки) и уснувшие; запертые якоря
        // остаются. Сущности приёмной не трогаются — их судьбу решает сон.
        if s.maya_cleanup_interval > 0 && t.is_multiple_of(s.maya_cleanup_interval as u64) {
            let maya_id = self.ashti.level_id() * 100 + 10;
            let released = self
                .ashti
                .release_unattended(maya_id, self.maya_cleanup_mark);
            self.maya_cleanup_mark = self.com_next_id;
            self.maya_released_last = released;
            self.maya_released_total += released as u64;
        }

        // Медленное смысловое смещение — Values pull/push + Abstractions pull.
        // НЕ в apply_gravity_batch — горячий путь не трогаем.
        if s.subsystem_gravity_interval > 0
            && t.is_multiple_of(s.subsystem_gravity_interval as u64)
            && !self.subsystem_gravity_rules.is_empty()
        {
            let maya_id = self.ashti.level_id() * 100 + 10;
            if let Some(idx) = self.ashti.index_of(maya_id) {
                let rules = self.subsystem_gravity_rules.as_slice();
                if let Some(state) = self.ashti.state_mut(idx) {
                    crate::subsystem_gravity::apply_subsystem_gravity(state, rules);
                }
            }
        }

        // Cold path: snapshot + prune
        if s.snapshot_interval > 0 && t.is_multiple_of(s.snapshot_interval as u64) {
            let _ = self.snapshot_and_prune();
        }

        // Over-Domain components
        let mut components = std::mem::take(&mut self.over_domain_components);
        for component in &mut components {
            let interval = component.on_tick_interval();
            if interval > 0 && t.is_multiple_of(interval as u64) {
                if let Ok(cmds) = component.on_tick(t, &self.ashti) {
                    for cmd in cmds {
                        let _ = self.process_command(&cmd);
                    }
                }
            }
        }
        self.over_domain_components = components;

        // FrameWeaver. В запасе приёмной (90 % и выше) ткач нового не берёт:
        // рождение кадра — новая сущность в приёмной (spec-receiving.md §6).
        let fw_interval = self.frame_weaver.on_tick_interval();
        if fw_interval > 0
            && t.is_multiple_of(fw_interval as u64)
            && self.receiving.fatigue() < Fatigue::Reserve
        {
            let before = self.frame_weaver.stats.crystallizations_approved;
            let _ = self.frame_weaver.on_tick(t, &self.ashti);
            if self.frame_weaver.stats.crystallizations_approved > before {
                self.last_crystallization_tick = t;
            }
            let fw_commands = self.frame_weaver.drain_commands();
            for fw_cmd in fw_commands {
                let _ = self.process_command(&fw_cmd);
            }
            // Обновить окно совместной активации: текущие кандидаты → последний активный тик
            for lineage in self.frame_weaver.active_candidate_lineages() {
                self.co_activation_window.insert(lineage, t);
            }
            // GC: удалить записи старше 500 тиков
            self.co_activation_window.retain(|_, &mut last| t.saturating_sub(last) < 500);
        }

        // Phase C coordinator: AE → sync → CR → sync → NA
        if t % 5 == 0 {
            self.axial_evaluator
                .sync_primary_subsystem(self.context_recognizer.sutra_store().dominant_primary());
            if let Ok(cmds) = self.axial_evaluator.on_tick(t, &self.ashti) {
                for cmd in cmds {
                    let _ = self.process_command(&cmd);
                }
            }
            let axial = self.axial_evaluator.storage().store().clone();
            self.context_recognizer.sync_axial_store(&axial);
            self.neural_advisor.sync_axial_store(&axial);
        }
        if t % 7 == 0 {
            if let Ok(cmds) = self.context_recognizer.on_tick(t, &self.ashti) {
                for cmd in cmds {
                    let _ = self.process_command(&cmd);
                }
            }
            // После on_tick: создать TensionTrace для каждой разрешённой дилеммы.
            // temperature=255 → след живёт ~255 тиков при TENSION_DECAY=1.
            for created_at in self.context_recognizer.drain_resolution_tensions() {
                use axiom_core::TOKEN_FLAG_DILEMMA;
                let exp_domain_id = self.ashti.level_id() * 100 + 9;
                let trace_id = self.sutra_id(SourceKind::Tension, created_at);
                let mut tok = Token::new(
                    trace_id,
                    exp_domain_id,
                    [0i16; 3],
                    created_at,
                );
                tok.type_flags = TOKEN_FLAG_DILEMMA;
                // temperature=127: ниже TENSION_DRAIN_THRESHOLD(128) → не дрейнится как hot impulse.
                // Живёт ~1270 тиков (127 cool-циклов × tension_check_interval=10).
                tok.temperature = 127;
                self.ashti.experience_mut().add_tension_trace(tok, 127, created_at);
            }
            self.neural_advisor
                .sync_sutra_store(self.context_recognizer.sutra_store());
            self.neural_advisor
                .sync_activity_trace(self.context_recognizer.activity_trace_snapshot());
        }
        if t % 11 == 0 {
            if let Ok(cmds) = self.neural_advisor.on_tick(t, &self.ashti) {
                for cmd in cmds {
                    let _ = self.process_command(&cmd);
                }
            }
        }
        if t % 13 == 0 {
            let mut advisories = self.neural_advisor.poll_advisories();
            advisories.extend(self.axial_evaluator.drain_pending_advisories());
            self.over_domain_arbiter.tick_with_stores(
                t,
                &advisories,
                self.context_recognizer.sutra_store_mut(),
            );
            // V3: применить octant overrides от Arbiter к AxialEvaluatorStorage
            for (sutra_id, octant_idx) in self.over_domain_arbiter.drain_octant_overrides() {
                let octant = octant_from_idx(octant_idx);
                self.axial_evaluator.storage_mut().override_octant(sutra_id, octant);
            }
            // V3: маршрутизировать unrouted feedback → AxialEvaluator
            use crate::over_domain::axial_evaluator::AXIAL_EVALUATOR_SOURCE_ID;
            for (source_id, advisory_id, outcome) in
                self.over_domain_arbiter.drain_unrouted_feedback()
            {
                if source_id == AXIAL_EVALUATOR_SOURCE_ID {
                    self.axial_evaluator.on_feedback(advisory_id, outcome);
                }
            }
        }

        // DreamScheduler: проверить триггеры засыпания
        let snapshot = self.collect_fatigue_snapshot();
        let decision = self.dream_scheduler.on_wake_tick(t, snapshot, had_intake);
        // Запас приёмной (90 % и выше) — сон при первом простое (spec-receiving §6).
        if !had_intake && self.receiving.fatigue() == Fatigue::Reserve {
            self.transition_to_falling_asleep(SleepTrigger::Fatigue { fatigue_score: 255 });
        } else if let SleepDecision::GoToSleep(kind) = decision {
            let trigger = sleep_trigger_from_kind(kind, &self.dream_scheduler);
            self.transition_to_falling_asleep(trigger);
        }

        // Waves: каждые 19 тиков в WAKE — поднять внутренний ветер.
        if t % WAVES_TICK_INTERVAL == 0 {
            let waves_view = WavesView {
                tick: t,
                causal_time: self.com_next_id,
                had_intake,
                dream_phase: self.dream_phase_state,
                context_recognizer: &self.context_recognizer,
                axial_evaluator: &self.axial_evaluator,
                frame_weaver: &self.frame_weaver,
            };
            let waves_cmds = self.waves.on_tick(&waves_view);
            for cmd in waves_cmds {
                let _ = self.process_command(&cmd);
            }
        }

        // Sensorium: собрать срез после всех OD-компонентов.
        // Pre-data вычисляется до SensoriumView чтобы не конфликтовать по borrow.
        // domain_summaries — только при State/Full (каждые 8 тиков), не каждый тик. §4 спеки.
        let trace_count = self.ashti.experience().trace_count();
        let tension_count = self.ashti.experience().tension_count();
        let sensorium_level = self.sensorium.schedule.peek_level(t);
        let domain_summaries: Option<Vec<crate::over_domain::SensoriumDomainSummary>> =
            if sensorium_level >= crate::over_domain::CollectionLevel::State {
                Some(
                    self.ashti
                        .all_states()
                        .into_iter()
                        .map(|(domain_id, state)| {
                            let temp_avg = if state.tokens.is_empty() {
                                0u8
                            } else {
                                let sum: u64 =
                                    state.tokens.iter().map(|t| t.temperature as u64).sum();
                                (sum / state.tokens.len() as u64) as u8
                            };
                            crate::over_domain::SensoriumDomainSummary {
                                domain_id,
                                token_count: state.token_count(),
                                connection_count: state.connection_count(),
                                temperature_avg: temp_avg,
                            }
                        })
                        .collect(),
                )
            } else {
                None
            };
        let last_crystallization_tick = self.last_crystallization_tick;
        let guardian_vetoes_since_wake = self.guardian.stats().vetoes_since_wake;

        let last_dream_summary = self.last_dream_summary.as_ref().map(|s| {
            crate::over_domain::SensoriumDreamSummary {
                cycle_id: s.cycle_id,
                started_at_tick: s.started_at_tick,
                ended_at_tick: s.ended_at_tick,
                proposals_accepted: s.proposals_accepted,
                proposals_rejected: s.proposals_rejected,
                sutra_written: s.sutra_written,
            }
        });

        // SensoriumView строится из отдельных полей → borrow checker доволен.
        let sensorium_view = SensoriumView {
            tick: t,
            causal_time: self.com_next_id,
            dream_phase: self.dream_phase_state,
            dream_stats: &self.dream_phase_stats,
            context_recognizer: &self.context_recognizer,
            axial_evaluator: &self.axial_evaluator,
            frame_weaver: &self.frame_weaver,
            over_domain_arbiter: &self.over_domain_arbiter,
            neural_advisor: &self.neural_advisor,
            waves: &self.waves,
            trace_count,
            tension_count,
            domain_summaries,
            last_crystallization_tick,
            guardian_vetoes_since_wake,
            last_dream_summary,
        };
        self.sensorium.collect(&sensorium_view);

        count
    }

    fn tick_falling_asleep(&mut self) -> u16 {
        // Один тик: финализируем горячий путь, запускаем DreamCycle
        let events = self.ashti.tick();
        let count = events.len() as u16;
        self.pending_events.extend(events);

        let trigger = self
            .falling_asleep_trigger
            .take()
            .unwrap_or(SleepTrigger::Idle { idle_ticks: 0 });
        let fatigue = self.falling_asleep_fatigue;
        let event_id = self.com_next_id;

        // Собрать proposals от FrameWeaver с учётом temporal co-activation
        let tick_now = self.tick_count;
        let proposals = self.frame_weaver.dream_propose(&self.ashti, tick_now);
        for mut p in proposals {
            // Приоритет +20 если anchor недавно (< 200 тиков) участвовал в Frame-кандидате
            if let DreamProposalKind::Promotion { anchor_id, .. } = &p.kind {
                // окно — по lineage_hash кадра: номер у кандидата появляется только при рождении
                let lineage = match self.receiving.registry.source_of(*anchor_id) {
                    Some((SourceKind::Frame, key)) => Some(key),
                    _ => None,
                };
                if let Some(&last_active) = lineage.and_then(|l| self.co_activation_window.get(&l)) {
                    if tick_now.saturating_sub(last_active) < 200 {
                        p.priority = p.priority.saturating_add(20);
                    }
                }
            }
            self.dream_cycle.submit(p);
        }

        self.dream_cycle
            .start_cycle(self.tick_count, event_id, trigger, fatigue);
        self.dream_phase_state = DreamPhaseState::Dreaming;
        // V1.0: DreamPhaseEvent::FallingAsleepToDreaming — событие зафиксировано в stats,
        // полная рассылка через EventBus добавляется в Этапе 6.

        count
    }

    fn tick_dreaming(&mut self) -> u16 {
        self.dream_phase_stats.total_dream_ticks += 1;

        // Critical interrupt: если в буфере есть команда — просыпаемся
        if !self.dream_priority_buffer.is_empty() {
            self.interrupt_sleep_transfer();
            self.transition_to_waking(WakeReason::CriticalSignal { source: 0 });
            return 0;
        }

        // Reduced heartbeat: только физика (упрощённо — полный tick ASHTI)
        // V2.0: тикать только DREAM(107) и EXPERIENCE(109)
        let events = self.ashti.tick();
        self.pending_events.extend(events);

        // Перенос приёмной в Сутру идёт шагами — после цикла сна (spec-sleep.md).
        if let Some(mut acc) = self.sleep_transfer_acc.take() {
            if self.sleep_transfer_step(&mut acc) {
                let (depth_ok, depth_failed) = self.apply_dream_depth_update();
                acc.cycle_commands_ok += depth_ok;
                acc.cycle_commands_failed += depth_failed;
                self.last_sleep_transfer = Some(acc);
                self.discover_subsystem_candidates();
                self.enter_rest();
            } else {
                self.sleep_transfer_acc = Some(acc);
            }
            return 0;
        }

        let tick = self.tick_count;
        let event_id = self.com_next_id;

        let result = self.dream_cycle.advance(tick, &self.ashti, event_id);

        match result {
            crate::over_domain::CycleAdvanceResult::InProgress => {}
            crate::over_domain::CycleAdvanceResult::Complete
            | crate::over_domain::CycleAdvanceResult::NotActive => {
                let (ok, failed) = self.apply_dream_cycle_commands();
                self.sleep_transfer_acc = Some(SleepTransfer {
                    cycle_commands_ok: ok,
                    cycle_commands_failed: failed,
                    ..Default::default()
                });
                self.sleep_transfer_cursor = 0;
                self.sleep_transfer_event = self.next_event_id();
            }
            crate::over_domain::CycleAdvanceResult::Timeout => {
                let max = 50_000; // default — cycle config не публичен в этой версии
                self.transition_to_waking(WakeReason::Timeout {
                    max_dream_duration: max,
                });
            }
        }

        0
    }

    /// Отдых после сна (spec-sleep.md): входа нет, физика доменов идёт свободно —
    /// токены смещаются (сны). Пробуждение — по внутренней причине (команда в
    /// буфере), по внешней (вход снаружи — `wake_on_input`) или от скуки, когда
    /// отдых кончился.
    fn tick_resting(&mut self) -> u16 {
        if !self.dream_priority_buffer.is_empty() {
            self.transition_to_waking(WakeReason::CriticalSignal { source: 0 });
            return 0;
        }
        let events = self.ashti.tick();
        let count = events.len() as u16;
        self.apply_token_decay_events(&events);
        self.pending_events.extend(events);
        if self.tick_count >= self.rest_until {
            self.transition_to_waking(WakeReason::Boredom);
        }
        count
    }

    /// Сон кончился (перенос завершён): отдых k × время сна, k = `rest_factor`.
    fn enter_rest(&mut self) {
        self.last_sleep_ticks = self.tick_count.saturating_sub(self.dream_started_at);
        let rest = self.last_sleep_ticks * self.tick_schedule.rest_factor as u64;
        if rest == 0 {
            self.transition_to_waking(WakeReason::CycleComplete);
            return;
        }
        self.rest_until = self.tick_count + rest;
        self.dream_phase_state = DreamPhaseState::Resting;
    }

    /// Перенос прерван (сторож, критическая команда): уже перенесённое остаётся
    /// в Сутре, остальное — в приёмной до следующего сна.
    fn interrupt_sleep_transfer(&mut self) {
        if let Some(mut acc) = self.sleep_transfer_acc.take() {
            acc.interrupted = true;
            self.last_sleep_transfer = Some(acc);
        }
    }

    /// Вход снаружи (дверь) во время сна или отдыха (spec-sleep.md). Отдых —
    /// внешняя причина проснуться, вход принимается. Сон (и засыпание) — внешний
    /// поток не пишется: без пометки «безопасность» — отказ «сплю»; с пометкой —
    /// сторож будит, перенос прерывается, вход принимается.
    fn wake_on_input(&mut self, safety: bool) -> Result<(), u16> {
        match self.dream_phase_state {
            DreamPhaseState::Wake | DreamPhaseState::Waking => Ok(()),
            DreamPhaseState::Resting => {
                self.transition_to_waking(WakeReason::ExternalSignal);
                Ok(())
            }
            DreamPhaseState::FallingAsleep | DreamPhaseState::Dreaming => {
                if !safety {
                    return Err(error_codes::RECEIVING_ASLEEP);
                }
                self.interrupt_sleep_transfer();
                self.transition_to_waking(WakeReason::ExternalSignal);
                Ok(())
            }
        }
    }

    /// Конец сессии (пользователь ушёл, процесс живёт) — повод для сна: сон,
    /// отдых, пробуждение обычным порядком (docs/design.md, раздел 7).
    pub fn end_session(&mut self) {
        if self.dream_phase_state == DreamPhaseState::Wake {
            self.transition_to_falling_asleep(SleepTrigger::ExplicitCommand { source: SESSION_END_SOURCE });
        }
    }

    /// Перед выключением: сон до конца (перенос), без отдыха. Возвращает итог
    /// переноса; `None` — не уложились в `max_ticks`.
    pub fn sleep_before_shutdown(&mut self, max_ticks: u32) -> Option<SleepTransfer> {
        let tick = UclCommand::new(OpCode::TickForward, 0, 100, 0);
        // Уже отдыхаем или просыпаемся — сон этого цикла кончился.
        if matches!(self.dream_phase_state, DreamPhaseState::Resting | DreamPhaseState::Waking) {
            return self.last_sleep_transfer;
        }
        if self.dream_phase_state == DreamPhaseState::Wake {
            self.transition_to_falling_asleep(SleepTrigger::ExplicitCommand { source: SHUTDOWN_SOURCE });
        }
        for _ in 0..max_ticks {
            self.process_command(&tick);
            if !matches!(self.dream_phase_state, DreamPhaseState::FallingAsleep | DreamPhaseState::Dreaming) {
                return self.last_sleep_transfer;
            }
        }
        None
    }

    /// Состояние сна (бодрствование, засыпание, сон, отдых, пробуждение).
    pub fn sleep_state(&self) -> DreamPhaseState {
        self.dream_phase_state
    }

    /// Сколько тиков длился последний сон (засыпание → конец переноса).
    pub fn last_sleep_ticks(&self) -> u64 {
        self.last_sleep_ticks
    }

    /// H1: кластеризация approved EmergentPrimitives в SubsystemCandidate'ы.
    /// Вызывается один раз за DREAM-цикл (на Complete).
    fn discover_subsystem_candidates(&mut self) {
        let min_primitives = self.genome.emergent_subsystems.as_ref()
            .map_or(2, |r| r.min_primitives);
        let primitives: Vec<_> = self.neural_advisor.emergent_store().get_all().to_vec();
        let clusters = cluster_emergent_primitives(&primitives, &self.subsystem_candidate_store);
        let event_id = self.com_next_id;
        for (octant, ids) in clusters {
            if ids.len() >= min_primitives {
                self.subsystem_candidate_store.insert(ids, octant, event_id);
            }
        }
    }

    fn tick_waking(&mut self) -> u16 {
        // Размораживаем Critical-буфер
        let buffered: Vec<UclCommand> = self.dream_priority_buffer.drain(..).collect();
        for cmd in buffered {
            let _ = self.process_command(&cmd);
        }

        let events = self.ashti.tick();
        let count = events.len() as u16;
        self.pending_events.extend(events);

        let tick = self.tick_count;
        self.dream_scheduler.on_dream_finished(tick);
        self.dream_phase_stats.last_wake_tick = tick;

        let (base_approved, base_vetoed, base_sutra) = self.fw_base_at_dream_start;
        self.last_dream_summary = Some(crate::broadcast::LastDreamSummary {
            cycle_id: self.dream_phase_stats.total_sleeps,
            started_at_tick: self.dream_started_at,
            ended_at_tick: tick,
            proposals_accepted: self.frame_weaver.stats.crystallizations_approved
                .saturating_sub(base_approved) as u32,
            proposals_rejected: self.frame_weaver.stats.crystallizations_vetoed
                .saturating_sub(base_vetoed) as u32,
            sutra_written: self.frame_weaver.stats.frames_in_sutra
                .saturating_sub(base_sutra) as u32
                + self.last_sleep_transfer.map_or(0, |t| t.moved),
            fatigue_before: self.falling_asleep_fatigue,
            fatigue_after: self.dream_scheduler.current_fatigue(),
        });

        self.dream_phase_state = DreamPhaseState::Wake;
        self.frame_weaver.on_dream_wake();
        self.guardian.reset_wake_stats();
        self.sensorium.on_dream_wake();
        self.waves.on_dream_wake();

        count
    }

    // ── переходы состояний ────────────────────────────────────────────────────

    fn transition_to_falling_asleep(&mut self, trigger: SleepTrigger) {
        let fatigue = self.dream_scheduler.current_fatigue();
        self.falling_asleep_trigger = Some(trigger);
        self.falling_asleep_fatigue = fatigue;
        self.dream_phase_state = DreamPhaseState::FallingAsleep;
        self.last_sleep_transfer = None;
        self.dream_phase_stats.total_sleeps += 1;
        self.dream_started_at = self.tick_count;
        self.fw_base_at_dream_start = (
            self.frame_weaver.stats.crystallizations_approved,
            self.frame_weaver.stats.crystallizations_vetoed,
            self.frame_weaver.stats.frames_in_sutra,
        );
    }

    fn transition_to_waking(&mut self, reason: WakeReason) {
        // Прерванным считается только сон; пробуждение из отдыха — обычный порядок.
        let is_interrupted = self.dream_phase_state != DreamPhaseState::Resting
            && !matches!(
                reason,
                WakeReason::CycleComplete | WakeReason::Timeout { .. } | WakeReason::Boredom
            );
        if is_interrupted {
            self.dream_phase_stats.interrupted_dreams += 1;
        }
        self.dream_phase_state = DreamPhaseState::Waking;
    }

    /// Выполнить команды цикла сна. Возвращает (выполнено, отказано) — ответы
    /// ядра больше не выбрасываются (DEFERRED: «Сон глотает ответы ядра»).
    fn apply_dream_cycle_commands(&mut self) -> (u32, u32) {
        let cmds = self.dream_cycle.drain_commands();
        let (mut ok, mut failed) = (0, 0);
        for cmd in cmds {
            if self.process_command(&cmd).error_code == error_codes::OK {
                ok += 1;
            } else {
                failed += 1;
            }
        }
        (ok, failed)
    }

    /// Перенос сном (spec-receiving §8, spec-sleep.md, решение 2026-12-05): подтверждённые
    /// новички приёмной — узнанные повторно, с «безопасностью», кадры — переходят
    /// в Сутру (номер тот же, сущность запертая); состав становится связями в
    /// Сутре, участники кадра — связями ролей. Разовые отпускаются вместе со
    /// взглядами; номер остаётся в реестре. Сутра не приняла (полна) — сущность
    /// остаётся в приёмной, счёт «отказано».
    /// Шаг переноса: не больше `sleep_transfer_batch` новичков по порядку номеров.
    /// Возвращает `true`, когда перенос текущего сна закончен.
    fn sleep_transfer_step(&mut self, acc: &mut SleepTransfer) -> bool {
        let batch = match self.tick_schedule.sleep_transfer_batch {
            0 => usize::MAX,
            n => n as usize,
        };
        let ids = self.receiving.ids_after(self.sleep_transfer_cursor, batch);
        for &id in &ids {
            self.sleep_transfer_cursor = id;
            self.transfer_one(id, acc);
        }
        ids.len() < batch || self.receiving.ids_after(self.sleep_transfer_cursor, 1).is_empty()
    }

    /// Перенос одного новичка сном. Одна сущность не прерывается.
    fn transfer_one(&mut self, id: u32, out: &mut SleepTransfer) {
        use axiom_core::{STATE_LOCKED, TOKEN_FLAG_FRAME_ANCHOR, TOKEN_FLAG_PROMOTED_FROM_EXPERIENCE};
        let level = self.ashti.level_id();
        let sutra = level * 100;
        let experience = level * 100 + 9;
        let event_id = self.sleep_transfer_event;
        let Some(&entity) = self.receiving.entity(id) else {
            return;
        };
        if !self.receiving.is_confirmed(id) {
            self.receiving.release(id);
            self.ashti.remove_views(id);
            out.released += 1;
            return;
        }
        if self.place_is_sutra(id) {
            self.receiving.release(id);
            out.moved += 1;
            return;
        }
        let parts = self.receiving.parts_of(id).to_vec();
        let is_frame = entity.type_flags & TOKEN_FLAG_FRAME_ANCHOR != 0;
        let mut t = entity;
        t.domain_id = sutra;
        t.state = STATE_LOCKED;
        t.last_event_id = event_id;
        if is_frame {
            t.type_flags |= TOKEN_FLAG_PROMOTED_FROM_EXPERIENCE;
        }
        if self.ashti.inject_token(sutra, t).is_err() {
            out.refused += 1;
            return;
        }
        self.receiving.release(id);
        out.moved += 1;
        // Сущность только что легла в Сутру: связей к ней там ещё нет (из Сутры
        // не уходят; уже бывшая в Сутре вернулась выше), проверка на повтор не нужна —
        // а она перебирала бы все связи Сутры на каждую часть.
        for (i, &part) in parts.iter().enumerate() {
            if self.place_is_sutra(part) {
                self.add_part_link(sutra, part, id, i as u16, event_id);
            }
        }
        if is_frame {
            let frame = self
                .ashti
                .index_of(experience)
                .and_then(|i| self.ashti.state(i))
                .and_then(|st| crate::over_domain::restore_frame_from_anchor(id, st).ok());
            for p in frame.map(|f| f.participants).unwrap_or_default() {
                let bond = BondTokensPayload {
                    source_id: id,
                    target_id: p.sutra_id,
                    domain_id: sutra,
                    link_type: p.role_link_type,
                    strength: 1.0,
                    conn_flags: FLAG_ACTIVE,
                    origin_domain: p.origin_domain_id,
                    role_id: 0,
                    reserved: [0; 24],
                };
                let cmd = UclCommand::new(OpCode::BondTokens, sutra as u32, 200, 0).with_payload(&bond);
                let _ = self.process_command(&cmd);
            }
        }
    }

    /// Итог последнего переноса сном (`None` — сна с переносом ещё не было).
    pub fn last_sleep_transfer(&self) -> Option<SleepTransfer> {
        self.last_sleep_transfer
    }

    /// Обновление глубины после сна и межмодальные связи. Возвращает (выполнено,
    /// отказано) по командам связей.
    fn apply_dream_depth_update(&mut self) -> (u32, u32) {
        let activations = self.context_recognizer.drain_dream_activations();
        let known_ids: Vec<u32> = self.context_recognizer.all_known_frame_ids().to_vec();
        let event_id = self.com_next_id;
        self.context_recognizer.apply_dream_update(&activations, &known_ids, event_id);

        // Cross-modal bond proposals (Cross_Modal_Binding_V1_0 §4 + CMB-TD-03)
        let exp_domain_id = self.ashti.level_id() * 100 + 9;
        let bond_cmds = self.context_recognizer.drain_cross_modal_bond_commands(exp_domain_id);
        let (mut ok, mut failed) = (0, 0);
        for cmd in bond_cmds {
            // CMB-TD-03: сохранить событие для axiom-node (frame_a, frame_b, strength).
            // Payload: [0..4]=source_id, [4..8]=target_id, [20..24]=strength (f32 LE).
            let frame_a = u32::from_le_bytes(cmd.payload[0..4].try_into().unwrap_or([0; 4]));
            let frame_b = u32::from_le_bytes(cmd.payload[4..8].try_into().unwrap_or([0; 4]));
            let strength = f32::from_le_bytes(cmd.payload[20..24].try_into().unwrap_or([0; 4]));
            self.pending_cross_modal_bond_events.push((frame_a, frame_b, strength));
            if self.process_command(&cmd).error_code == error_codes::OK {
                ok += 1;
            } else {
                failed += 1;
            }
        }
        (ok, failed)
    }

    /// Дрейнировать накопленные cross-modal bond события (CMB-TD-03).
    /// Вызывается из axiom-node/tick.rs после обработки тика.
    pub fn drain_cross_modal_bond_events(&mut self) -> Vec<(u32, u32, f32)> {
        std::mem::take(&mut self.pending_cross_modal_bond_events)
    }

    /// Зарегистрировать Critical-команду для выполнения во время/после DREAMING.
    pub fn submit_priority_command(&mut self, cmd: UclCommand, priority: GatewayPriority) {
        match priority {
            GatewayPriority::Normal => {
                // Normal-команды во время DREAMING буферизуются в dream_priority_buffer
                // со специальным маркером — в V1.0 просто пропускаем (не обрабатываем)
                // Полная буферизация Normal-команд — Этап 6 (Gateway integration)
            }
            GatewayPriority::Critical | GatewayPriority::Emergency => {
                // Critical: помещаем в буфер прерывания — система проснётся на следующем тике
                self.dream_priority_buffer.push_back(cmd);
            }
        }
    }

    fn handle_dual_path(&mut self, cmd: &UclCommand) -> UclResult {
        if !self.arbiter_ready() {
            return make_result(
                cmd.command_id,
                CommandStatus::SystemError,
                error_codes::ARBITER_NOT_READY,
                0,
            );
        }

        let token_opt = self.find_token_by_sutra_id(cmd.target_id);
        let token = match token_opt {
            Some(t) => t,
            None => {
                return make_result(
                    cmd.command_id,
                    CommandStatus::SystemError,
                    error_codes::DOMAIN_NOT_FOUND,
                    0,
                )
            }
        };

        let result = orchestrator::route_token(self, token);
        let events = result.routed_events.len() as u16;
        make_result(
            cmd.command_id,
            CommandStatus::Success,
            error_codes::OK,
            events,
        )
    }

    fn handle_finalize(&mut self, cmd: &UclCommand) -> UclResult {
        match self.ashti.apply_feedback(cmd.command_id) {
            Ok(()) => make_result(cmd.command_id, CommandStatus::Success, error_codes::OK, 0),
            Err(_) => make_result(
                cmd.command_id,
                CommandStatus::SystemError,
                error_codes::DOMAIN_NOT_FOUND,
                0,
            ),
        }
    }

    fn handle_backup(&mut self, cmd: &UclCommand) -> UclResult {
        let snap = self.snapshot();
        make_result(
            cmd.command_id,
            CommandStatus::Success,
            error_codes::OK,
            snap.domain_count() as u16,
        )
    }

    fn handle_restore(&mut self, cmd: &UclCommand) -> UclResult {
        make_result(cmd.command_id, CommandStatus::Success, error_codes::OK, 0)
    }

    // ============================================================
    // Этап 6: Адаптация порогов (GUARDIAN ← REFLECTOR)
    // ============================================================

    /// Запустить цикл адаптации: GUARDIAN читает REFLECTOR, обновляет DomainConfig.
    ///
    /// Шаг 1: адаптирует reflex_threshold.
    /// Шаг 2: адаптирует temperature и resonance_freq.
    /// После обновления конфигов применяет новые пороги к Experience модулю.
    ///
    /// Возвращает список domain_id, чьи конфиги изменились.
    pub fn run_adaptation(&mut self) -> Vec<u16> {
        // Собираем статистику (иммутабельный заём завершается до мутабельного)
        let role_stats: Vec<RoleStats> = (1u8..=8)
            .filter_map(|role| {
                let profile = self.ashti.reflector().domain_profile(role)?;
                let total = profile.total_calls();
                if total == 0 {
                    return None;
                }
                Some(RoleStats {
                    role,
                    success_rate: profile.overall_success_rate(),
                    total_calls: total,
                })
            })
            .collect();

        if role_stats.is_empty() {
            return Vec::new();
        }

        // Адаптируем пороги и физику
        let configs = self.ashti.arbiter_domain_configs_mut();
        let gcfg = &self.guardian_config.clone();
        let mut updated = self.guardian.adapt_thresholds(&role_stats, configs, gcfg);
        let phys_updated = self
            .guardian
            .adapt_domain_physics(&role_stats, configs, gcfg);
        for id in phys_updated {
            if !updated.contains(&id) {
                updated.push(id);
            }
        }

        // Применяем новые пороги к Experience модулю
        self.ashti.apply_experience_thresholds();

        updated
    }

    // ============================================================
    // Этап 7: Causal Horizon
    // ============================================================

    /// Вычислить текущий причинный горизонт системы.
    ///
    /// `horizon = min(token.last_event_id)` по всем доменам.
    /// Следы с `last_used < horizon` считаются каузально устаревшими.
    pub fn causal_horizon(&self) -> u64 {
        self.ashti.compute_horizon()
    }

    // ============================================================
    // Этап 7 Шаг 4: Обмен скиллами
    // ============================================================

    /// Экспортировать все кристаллизованные навыки из SkillSet.
    pub fn export_skills(&self) -> Vec<axiom_arbiter::Skill> {
        self.ashti.export_skills()
    }

    /// Импортировать навыки из другого экземпляра.
    ///
    /// Дубли пропускаются. Возвращает число фактически импортированных.
    pub fn import_skills(&mut self, skills: &[axiom_arbiter::Skill]) -> usize {
        self.ashti.import_skills(skills)
    }

    /// Запустить сборку мусора Experience по причинному горизонту.
    ///
    /// Удаляет следы с `last_used < horizon`, чистит AssociativeIndex.
    /// Возвращает число удалённых следов.
    pub fn run_horizon_gc(&mut self) -> usize {
        self.ashti.run_horizon_gc()
    }

    /// DREAM(7): проанализировать Experience и предложить изменения CODEX.
    ///
    /// Извлекает высокоактивные паттерны из Experience (weight ≥ 0.9, success_count ≥ 5)
    /// и передаёт их Guardian для генерации CodexAction предложений.
    pub fn dream_propose(&mut self) -> Vec<crate::guardian::CodexAction> {
        let candidates: Vec<_> = self
            .ashti
            .experience_mut()
            .find_crystallizable(0.9, 5)
            .into_iter()
            .map(|t| t.pattern)
            .collect();

        self.guardian.dream_propose(&candidates)
    }

    fn handle_reset(&mut self, cmd: &UclCommand) -> UclResult {
        self.ashti = AshtiCore::new(1);
        self.guardian = Guardian::new(Arc::clone(&self.genome));
        self.pending_events.clear();
        make_result(cmd.command_id, CommandStatus::Success, error_codes::OK, 0)
    }

    // --- Внутренние хелперы ---

    /// Инициализировать ContextRecognizer из AnchorSet.
    ///
    /// Строит subsystem_refs из позиций якорей подсистем ("writing", "mathematics", ...).
    /// Заменяет текущий ContextRecognizer новым — stores (depth, profile) сбрасываются.
    /// Вызывать один раз при старте, после load_anchors и до первого тика.
    /// Snapshot current subsystem energies directly from MAYA tokens.
    /// Per-text delta detection (before/after injection).
    pub fn snapshot_subsystem_energies(&self) -> HashMap<SubsystemId, f32> {
        let maya_domain_id = self.ashti.level_id() * 100 + 10;
        let maya_tokens = self.ashti
            .index_of(maya_domain_id)
            .and_then(|i| self.ashti.state(i))
            .map(|s| s.tokens.as_slice())
            .unwrap_or(&[]);
        self.context_recognizer.compute_raw_energies(maya_tokens)
    }

    pub fn apply_anchor_set(&mut self, anchor_set: &axiom_config::AnchorSet) {
        use crate::over_domain::ContextRecognizer;
        self.context_recognizer = ContextRecognizer::from_anchor_set(anchor_set);
        // новый распознаватель — снова раздать ему общую ссылку на реестр
        self.context_recognizer.set_sutra_registry(self.receiving.registry.clone());
    }

    /// Установить MetaDetector с загруженными примитивами.
    ///
    /// Вызывать после `apply_anchor_set`. Сохраняет текущие stores нетронутыми.
    pub fn apply_meta_detector(
        &mut self,
        detector: crate::over_domain::context_recognizer::MetaDetector,
    ) {
        self.context_recognizer.set_meta_detector(detector);
    }

    /// Инжектировать набор якорных токенов в движок.
    ///
    /// Якоря — конфигурационные объекты: mass=255, temperature=0, state=Locked.
    /// Проходят напрямую, минуя GUARDIAN и UCL-pipeline.
    ///
    /// Возвращает отчёт: сколько якорей вошло и какие получили отказ (домен полон).
    /// Отказ не теряется молча — ремонт Сутры, docs/specs/spec-sutra-capacity.md.
    pub fn inject_anchor_tokens(&mut self, anchor_set: &axiom_config::AnchorSet) -> AnchorLoadReport {
        let mut injected = 0usize;
        let mut refused: Vec<AnchorRefusal> = Vec::new();

        // 1. Слоевые якоря → SUTRA(100). Осевые якоря не инжектируются (R3/N2).
        let sutra_id: u16 = self.ashti.level_id() * 100;
        for (layer_idx, layer) in anchor_set.layers.iter().enumerate() {
          for anchor in layer {
            let event_id = self.next_event_id();
            let key = crate::sutra_ids::anchor_key(&format!("layer:{}", layer_idx + 1), anchor);
            let anchor_sutra_id = self.sutra_id(SourceKind::Anchor, key);
            let mut token = Token::new(anchor_sutra_id, sutra_id, anchor.position, event_id);
            token.mass = 255;
            token.temperature = 0;
            token.state = axiom_core::STATE_LOCKED;
            let refused_id = token.sutra_id;
            if self.ashti.inject_token(sutra_id, token).is_ok() {
                injected += 1;
            } else {
                refused.push(AnchorRefusal { domain_id: sutra_id, sutra_id: refused_id });
            }
          }
        }

        // 2. Доменные якоря → ASHTI(1-8): domain_id = level*100 + 1..=8
        let level = self.ashti.level_id();
        for (i, domain_anchors) in anchor_set.domains.iter().enumerate() {
            let domain_id: u16 = level * 100 + 1 + i as u16; // 101..=108
            for anchor in domain_anchors {
                let event_id = self.next_event_id();
                let key = crate::sutra_ids::anchor_key(&format!("domain:{}", i + 1), anchor);
                let anchor_sutra_id = self.sutra_id(SourceKind::Anchor, key);
                let mut token = Token::new(anchor_sutra_id, domain_id, anchor.position, event_id);
                token.mass = 255;
                token.temperature = 0;
                token.state = axiom_core::STATE_LOCKED;
                let refused_id = token.sutra_id;
                if self.ashti.inject_token(domain_id, token).is_ok() {
                    injected += 1;
                } else {
                    refused.push(AnchorRefusal { domain_id: domain_id, sutra_id: refused_id });
                }
                // Сущность якоря — в Сутре (она истина), токен в домене — взгляд того же
                // номера. В Сутре сущность заперта: не двигается и в резонанс не вмешивается
                // (docs/design.md, раздел 3; docs/specs/spec-one-token.md).
                let sutra_domain = level * 100;
                let mut entity = token;
                entity.domain_id = sutra_domain;
                if self.ashti.inject_token(sutra_domain, entity).is_ok() {
                    injected += 1;
                } else {
                    refused.push(AnchorRefusal { domain_id: sutra_domain, sutra_id: refused_id });
                }
            }
        }

        // 3. Subsystem anchors → MAYA(10): фиксированные примитивы для compute_energies.
        // AXMONE КТ1: номер выдаёт реестр Сутры по ключу «subsystem:<id>» — тот же ключ
        // в MAYA, в SUTRA (пункт 4 ниже) и в правилах гравитации, поэтому номер один и тот же.
        let maya_id: u16 = level * 100 + 10;
        for anchors in anchor_set.subsystems.values() {
            for anchor in anchors {
                let anchor_sutra_id =
                    self.sutra_id(SourceKind::Anchor, crate::sutra_ids::anchor_key("subsystem", anchor));
                let event_id = self.next_event_id();
                let mut token = Token::new(anchor_sutra_id, maya_id, anchor.position, event_id);
                token.mass = 200;
                token.temperature = 0;
                token.state = axiom_core::STATE_LOCKED;
                let refused_id = token.sutra_id;
                if self.ashti.inject_token(maya_id, token).is_ok() {
                    injected += 1;
                } else {
                    refused.push(AnchorRefusal { domain_id: maya_id, sutra_id: refused_id });
                }
            }
        }

        // 4. Subsystem anchors → SUTRA(100): vocabulary seed.
        //
        // Те же примитивы, но в SUTRA как живые токены — не LOCKED, не нулевая температура.
        // Цель: дать системе "словарь концептов" с первого тика, без ожидания внешнего ввода.
        // Это позволяет DreamCycle обрабатывать примитивы сразу, а новый input резонирует
        // с уже существующими концептами вместо создания всего с нуля.
        //
        // Параметры сознательно консервативны чтобы не подавить реальный ввод:
        //   mass=80  — присутствует, но не доминирует над живым токеном (mass≥128)
        //   temp=15  — чуть тёплый: участвует в резонансе, но не разрастается
        //   state=Active — полноценно участвует в маршрутизации и фреймах
        //
        // Параллельно строим ShellRegistry: sutra_id токена → shell-профиль якоря.
        // Также вычисляем среднеарифметический shell per subsystem для ShellProximity.
        // Плоский список (position, shell) всех subsystem-якорей — для positional fallback в FrameWeaver.
        let mut anchor_shell_refs: Vec<([i16; 3], [u8; 8])> = Vec::new();
        let mut shell_accum: HashMap<SubsystemId, ([u32; 8], u32)> = HashMap::new();
        for (subsystem_name, anchors) in &anchor_set.subsystems {
            let subsystem_id = match subsystem_name.as_str() {
                "writing" => SubsystemId::Writing,
                "mathematics" => SubsystemId::Mathematics,
                "music" => SubsystemId::Music,
                "time" => SubsystemId::Time,
                "logic" => SubsystemId::Logic,
                "values" => SubsystemId::Values,
                "morality" => SubsystemId::Morality,
                "abstractions" => SubsystemId::Abstractions,
                "dilemmas" => SubsystemId::Dilemmas,
                _ => SubsystemId::Unknown,
            };
            for anchor in anchors {
                // Тот же ключ, что у MAYA-токена шага 3 → тот же номер из реестра.
                let anchor_sutra_id =
                    self.sutra_id(SourceKind::Anchor, crate::sutra_ids::anchor_key("subsystem", anchor));
                let event_id = self.next_event_id();
                let mut token = Token::new(anchor_sutra_id, sutra_id, anchor.position, event_id);
                token.mass = 80;
                token.temperature = 15;
                token.state = axiom_core::STATE_ACTIVE;
                let refused_id = token.sutra_id;
                if self.ashti.inject_token(sutra_id, token).is_ok() {
                    injected += 1;
                } else {
                    refused.push(AnchorRefusal { domain_id: sutra_id, sutra_id: refused_id });
                }
                // Регистрируем shell по стабильному anchor sutra_id
                self.shell_registry.insert(anchor_sutra_id, anchor.shell);
                // Flat positional list для positional fallback
                anchor_shell_refs.push((anchor.position, anchor.shell));
                // Accumulate shell for subsystem template
                if subsystem_id != SubsystemId::Unknown {
                    let entry = shell_accum.entry(subsystem_id).or_insert(([0u32; 8], 0));
                    for (acc, &s) in entry.0.iter_mut().zip(anchor.shell.iter()) {
                        *acc += s as u32;
                    }
                    entry.1 += 1;
                }
            }
        }

        // Finalize subsystem shell templates (arithmetic mean, rounded)
        for (subsystem, (acc, count)) in shell_accum {
            if count > 0 {
                let template = acc.map(|v| (v / count).min(255) as u8);
                self.subsystem_shell_templates.insert(subsystem, template);
            }
        }

        // Sync shell data to ContextRecognizer, FrameWeaver и Experience (Shell-TD-02)
        self.context_recognizer
            .set_subsystem_shell_templates(self.subsystem_shell_templates.clone());
        self.frame_weaver
            .set_shell_registry(self.shell_registry.clone());
        self.frame_weaver
            .set_anchor_shell_refs(anchor_shell_refs);
        self.ashti
            .experience_mut()
            .set_shell_registry(self.shell_registry.clone());

        // Subsystem gravity rules (PRIM-TD-03): построить из AnchorSet при boot.
        let maya_id = self.ashti.level_id() * 100 + 10;
        self.subsystem_gravity_rules =
            crate::subsystem_gravity::build_rules_from_anchor_set(anchor_set, maya_id, &self.receiving.registry);

        AnchorLoadReport { injected, refused }
    }

    /// Где живёт сущность с этим номером (одна сущность — один токен,
    /// docs/specs/spec-one-token.md). Адрес не хранится, а вычисляется по тому,
    /// где лежит токен номера, в порядке старшинства: Сутра → приёмная → опыт → Майя.
    /// Токены того же номера в других местах — взгляды.
    pub fn place_of(&self, sutra_id: u32) -> Place {
        let level = self.ashti.level_id();
        let has = |d: u16| self.ashti.find_token_by_sutra_id(d, sutra_id).is_some();
        if has(level * 100) {
            return Place::Sutra;
        }
        if self.receiving.holds(sutra_id) {
            return Place::Receiving;
        }
        if has(level * 100 + 9) {
            return Place::Experience;
        }
        if has(level * 100 + 10) {
            return Place::Maya;
        }
        for offset in 1..=8u16 {
            if has(level * 100 + offset) {
                return Place::Elsewhere(level * 100 + offset);
            }
        }
        Place::Nowhere
    }

    /// Лежит ли токен номера в Сутре уровня.
    fn place_is_sutra(&self, sutra_id: u32) -> bool {
        self.ashti.find_token_by_sutra_id(self.ashti.level_id() * 100, sutra_id).is_some()
    }

    /// Ёмкость домена Сутры текущего уровня (токенов).
    pub fn sutra_capacity(&self) -> usize {
        let sutra_domain = self.ashti.level_id() * 100;
        self.ashti
            .index_of(sutra_domain)
            .and_then(|i| self.ashti.state(i))
            .map(|s| s.token_capacity())
            .unwrap_or(0)
    }

    pub fn dream_scheduler_min_wake_ticks(&self) -> u32 {
        self.dream_scheduler.min_wake_ticks()
    }

    pub fn dream_scheduler_idle_threshold(&self) -> u32 {
        self.dream_scheduler.idle_threshold()
    }

    pub fn dream_scheduler_fatigue_threshold(&self) -> u8 {
        self.dream_scheduler.fatigue_threshold()
    }

    pub fn current_dream_config(&self) -> axiom_config::DreamConfig {
        use axiom_config::{CycleConfig, DreamConfig, FatigueWeightsConfig, SchedulerConfig};
        let fw = self.dream_scheduler.fatigue_weights();
        let cc = self.dream_cycle.config();
        DreamConfig {
            scheduler: SchedulerConfig {
                min_wake_ticks: self.dream_scheduler.min_wake_ticks(),
                idle_threshold: self.dream_scheduler.idle_threshold(),
                fatigue_threshold: self.dream_scheduler.fatigue_threshold(),
            },
            fatigue_weights: FatigueWeightsConfig {
                uncrystallized_candidates: fw.uncrystallized_candidates,
                experience_pressure: fw.experience_pressure,
                pending_heavy_proposals: fw.pending_heavy_proposals,
                causal_horizon_growth_rate: fw.causal_horizon_growth_rate,
            },
            cycle: CycleConfig {
                max_dream_duration_ticks: cc.max_dream_duration_ticks,
                max_proposals_per_cycle: cc.max_proposals_per_cycle as u32,
                batch_size: cc.batch_size as u32,
            },
        }
    }

    /// Применить DreamConfig к engine — обновляет DreamScheduler, DreamCycle и FatigueWeights.
    ///
    /// Безопасно вызывать в любом состоянии WAKE. Вызов в DREAMING/WAKING/FALLING_ASLEEP
    /// допустим, но изменения вступят в силу с начала следующего цикла.
    pub fn apply_dream_config(&mut self, cfg: &axiom_config::DreamConfig) {
        use crate::over_domain::{DreamCycleConfig, DreamSchedulerConfig, FatigueWeights};

        let sched_cfg = DreamSchedulerConfig {
            min_wake_ticks: cfg.scheduler.min_wake_ticks,
            idle_threshold: cfg.scheduler.idle_threshold,
            fatigue_threshold: cfg.scheduler.fatigue_threshold,
        };
        let weights = FatigueWeights {
            uncrystallized_candidates: cfg.fatigue_weights.uncrystallized_candidates,
            experience_pressure: cfg.fatigue_weights.experience_pressure,
            pending_heavy_proposals: cfg.fatigue_weights.pending_heavy_proposals,
            causal_horizon_growth_rate: cfg.fatigue_weights.causal_horizon_growth_rate,
        };
        let cycle_cfg = DreamCycleConfig {
            max_dream_duration_ticks: cfg.cycle.max_dream_duration_ticks,
            max_proposals_per_cycle: cfg.cycle.max_proposals_per_cycle as usize,
            enable_recombination: false, // V2.0+
            batch_size: cfg.cycle.batch_size as usize,
        };

        self.dream_scheduler = DreamScheduler::new(sched_cfg, weights);
        self.dream_cycle = DreamCycle::new(cycle_cfg);
    }

    /// Применить обновлённый `DomainConfig` к running engine.
    ///
    /// Обновляет пороги Arbiter'а и применяет изменения к EXPERIENCE-домену немедленно.
    /// Токены и связи не затрагиваются — только пороговые параметры.
    pub fn apply_domain_config(&mut self, domain_id: u16, cfg: &DomainConfig) {
        self.ashti
            .arbiter_domain_configs_mut()
            .insert(domain_id, cfg.clone());
        self.ashti.apply_experience_thresholds();
    }

    /// Найти токен по sutra_id по всем доменам AshtiCore
    fn find_token_by_sutra_id(&self, sutra_id: u32) -> Option<Token> {
        for (_, state) in self.ashti.all_states() {
            if let Some(&token) = state.tokens.iter().find(|t| t.sutra_id == sutra_id) {
                return Some(token);
            }
        }
        None
    }
}

impl Default for AxiomEngine {
    fn default() -> Self {
        Self::new()
    }
}

// --- Утилиты ---

/// Глобальный пул потоков (S0): создаётся один раз при первом вызове `AxiomEngine::try_new`.
/// Устраняет ~567 µs overhead построения пула при каждом создании Engine (важно для бенчей).
static SHARED_POOL: OnceLock<Arc<rayon::ThreadPool>> = OnceLock::new();

fn get_shared_pool(worker_count: usize) -> Arc<rayon::ThreadPool> {
    SHARED_POOL
        .get_or_init(|| Arc::new(build_thread_pool(worker_count)))
        .clone()
}

/// Создать rayon::ThreadPool с `max(1, worker_count - 1)` потоков.
///
/// Один поток резервируется под ОС/Gateway tick loop.
fn build_thread_pool(worker_count: usize) -> rayon::ThreadPool {
    let threads = worker_count.saturating_sub(1).max(1);
    rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .build()
        .expect("rayon ThreadPool build failed")
}

/// Номер и признак «новый / уже был» — в резерв ответа (`axiom_ucl::node_answer`).
fn write_node_answer(result: &mut UclResult, sutra_id: u32, flag: u8, fatigue: u8) {
    result.reserved[0..4].copy_from_slice(&sutra_id.to_le_bytes());
    result.reserved[4] = flag;
    result.reserved[5] = fatigue;
}

/// Масса узла из счётчика энкодера: 50 + счётчик, не больше 255.
fn node_mass(weight: u32) -> u8 {
    (50 + weight.min(205)) as u8
}

/// InjectNodePayload из сырых байтов (раскладка — docs/specs/spec-port.md, §5).
fn read_inject_node_payload(payload: &[u8; 48]) -> axiom_ucl::InjectNodePayload {
    let u64_at = |i: usize| u64::from_le_bytes(payload[i..i + 8].try_into().unwrap());
    let i16_at = |i: usize| i16::from_le_bytes([payload[i], payload[i + 1]]);
    axiom_ucl::InjectNodePayload {
        kind: payload[0],
        shelf: payload[1],
        part_count: payload[2],
        flags: payload[3],
        weight: u32::from_le_bytes([payload[4], payload[5], payload[6], payload[7]]),
        key: u64_at(8),
        part1: u64_at(16),
        part2: u64_at(24),
        position: [i16_at(32), i16_at(34), i16_at(36)],
        domain_id: u16::from_le_bytes([payload[38], payload[39]]),
        stream_offset: u64_at(40),
    }
}

fn make_result(command_id: u64, status: CommandStatus, error_code: u16, events: u16) -> UclResult {
    UclResult {
        command_id,
        execution_time_us: 0,
        consumed_energy: 0.0,
        error_code,
        events_generated: events,
        status: status as u8,
        reserved: [0; 7],
    }
}

fn opcode_from_u16(raw: u16) -> Option<OpCode> {
    match raw {
        1000 => Some(OpCode::SpawnDomain),
        1001 => Some(OpCode::CollapseDomain),
        1002 => Some(OpCode::LockMembrane),
        1003 => Some(OpCode::ReshapeDomain),
        2000 => Some(OpCode::InjectToken),
        2001 => Some(OpCode::ApplyForce),
        2002 => Some(OpCode::AnnihilateToken),
        2003 => Some(OpCode::BondTokens),
        2004 => Some(OpCode::SplitToken),
        2005 => Some(OpCode::InjectNode),
        3000 => Some(OpCode::TickForward),
        3001 => Some(OpCode::ChangeTemperature),
        3002 => Some(OpCode::ApplyGravity),
        3003 => Some(OpCode::PhaseTransition),
        4000 => Some(OpCode::ProcessTokenDualPath),
        4001 => Some(OpCode::FinalizeComparison),
        4002 => Some(OpCode::UnfoldFrame),
        4003 => Some(OpCode::ReinforceFrame),
        9000 => Some(OpCode::CoreShutdown),
        9001 => Some(OpCode::CoreReset),
        9002 => Some(OpCode::BackupState),
        9003 => Some(OpCode::RestoreState),
        5201 => Some(OpCode::ApproveEmergentCandidate),
        5301 => Some(OpCode::ApproveSubsystemCandidate),
        _ => None,
    }
}

// --- Парсинг payload (safe, без unsafe) ---

fn read_u16_le(bytes: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes([bytes[offset], bytes[offset + 1]])
}

fn read_f32_le(bytes: &[u8], offset: usize) -> f32 {
    f32::from_le_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
    ])
}

/// SpawnDomainPayload из raw payload bytes
///
/// `structural_role` нормализуется через маппинг UCL preset → StructuralRole enum,
/// чтобы числовые значения совпадали с `StructuralRole` (Sutra=0, Void=8).
fn parse_spawn_domain_payload(payload: &[u8; 48]) -> SpawnDomainPayload {
    let factory_preset = payload[2];
    SpawnDomainPayload {
        parent_domain_id: read_u16_le(payload, 0),
        factory_preset,
        structural_role: ucl_preset_to_structural_role(factory_preset),
        initial_energy: read_f32_le(payload, 4),
        seed: u32::from_le_bytes([payload[8], payload[9], payload[10], payload[11]]),
        reserved: [0; 36],
    }
}

/// InjectTokenPayload из raw payload bytes
fn parse_inject_token_payload(payload: &[u8; 48]) -> InjectTokenPayload {
    InjectTokenPayload {
        target_domain_id: read_u16_le(payload, 0),
        token_type: payload[2],
        mass: read_f32_le(payload, 4),
        position: [
            read_f32_le(payload, 8),
            read_f32_le(payload, 12),
            read_f32_le(payload, 16),
        ],
        velocity: [
            read_f32_le(payload, 20),
            read_f32_le(payload, 24),
            read_f32_le(payload, 28),
        ],
        semantic_weight: read_f32_le(payload, 32),
        temperature: read_f32_le(payload, 36),
        // Резерв: не читается (AXMONE КТ1 закрыл чтение reserved[0..4] как номера).
        reserved: [payload[40], payload[41], payload[42], payload[43], payload[44], payload[45]],
    }
}

/// InjectFrameAnchorPayload из raw payload bytes
///
/// Layout: lineage_hash[0..8], proposed_sutra_id[8..12], target_domain_id[12..14],
/// type_flags[14..16], position[16..22], state[22], mass[23], temperature[24], valence[25].
fn read_frame_anchor_payload(payload: &[u8; 48]) -> InjectFrameAnchorPayload {
    let position = [
        i16::from_le_bytes([payload[16], payload[17]]),
        i16::from_le_bytes([payload[18], payload[19]]),
        i16::from_le_bytes([payload[20], payload[21]]),
    ];
    InjectFrameAnchorPayload {
        lineage_hash: u64::from_le_bytes([
            payload[0], payload[1], payload[2], payload[3], payload[4], payload[5], payload[6],
            payload[7],
        ]),
        proposed_sutra_id: u32::from_le_bytes([payload[8], payload[9], payload[10], payload[11]]),
        target_domain_id: read_u16_le(payload, 12),
        type_flags: read_u16_le(payload, 14),
        position,
        state: payload[22],
        mass: payload[23],
        temperature: payload[24],
        valence: payload[25] as i8,
        reserved: [0; 22],
    }
}

/// BondTokensPayload из raw payload bytes
///
/// Layout: source_id[0..4], target_id[4..8], domain_id[8..10], link_type[10..12],
/// strength[12..16], conn_flags[16..20], origin_domain[20..22], role_id[22..24].
fn read_bond_tokens_payload(payload: &[u8; 48]) -> BondTokensPayload {
    BondTokensPayload {
        source_id: u32::from_le_bytes([payload[0], payload[1], payload[2], payload[3]]),
        target_id: u32::from_le_bytes([payload[4], payload[5], payload[6], payload[7]]),
        domain_id: read_u16_le(payload, 8),
        link_type: read_u16_le(payload, 10),
        strength: read_f32_le(payload, 12),
        conn_flags: u32::from_le_bytes([payload[16], payload[17], payload[18], payload[19]]),
        origin_domain: read_u16_le(payload, 20),
        role_id: read_u16_le(payload, 22),
        reserved: [0; 24],
    }
}

/// UnfoldFramePayload из raw payload bytes
///
/// Layout: frame_anchor_id[0..4], target_domain_id[4..6], unfold_depth[6].
fn read_unfold_frame_payload(payload: &[u8; 48]) -> UnfoldFramePayload {
    UnfoldFramePayload {
        frame_anchor_id: u32::from_le_bytes([payload[0], payload[1], payload[2], payload[3]]),
        target_domain_id: read_u16_le(payload, 4),
        unfold_depth: payload[6],
        reserved: [0; 41],
    }
}

/// ReinforceFramePayload из raw payload bytes
///
/// Layout: anchor_id[0..4], delta_mass[4], delta_temperature[5].
fn read_reinforce_frame_payload(payload: &[u8; 48]) -> ReinforceFramePayload {
    ReinforceFramePayload {
        anchor_id: u32::from_le_bytes([payload[0], payload[1], payload[2], payload[3]]),
        delta_mass: payload[4],
        delta_temperature: payload[5],
        reserved: [0; 42],
    }
}

/// FNV-1a хэш ключевых полей токена — для диагностического вывода.
/// Тот же алгоритм что и pattern_hash в experience.rs.
fn fnv1a_token_hash(token: &Token) -> u64 {
    crate::sutra_ids::Fnv1a::new()
        .word(token.temperature as u64)
        .word(token.mass as u64)
        .word(token.valence as u8 as u64)
        .word(token.position[0] as u64)
        .word(token.position[1] as u64)
        .word(token.position[2] as u64)
        .finish()
}

/// Построить Token из InjectTokenPayload
fn build_token_from_inject(
    p: &InjectTokenPayload,
    domain_id: u16,
    event_id: u64,
    sutra_id: u32,
) -> Token {
    let pos = [
        p.position[0].clamp(i16::MIN as f32, i16::MAX as f32) as i16,
        p.position[1].clamp(i16::MIN as f32, i16::MAX as f32) as i16,
        p.position[2].clamp(i16::MIN as f32, i16::MAX as f32) as i16,
    ];
    let vel = [
        p.velocity[0].clamp(i16::MIN as f32, i16::MAX as f32) as i16,
        p.velocity[1].clamp(i16::MIN as f32, i16::MAX as f32) as i16,
        p.velocity[2].clamp(i16::MIN as f32, i16::MAX as f32) as i16,
    ];
    let mass = p.mass.clamp(0.0, 255.0) as u8;
    let temperature = p.temperature.clamp(0.0, 255.0) as u8;

    // AXMONE КТ1: номер выдаёт реестр (вызывающий передаёт его готовым).
    // Чтение reserved[0..4] как номера (AE-TD-08) закрыто; само поле остаётся в раскладке
    // команды — зарезервированное место под поля токена.

    let mut token = Token::new(sutra_id, domain_id, pos, event_id);
    token.velocity = vel;
    token.mass = mass;
    token.temperature = temperature;
    token.type_flags = p.token_type as u16;
    token
}


/// Построить SleepTrigger из SleepTriggerKind и текущего состояния DreamScheduler.
fn octant_from_idx(i: usize) -> axiom_experience::Octant {
    use axiom_experience::Octant;
    match i {
        0 => Octant::CreativeAffirmation,
        1 => Octant::EcstaticAffirmation,
        2 => Octant::HeroicFatal,
        3 => Octant::DestructiveActivating,
        4 => Octant::IdealizedConsoling,
        5 => Octant::PassiveSentimental,
        6 => Octant::FormalDenying,
        _ => Octant::SelfDestructiveApathic,
    }
}

fn sleep_trigger_from_kind(kind: SleepTriggerKind, scheduler: &DreamScheduler) -> SleepTrigger {
    match kind {
        SleepTriggerKind::Idle => SleepTrigger::Idle {
            idle_ticks: scheduler.current_idle_ticks(),
        },
        SleepTriggerKind::Fatigue => SleepTrigger::Fatigue {
            fatigue_score: scheduler.current_fatigue(),
        },
        SleepTriggerKind::ExplicitCommand => SleepTrigger::ExplicitCommand { source: 0 },
    }
}

/// КТ1 шаг 4: значения хешей сняты до перевода на общий `sutra_ids::Fnv1a`
/// и закреплены — хеши кадров и дилемм служат ключами реестра Сутры и лежат на диске.
#[cfg(test)]
mod fnv_golden {
    use super::*;
    #[test]
    fn token_hash_value_is_frozen() {
        let mut t = Token::new(7, 101, [100, -200, 300], 1);
        t.temperature = 50;
        t.mass = 80;
        t.valence = -3;
        assert_eq!(fnv1a_token_hash(&t), 0x08a25d92b49de722);
    }
}
