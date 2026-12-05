// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2024-2026 Chernov Denys
//
// FrameWeaver V1.1 — первый Weaver Over-Domain Layer.
// Спецификация: docs/spec/Weaver/FrameWeaver_V1_1.md
//
// Цикл: MAYA → scan → candidates → (stable) → EXPERIENCE (kристаллизация)
//                                           → ReinforceFrame (реактивация)
//       EXPERIENCE → check_promotion → PromotionProposal (→ SUTRA через CODEX)

#![allow(missing_docs)]

use std::collections::HashMap;
use std::sync::Arc;

use std::collections::HashSet;

use axiom_core::{
    Connection, Token, FLAG_ACTIVE, FRAME_CATEGORY_MASK, FRAME_CATEGORY_SYNTAX, STATE_ACTIVE,
    STATE_LOCKED, TOKEN_FLAG_FRAME_ANCHOR, TOKEN_FLAG_PROMOTED_FROM_EXPERIENCE,
};
use axiom_domain::{AshtiCore, DomainState};
use axiom_experience::FrameComposition;
use axiom_genome::{Genome, ModuleId};
use axiom_shell::link_types;
use axiom_ucl::{
    flags as ucl_flags, BondTokensPayload, InjectFrameAnchorPayload, OpCode, ReinforceFramePayload,
    UclCommand,
};

use crate::over_domain::dream_phase::cycle::{DreamProposal, DreamProposalKind};
use crate::sutra_registry::{SharedSutraRegistry, SourceKind};
use crate::over_domain::traits::{
    CrystallizationProposal, OverDomainComponent, OverDomainError, PromotionProposal, Weaver,
    WeaverId,
};

/// Numeric ID для TickSchedule.weaver_scan_intervals.
pub const FRAME_WEAVER_ID: WeaverId = 1;

// ============================================================================
// Структуры данных
// ============================================================================

/// Кандидат в Frame — синтаксический узор, обнаруженный в MAYA.
#[derive(Debug, Clone)]
pub struct FrameCandidate {
    /// Центр масс позиций участников (для анкера EXPERIENCE)
    pub anchor_position: [i16; 3],
    /// Участники Frame с синтаксическими ролями
    pub participants: Vec<Participant>,
    /// tick обнаружения
    pub detected_at_tick: u64,
    /// Сколько сканов подряд узор существует без изменений
    pub stability_count: u32,
    /// Категория Frame (V1.1 — только FRAME_CATEGORY_SYNTAX)
    pub category: u16,
    /// FNV-1a хэш sutra_id всех участников (включая head)
    pub lineage_hash: u64,
    /// Средняя сила связей участников (0.0..1.0), используется RuleTrigger::HighConfidence.
    pub confidence: f32,
    /// Средняя попарная cosine-близость shell-профилей участников (0.0..1.0).
    /// 0.0 если ни один участник не зарегистрирован в ShellRegistry.
    pub shell_similarity: f32,
    /// Родительские Frame-анкеры в EXPERIENCE (V7-A1).
    /// Заполняется в on_tick перед кристаллизацией: участники чей sutra_id
    /// совпадает с Frame-анкером в EXPERIENCE.
    pub composed_of: Vec<u32>,
}

/// Хранилище иерархии композиций Frame (V7-A1).
///
/// Сохраняет composed_of после кристаллизации (FrameCandidate удаляется).
/// Позволяет Universal Grounding Stack traversal по иерархии.
#[derive(Debug, Clone, Default)]
pub struct FrameCompositionStore {
    /// frame_anchor_id → родительские Frame-анкеры
    pub entries: HashMap<u32, Vec<u32>>,
}

impl FrameCompositionStore {
    /// Записать композицию после кристаллизации.
    pub fn record(&mut self, anchor_id: u32, parents: Vec<u32>) {
        if !parents.is_empty() {
            self.entries.insert(anchor_id, parents);
        }
    }

    /// Получить родителей Frame-анкера.
    pub fn get(&self, anchor_id: u32) -> Option<&[u32]> {
        self.entries.get(&anchor_id).map(|v| v.as_slice())
    }

    /// Уровень композиции по числу родителей.
    pub fn composition_level(&self, anchor_id: u32) -> FrameComposition {
        let n = self.entries.get(&anchor_id).map(|v| v.len()).unwrap_or(0);
        match n {
            0 => FrameComposition::C1Atom,
            1 => FrameComposition::C2Molecule,
            2..=3 => FrameComposition::C3Structure,
            4..=7 => FrameComposition::C4Composition,
            8..=15 => FrameComposition::C5,
            16..=31 => FrameComposition::C6Meta,
            _ => FrameComposition::C7Reserve,
        }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// Участник Frame — токен с конкретной синтаксической ролью.
#[derive(Debug, Clone)]
pub struct Participant {
    /// sutra_id токена-участника
    pub sutra_id: u32,
    /// домен, из которого пришёл участник (обычно MAYA)
    pub origin_domain_id: u16,
    /// Синтаксическая роль (link_type 0x08XX)
    pub role_link_type: u16,
    /// Слой (S1=0 … S8=7), вычисляется из link_type
    pub layer: u8,
}

/// Конфигурация FrameWeaver (загружается из Schema Configuration).
#[derive(Debug, Clone)]
pub struct FrameWeaverConfig {
    /// Интервал сканирования MAYA в тиках (default: 20)
    pub scan_interval_ticks: u32,
    /// Порог стабильности для предложения DREAM (default: 3)
    pub stability_threshold: u32,
    /// Минимум участников для признания узора Frame (default: 2)
    pub min_participants: usize,
    /// Максимальная глубина хранения (0 = без ограничений)
    pub max_storage_depth: u8,
    /// Глубина развёртывания по умолчанию
    pub default_unfold_depth: u8,
    /// Максимальная глубина развёртывания
    pub max_unfold_depth: u8,
    /// Стратегия обработки циклов в EXPERIENCE
    pub cycle_handling: CycleStrategy,
    /// Правила промоции EXPERIENCE → SUTRA
    pub promotion_rules: Vec<PromotionRule>,
    /// Правила кристаллизации
    pub crystallization_rules: Vec<CrystallizationRule>,
}

impl Default for FrameWeaverConfig {
    fn default() -> Self {
        Self {
            scan_interval_ticks: 20,
            stability_threshold: 3,
            min_participants: 2,
            max_storage_depth: 0,
            default_unfold_depth: 3,
            max_unfold_depth: 8,
            cycle_handling: CycleStrategy::Allow,
            promotion_rules: vec![PromotionRule::default()],
            crystallization_rules: vec![],
        }
    }
}

/// Правило промоции Frame из EXPERIENCE в SUTRA.
#[derive(Debug, Clone)]
pub struct PromotionRule {
    pub id: String,
    /// Минимальный возраст Frame в тиках
    pub min_age_ticks: u64,
    /// Минимальное число реактиваций
    pub min_reactivations: u32,
    /// Минимальная устоявшаяся температура
    pub min_temperature: u8,
    /// Минимальная масса
    pub min_mass: u8,
    /// Минимум участников, которые сами anchor'ы SUTRA
    pub min_participant_anchors: usize,
    /// Требует явного одобрения CODEX
    pub requires_codex_approval: bool,
}

impl Default for PromotionRule {
    fn default() -> Self {
        Self {
            id: "default_promotion".to_string(),
            min_age_ticks: 100_000,
            min_reactivations: 10,
            min_temperature: 200,
            min_mass: 100,
            min_participant_anchors: 3,
            requires_codex_approval: true,
        }
    }
}

/// Правило кристаллизации кандидата в Frame.
#[derive(Debug, Clone)]
pub struct CrystallizationRule {
    pub id: String,
    pub priority: u8,
    pub trigger: RuleTrigger,
    pub conditions: Vec<RuleCondition>,
    pub action: RuleAction,
}

#[derive(Debug, Clone)]
pub enum RuleTrigger {
    StabilityReached(u32),
    DreamCycle,
    RepeatedAssembly { window_ticks: u32 },
    HighConfidence(f32),
    /// Кристаллизовать если shell_similarity участников ≥ threshold (0.0..1.0).
    ShellProximity(f32),
}

#[derive(Debug, Clone)]
pub enum RuleCondition {
    DominantLayer(u8),
    MinParticipants(usize),
    RequiresParticipantFromDomain(u16),
    LayerPresent(u8),
    MaxDepth(u8),
}

#[derive(Debug, Clone)]
pub enum RuleAction {
    CrystallizeFull,
    CrystallizeAnchorOnly,
    Defer { ticks: u32 },
    Reject,
}

/// Стратегия обработки циклов при кристаллизации Frame в EXPERIENCE.
///
/// В V1.1 EXPERIENCE допускает циклы (опыт может быть противоречивым).
/// DAG-инвариант применяется только при промоции в SUTRA.
#[derive(Debug, Clone)]
pub enum CycleStrategy {
    /// Цикл рвётся в произвольном месте
    Break,
    /// Цикл сохраняется с пометкой на ребре (CONNECTION_FLAG_CYCLE)
    Mark,
    /// Цикл сохраняется без пометок (default для EXPERIENCE)
    Allow,
}

/// Статистика FrameWeaver для BroadcastSnapshot.
#[derive(Debug, Clone, Default)]
#[cfg_attr(feature = "adapters", derive(serde::Serialize))]
pub struct FrameWeaverStats {
    pub scans_performed: u64,
    pub candidates_detected: u64,
    pub candidates_proposed_to_dream: u64,
    pub crystallizations_approved: u64,
    pub crystallizations_vetoed: u64,
    pub frames_in_experience: u64,
    pub frame_reactivations: u64,
    pub promotions_proposed: u64,
    pub promotions_approved: u64,
    pub promotions_vetoed: u64,
    pub frames_in_sutra: u64,
    pub unfold_requests: u64,
    pub cycles_handled: u64,
    /// Activation counts per syntactic layer (S1=index 0 … S8=index 7) since last crystallization.
    pub syntactic_layer_activations: [u8; 8],
    /// Накопленное среднее shell_similarity кристаллизованных фреймов (EMA α=0.3).
    /// Отражает реальное значение — в отличие от avg_candidate_shell_similarity(),
    /// которая равна 0 сразу после кристаллизации.
    pub avg_crystallized_shell_similarity: f32,
}

// ============================================================================
// restore_frame_from_anchor — восстановление Frame из анкера
// ============================================================================

/// Ошибка восстановления Frame из EXPERIENCE/SUTRA.
#[derive(Debug)]
pub enum RestoreError {
    /// Анкер-токен не найден в source_state
    AnchorNotFound,
    /// Токен найден, но не является Frame-анкером (нет TOKEN_FLAG_FRAME_ANCHOR)
    NotAFrameAnchor,
    /// Связь ведёт к несуществующему токену
    DanglingParticipant(u32),
    /// Связь от анкера с link_type не из категории 0x08
    InvalidLinkType(u16),
}

impl std::fmt::Display for RestoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RestoreError::AnchorNotFound => write!(f, "anchor not found"),
            RestoreError::NotAFrameAnchor => write!(f, "token is not a frame anchor"),
            RestoreError::DanglingParticipant(id) => write!(f, "dangling participant: {id}"),
            RestoreError::InvalidLinkType(lt) => write!(f, "invalid link type: {lt:#06x}"),
        }
    }
}

impl std::error::Error for RestoreError {}

/// Восстановленный Frame из EXPERIENCE или SUTRA.
#[derive(Debug)]
pub struct RestoredFrame {
    pub anchor: Token,
    pub anchor_id: u32,
    pub category: u16,
    pub participants: Vec<Participant>,
}

/// Восстановить Frame из анкера в source_state.
///
/// Обходит граф связей, декодирует reserved_gate и собирает список участников.
/// Read-only операция — UCL-команды не генерируются.
pub fn restore_frame_from_anchor(
    anchor_id: u32,
    source_state: &DomainState,
) -> Result<RestoredFrame, RestoreError> {
    let anchor = source_state
        .tokens
        .iter()
        .find(|t| t.sutra_id == anchor_id)
        .copied()
        .ok_or(RestoreError::AnchorNotFound)?;

    if (anchor.type_flags & TOKEN_FLAG_FRAME_ANCHOR) == 0 {
        return Err(RestoreError::NotAFrameAnchor);
    }

    let category = anchor.type_flags & FRAME_CATEGORY_MASK;

    let mut participants = Vec::new();
    for conn in source_state.connections.iter() {
        if conn.source_id != anchor_id || (conn.flags & FLAG_ACTIVE) == 0 {
            continue;
        }
        if (conn.link_type >> 8) != 0x08 {
            return Err(RestoreError::InvalidLinkType(conn.link_type));
        }
        if !source_state
            .tokens
            .iter()
            .any(|t| t.sutra_id == conn.target_id)
        {
            return Err(RestoreError::DanglingParticipant(conn.target_id));
        }
        let origin_domain = u16::from_be_bytes([conn.reserved_gate[0], conn.reserved_gate[1]]);
        let layer = ((conn.link_type & 0x00F0) >> 4) as u8;
        participants.push(Participant {
            sutra_id: conn.target_id,
            origin_domain_id: origin_domain,
            role_link_type: conn.link_type,
            layer,
        });
    }

    Ok(RestoredFrame {
        anchor,
        anchor_id,
        category,
        participants,
    })
}

// ============================================================================
// FrameWeaver
// ============================================================================

/// FrameWeaver — Over-Domain компонент для сборки и кристаллизации
/// синтаксических узоров MAYA → EXPERIENCE.
///
/// Реализует `Weaver` (и `OverDomainComponent`). Хранится по значению в
/// AxiomEngine (не через `Box<dyn Weaver>` из-за type Pattern).
pub struct FrameWeaver {
    config: FrameWeaverConfig,
    /// Незакристаллизованные кандидаты, ключ = lineage_hash
    candidates: HashMap<u64, FrameCandidate>,
    /// Команды, накопленные за тики, для исполнения engine'ом (Phase 4)
    pending_commands: Vec<UclCommand>,
    /// Счётчики реактиваций: anchor_id → count
    reactivation_counts: HashMap<u32, u32>,
    /// Тик последней реактивации: anchor_id → tick
    last_reactivation_tick: HashMap<u32, u64>,
    /// Флаг: dream-цикл только что завершился (для RuleTrigger::DreamCycle).
    /// Сбрасывается после первого скана, который его увидит.
    dream_cycle_completed: bool,
    /// Shell-профили vocab-seed токенов (sutra_id → [L1..L8]).
    /// Синхронизируется из AxiomEngine после inject_anchor_tokens.
    shell_registry: HashMap<u32, [u8; 8]>,
    /// Плоский список (position, shell) всех subsystem-якорей.
    /// Используется как positional fallback: если участник не в registry — ищем ближайший якорь по позиции.
    anchor_shell_refs: Vec<([i16; 3], [u8; 8])>,
    /// Иерархия композиций Frame (V7-A1).
    pub composition_store: FrameCompositionStore,
    pub stats: FrameWeaverStats,
    /// Реестр Сутры уровня — номера кадров (AXMONE КТ1, шаг 3б). Движок раздаёт
    /// общую ссылку; отдельно созданный ткач держит свой реестр.
    sutra: SharedSutraRegistry,
}

impl FrameWeaver {
    pub fn new(config: FrameWeaverConfig) -> Self {
        Self {
            config,
            candidates: HashMap::new(),
            pending_commands: Vec::new(),
            reactivation_counts: HashMap::new(),
            last_reactivation_tick: HashMap::new(),
            dream_cycle_completed: false,
            shell_registry: HashMap::new(),
            anchor_shell_refs: Vec::new(),
            composition_store: FrameCompositionStore::default(),
            stats: FrameWeaverStats::default(),
            sutra: SharedSutraRegistry::new(),
        }
    }

    /// Подключить общий реестр Сутры уровня (раздаёт движок).
    pub fn set_sutra_registry(&mut self, sutra: SharedSutraRegistry) {
        self.sutra = sutra;
    }

    /// Берёт ли ткач номера у этого реестра.
    pub fn uses_sutra_registry(&self, sutra: &SharedSutraRegistry) -> bool {
        self.sutra.same_as(sutra)
    }

    /// Синхронизировать ShellRegistry из AxiomEngine (после inject_anchor_tokens).
    pub fn set_shell_registry(&mut self, registry: HashMap<u32, [u8; 8]>) {
        self.shell_registry = registry;
    }

    /// Синхронизировать плоский список anchor (position, shell) для positional fallback.
    pub fn set_anchor_shell_refs(&mut self, refs: Vec<([i16; 3], [u8; 8])>) {
        self.anchor_shell_refs = refs;
    }

    /// Уведомить FrameWeaver о завершении dream-цикла.
    ///
    /// Вызывается из AxiomEngine при переходе Dreaming/Waking → Wake.
    /// Устанавливает флаг, который считывается `RuleTrigger::DreamCycle` в следующем скане.
    pub fn on_dream_wake(&mut self) {
        self.dream_cycle_completed = true;
    }

    pub fn with_default_config() -> Self {
        Self::new(FrameWeaverConfig::default())
    }

    /// Слить накопленные команды (вызывается AxiomEngine в Phase 4).
    pub fn drain_commands(&mut self) -> Vec<UclCommand> {
        std::mem::take(&mut self.pending_commands)
    }

    /// Число накопленных Frame-кандидатов (ещё не кристаллизованных).
    pub fn candidates_count(&self) -> usize {
        self.candidates.len()
    }

    pub fn reactivation_count(&self, anchor_id: u32) -> u32 {
        self.reactivation_counts.get(&anchor_id).copied().unwrap_or(0)
    }

    /// Derived anchor IDs of all currently active Frame candidates.
    /// Equivalent to what their EXPERIENCE tokens will receive on crystallization.
    /// Used by AxiomEngine to maintain co_activation_window for DreamProposal priority.
    /// Итератор по всем активным Frame-кандидатам (для Waves Source C).
    pub fn iter_candidates(&self) -> impl Iterator<Item = &FrameCandidate> {
        self.candidates.values()
    }

    /// Вычислить предполагаемый anchor sutra_id из lineage_hash кандидата (для Waves).
    pub fn proposed_id_from_lineage_hash(&self, hash: u64) -> u32 {
        self.proposed_id_from_hash(hash)
    }

    pub fn active_candidate_anchor_ids(&self) -> Vec<u32> {
        self.candidates
            .values()
            .map(|c| self.proposed_id_from_hash(c.lineage_hash))
            .collect()
    }

    /// Average shell_similarity across all active Frame candidates.
    /// Returns 0.0 if no candidates exist.
    pub fn avg_candidate_shell_similarity(&self) -> f32 {
        if self.candidates.is_empty() {
            return 0.0;
        }
        let sum: f32 = self.candidates.values().map(|c| c.shell_similarity).sum();
        sum / self.candidates.len() as f32
    }

    pub fn last_reactivation_tick_for(&self, anchor_id: u32) -> Option<u64> {
        self.last_reactivation_tick.get(&anchor_id).copied()
    }

    /// Определить родительские Frame-анкеры из EXPERIENCE (V7-A1).
    ///
    /// Родитель = Frame-анкер в EXPERIENCE чей `sutra_id` совпадает с
    /// `sutra_id` любого участника кандидата. Так работает FractalChain:
    /// SUTRA[n] токены становятся участниками MAYA[n+1].
    fn detect_composed_of(
        candidate: &FrameCandidate,
        exp_state: &DomainState,
    ) -> Vec<u32> {
        let frame_anchors: HashSet<u32> = exp_state
            .tokens
            .iter()
            .filter(|t| (t.type_flags & TOKEN_FLAG_FRAME_ANCHOR) != 0)
            .map(|t| t.sutra_id)
            .collect();

        candidate
            .participants
            .iter()
            .map(|p| p.sutra_id)
            .filter(|id| frame_anchors.contains(id))
            .collect()
    }

    /// Синтаксический слой из link_type: S1=0 … S8=7 (соответствует (link_type & 0x00F0) >> 4).
    fn layer_of(link_type: u16) -> u8 {
        ((link_type & 0x00F0) >> 4) as u8
    }

    /// FNV-1a над отсортированным списком sutra_id.
    fn fnv1a_lineage_hash(ids: &[u32]) -> u64 {
        let mut sorted = ids.to_vec();
        sorted.sort_unstable();
        sorted
            .into_iter()
            .fold(crate::sutra_ids::Fnv1a::new(), |h, id| h.word(id as u64))
            .finish()
    }

    /// Вычислить центроид позиций участников по данным MAYA.
    fn compute_centroid(participants: &[Participant], tokens: &[Token]) -> [i16; 3] {
        if participants.is_empty() {
            return [0; 3];
        }
        let mut sum = [0i64; 3];
        let mut count = 0i64;
        for p in participants {
            if let Some(tok) = tokens.iter().find(|t| t.sutra_id == p.sutra_id) {
                sum[0] += tok.position[0] as i64;
                sum[1] += tok.position[1] as i64;
                sum[2] += tok.position[2] as i64;
                count += 1;
            }
        }
        if count == 0 {
            return [0; 3];
        }
        [
            (sum[0] / count) as i16,
            (sum[1] / count) as i16,
            (sum[2] / count) as i16,
        ]
    }

    /// Номер кадра по lineage_hash — из реестра Сутры (вид Frame; AXMONE КТ1, шаг 3б).
    /// Тот же hash — тот же номер; номер выдаётся при первом обращении (в том числе
    /// для прогноза номера ещё не кристаллизованного кандидата).
    fn proposed_id_from_hash(&self, hash: u64) -> u32 {
        self.sutra.register(SourceKind::Frame, hash)
    }

    /// Есть ли Frame с данным lineage_hash в EXPERIENCE?
    fn find_existing_anchor(experience_state: &DomainState, lineage_hash: u64) -> Option<u32> {
        experience_state
            .tokens
            .iter()
            .find(|t| {
                (t.type_flags & TOKEN_FLAG_FRAME_ANCHOR) != 0 && t.lineage_hash == lineage_hash
            })
            .map(|t| t.sutra_id)
    }

    /// Сканировать DomainState (MAYA) на синтаксические узоры.
    ///
    /// Возвращает кандидатов: группы синтаксических связей с source_id как Frame-голова.
    /// Требование: ≥ 2 различных слоя и ≥ min_participants участников.
    pub fn scan_state_pub(
        &self,
        maya_state: &DomainState,
        maya_domain_id: u16,
    ) -> Vec<FrameCandidate> {
        self.scan_state(maya_state, maya_domain_id)
    }

    fn scan_state(&self, maya_state: &DomainState, maya_domain_id: u16) -> Vec<FrameCandidate> {
        // Фильтровать активные синтаксические связи (категория 0x08)
        let syn_conns: Vec<&Connection> = maya_state
            .connections
            .iter()
            .filter(|c| (c.link_type >> 8) == 0x08 && (c.flags & FLAG_ACTIVE) != 0)
            .collect();

        if syn_conns.is_empty() {
            return Vec::new();
        }

        // Группировать по source_id (Frame-голова)
        let mut groups: HashMap<u32, Vec<&Connection>> = HashMap::new();
        for conn in &syn_conns {
            groups.entry(conn.source_id).or_default().push(conn);
        }

        let mut candidates = Vec::new();

        for (source_id, conns) in groups {
            // Проверить минимум участников (targets + head)
            if conns.len() + 1 < self.config.min_participants {
                continue;
            }

            // Проверить ≥ 2 различных слоя
            let layers: std::collections::HashSet<u8> =
                conns.iter().map(|c| Self::layer_of(c.link_type)).collect();
            if layers.len() < 2 {
                continue;
            }

            // Участники: Frame-голова (PREDICATE) + все targets
            let mut participants = Vec::with_capacity(conns.len() + 1);
            participants.push(Participant {
                sutra_id: source_id,
                origin_domain_id: maya_domain_id,
                role_link_type: link_types::SYNTACTIC_PREDICATE,
                layer: Self::layer_of(link_types::SYNTACTIC_PREDICATE),
            });
            for conn in &conns {
                participants.push(Participant {
                    sutra_id: conn.target_id,
                    origin_domain_id: maya_domain_id,
                    role_link_type: conn.link_type,
                    layer: Self::layer_of(conn.link_type),
                });
            }

            // AE-TD-08: добавить semantic anchor bonds (0x0B) как доп. участников.
            // TextPerceptor::perceive_and_bond() создаёт эти связи в MAYA.
            // Уже существующие sutra_id не дублируются.
            let existing_ids: std::collections::HashSet<u32> =
                participants.iter().map(|p| p.sutra_id).collect();
            for conn in maya_state.connections.iter() {
                if conn.source_id != source_id { continue; }
                if (conn.flags & FLAG_ACTIVE) == 0 { continue; }
                if (conn.link_type >> 8) != 0x0B { continue; }
                if existing_ids.contains(&conn.target_id) { continue; }
                participants.push(Participant {
                    sutra_id: conn.target_id,
                    origin_domain_id: maya_domain_id,
                    role_link_type: conn.link_type,
                    layer: 0, // semantic anchors — слой не задан
                });
            }

            let all_ids: Vec<u32> = participants.iter().map(|p| p.sutra_id).collect();
            let lineage_hash = Self::fnv1a_lineage_hash(&all_ids);
            let anchor_position = Self::compute_centroid(&participants, &maya_state.tokens);

            // Confidence = средняя сила связей (strength для syntactic connections хранится в
            // Connection.strength — f32 0.0..1.0). Голова (PREDICATE) не имеет связи, не считаем.
            let confidence = if conns.is_empty() {
                0.0
            } else {
                conns.iter().map(|c| c.strength).sum::<f32>() / conns.len() as f32
            };

            let shell_similarity = Self::compute_shell_similarity(
                &participants,
                &self.shell_registry,
                anchor_position,
                &self.anchor_shell_refs,
            );

            candidates.push(FrameCandidate {
                anchor_position,
                participants,
                detected_at_tick: 0,
                stability_count: 0,
                category: FRAME_CATEGORY_SYNTAX,
                lineage_hash,
                confidence,
                shell_similarity,
                composed_of: vec![],
            });
        }

        candidates
    }

    /// Построить UCL-команды для кристаллизации Frame в EXPERIENCE.
    fn build_crystallization_commands(
        &self,
        candidate: &FrameCandidate,
        experience_domain: u16,
    ) -> Vec<UclCommand> {
        let proposed_sutra_id = self.proposed_id_from_hash(candidate.lineage_hash);
        let mass = (candidate.participants.len() as u8)
            .saturating_mul(16)
            .max(32);

        let anchor_payload = InjectFrameAnchorPayload {
            lineage_hash: candidate.lineage_hash,
            proposed_sutra_id,
            target_domain_id: experience_domain,
            type_flags: TOKEN_FLAG_FRAME_ANCHOR | candidate.category,
            position: candidate.anchor_position,
            state: STATE_ACTIVE,
            mass,
            temperature: 128,
            valence: 0,
            reserved: [0; 22],
        };

        let anchor_cmd = UclCommand::new(OpCode::InjectToken, 0, 10, ucl_flags::FRAME_ANCHOR)
            .with_payload(&anchor_payload);

        let mut cmds = vec![anchor_cmd];

        for participant in &candidate.participants {
            let bond_payload = BondTokensPayload {
                source_id: proposed_sutra_id,
                target_id: participant.sutra_id,
                domain_id: experience_domain,
                link_type: participant.role_link_type,
                strength: 1.0,
                conn_flags: 0,
                origin_domain: participant.origin_domain_id,
                role_id: participant.role_link_type,
                reserved: [0; 24],
            };
            cmds.push(UclCommand::new(OpCode::BondTokens, 0, 10, 0).with_payload(&bond_payload));
        }

        // Composition bonds: новый Frame → каждый родительский Frame-анкер (V7-A1).
        for parent_id in &candidate.composed_of {
            let comp_payload = BondTokensPayload {
                source_id: proposed_sutra_id,
                target_id: *parent_id,
                domain_id: experience_domain,
                link_type: link_types::COMPOSITION_BOND,
                strength: 1.0,
                conn_flags: 0,
                origin_domain: experience_domain,
                role_id: 0,
                reserved: [0; 24],
            };
            cmds.push(UclCommand::new(OpCode::BondTokens, 0, 10, 0).with_payload(&comp_payload));
        }

        cmds
    }

    /// Построить UCL-команду для реактивации существующего Frame-анкера.
    fn build_reinforce_command(&self, anchor_id: u32) -> UclCommand {
        let payload = ReinforceFramePayload {
            anchor_id,
            delta_mass: 4,
            delta_temperature: 8,
            reserved: [0; 42],
        };
        UclCommand::new(OpCode::ReinforceFrame, 0, 8, 0).with_payload(&payload)
    }

    #[allow(dead_code)]
    fn build_promotion_commands(
        &self,
        candidate: &FrameCandidate,
        experience_anchor_id: u32,
        sutra_domain: u16,
    ) -> Vec<UclCommand> {
        // Новый уникальный ID для SUTRA-анкера (отличается от EXPERIENCE-анкера)
        let proposed_sutra_id =
            self.proposed_id_from_hash(candidate.lineage_hash.wrapping_add(0xDEAD_BEEF_0000_0000));

        let anchor_payload = InjectFrameAnchorPayload {
            lineage_hash: candidate.lineage_hash,
            proposed_sutra_id,
            target_domain_id: sutra_domain,
            type_flags: TOKEN_FLAG_FRAME_ANCHOR
                | TOKEN_FLAG_PROMOTED_FROM_EXPERIENCE
                | candidate.category,
            position: candidate.anchor_position,
            state: STATE_LOCKED,
            mass: (candidate.participants.len() as u8).saturating_mul(32),
            temperature: 255,
            valence: 0,
            reserved: [0; 22],
        };

        let anchor_cmd = UclCommand::new(OpCode::InjectToken, 0, 15, ucl_flags::FRAME_ANCHOR)
            .with_payload(&anchor_payload);

        let mut cmds = vec![anchor_cmd];

        for participant in &candidate.participants {
            let bond_payload = BondTokensPayload {
                source_id: proposed_sutra_id,
                target_id: participant.sutra_id,
                domain_id: sutra_domain,
                link_type: participant.role_link_type,
                strength: 1.0,
                conn_flags: 0,
                origin_domain: participant.origin_domain_id,
                role_id: participant.role_link_type,
                reserved: [0; 24],
            };
            cmds.push(UclCommand::new(OpCode::BondTokens, 0, 15, 0).with_payload(&bond_payload));
        }

        let _ = experience_anchor_id; // оригинал в EXPERIENCE не трогается
        cmds
    }

    /// Проверить кандидата на выполнение правил кристаллизации.
    /// Возвращает RuleAction с наибольшим priority.
    fn evaluate_crystallization_rules(&self, candidate: &FrameCandidate) -> RuleAction {
        if self.config.crystallization_rules.is_empty() {
            // Дефолт: кристаллизовать при достижении stability_threshold
            if candidate.stability_count >= self.config.stability_threshold {
                return RuleAction::CrystallizeFull;
            }
            return RuleAction::Defer {
                ticks: self.config.scan_interval_ticks,
            };
        }

        let mut best: Option<(u8, &RuleAction)> = None;
        for rule in &self.config.crystallization_rules {
            if !self.trigger_matches(rule, candidate) {
                continue;
            }
            if !self.conditions_met(rule, candidate) {
                continue;
            }
            if best.is_none_or(|(p, _)| rule.priority > p) {
                best = Some((rule.priority, &rule.action));
            }
        }

        match best {
            Some((_, action)) => action.clone(),
            // Shell-TD-01: stability_threshold — minimum-baseline независимо от rules.
            // Если ни одно правило не сработало, но threshold достигнут → кристаллизуем.
            None if candidate.stability_count >= self.config.stability_threshold => {
                RuleAction::CrystallizeFull
            }
            None => RuleAction::Defer {
                ticks: self.config.scan_interval_ticks,
            },
        }
    }

    fn trigger_matches(&self, rule: &CrystallizationRule, candidate: &FrameCandidate) -> bool {
        match &rule.trigger {
            RuleTrigger::StabilityReached(n) => candidate.stability_count >= *n,
            RuleTrigger::HighConfidence(threshold) => candidate.confidence >= *threshold,
            RuleTrigger::DreamCycle => self.dream_cycle_completed,
            RuleTrigger::RepeatedAssembly { window_ticks } => {
                let interval = self.config.scan_interval_ticks.max(1) as u64;
                let ticks_assembled = candidate.stability_count as u64 * interval;
                ticks_assembled >= *window_ticks as u64
            }
            RuleTrigger::ShellProximity(threshold) => candidate.shell_similarity >= *threshold,
        }
    }

    /// Вычислить среднюю попарную cosine-близость shell-профилей участников.
    ///
    /// Двухуровневый lookup:
    ///   1. Registry hit (sutra_id → shell): точный, для vocab-seed якорей (V2: детерминированные ID).
    ///   2. Positional fallback: найти позицию участника в tokens, взять shell ближайшего anchor_shell_ref.
    ///
    /// При < 2 участников с определённым shell → возвращаем 0.0.
    fn compute_shell_similarity(
        participants: &[Participant],
        shell_registry: &HashMap<u32, [u8; 8]>,
        frame_position: [i16; 3],
        anchor_shell_refs: &[([i16; 3], [u8; 8])],
    ) -> f32 {
        let shells: Vec<[u8; 8]> = participants
            .iter()
            .filter_map(|p| {
                // Level 1: точное совпадение по sutra_id (для anchor-участников)
                if let Some(&shell) = shell_registry.get(&p.sutra_id) {
                    return Some(shell);
                }
                // Level 2: позиционный fallback — ближайший якорь к центроиду фрейма.
                // Используем frame_position вместо поиска токена по sutra_id:
                // токены в MAYA хранятся с event_id, а не с text_stable_id участника.
                if anchor_shell_refs.is_empty() {
                    return None;
                }
                anchor_shell_refs
                    .iter()
                    .min_by_key(|(apos, _)| {
                        let dx = frame_position[0] as i32 - apos[0] as i32;
                        let dy = frame_position[1] as i32 - apos[1] as i32;
                        let dz = frame_position[2] as i32 - apos[2] as i32;
                        dx * dx + dy * dy + dz * dz
                    })
                    .map(|(_, shell)| *shell)
            })
            .collect();

        if shells.len() < 2 {
            return 0.0;
        }

        let mut total = 0.0f32;
        let mut count = 0u32;
        for i in 0..shells.len() {
            for j in (i + 1)..shells.len() {
                total += cosine_sim_shells(shells[i], shells[j]);
                count += 1;
            }
        }
        if count == 0 { 0.0 } else { total / count as f32 }
    }

    fn conditions_met(&self, rule: &CrystallizationRule, candidate: &FrameCandidate) -> bool {
        for cond in &rule.conditions {
            match cond {
                RuleCondition::MinParticipants(n) => {
                    if candidate.participants.len() < *n {
                        return false;
                    }
                }
                RuleCondition::LayerPresent(layer) => {
                    if !candidate.participants.iter().any(|p| p.layer == *layer) {
                        return false;
                    }
                }
                RuleCondition::MaxDepth(d) => {
                    let max_layer = candidate
                        .participants
                        .iter()
                        .map(|p| p.layer)
                        .max()
                        .unwrap_or(0);
                    if max_layer > *d {
                        return false;
                    }
                }
                RuleCondition::DominantLayer(layer) => {
                    let count_dominant = candidate
                        .participants
                        .iter()
                        .filter(|p| p.layer == *layer)
                        .count();
                    let total = candidate.participants.len();
                    if count_dominant * 2 < total {
                        return false;
                    }
                }
                RuleCondition::RequiresParticipantFromDomain(domain_id) => {
                    if !candidate
                        .participants
                        .iter()
                        .any(|p| p.origin_domain_id == *domain_id)
                    {
                        return false;
                    }
                }
            }
        }
        true
    }

    /// Проверить Frame-анкер в EXPERIENCE на соответствие правилу промоции.
    fn qualifies_for_promotion(
        &self,
        token: &Token,
        rule: &PromotionRule,
        current_tick: u64,
        participant_anchor_count: u32,
    ) -> bool {
        let age_ticks = current_tick.saturating_sub(token.last_event_id);
        if age_ticks < rule.min_age_ticks {
            return false;
        }
        let reactivations = self
            .reactivation_counts
            .get(&token.sutra_id)
            .copied()
            .unwrap_or(0);
        if reactivations < rule.min_reactivations {
            return false;
        }
        if token.temperature < rule.min_temperature {
            return false;
        }
        if token.mass < rule.min_mass {
            return false;
        }
        if participant_anchor_count < rule.min_participant_anchors as u32 {
            return false;
        }
        true
        // requires_codex_approval — проверяется GUARDIAN, не здесь
    }

    /// Подсчитать участников frame-анкера, которые сами являются frame-анкерами
    /// в указанном `anchor_domain_state` (обычно SUTRA-домен для cross-domain проверки
    /// или EXPERIENCE-домен для быстрой аппроксимации).
    fn count_participant_anchors(
        anchor_id: u32,
        exp_state: &DomainState,
        anchor_domain_state: &DomainState,
    ) -> u32 {
        exp_state
            .connections
            .iter()
            .filter(|c| {
                c.source_id == anchor_id
                    && (c.flags & axiom_core::FLAG_ACTIVE) != 0
                    && (c.link_type >> 8) == 0x08
            })
            .filter(|c| {
                anchor_domain_state
                    .tokens
                    .iter()
                    .any(|t| t.sutra_id == c.target_id && (t.type_flags & TOKEN_FLAG_FRAME_ANCHOR) != 0)
            })
            .count() as u32
    }

    /// Обновить кандидат-карту по результатам нового скана.
    fn update_candidates(&mut self, new_scan: Vec<FrameCandidate>, current_tick: u64) {
        // Собрать lineage_hash из нового скана
        let new_hashes: std::collections::HashSet<u64> =
            new_scan.iter().map(|c| c.lineage_hash).collect();

        // Удалить исчезнувшие кандидаты, увеличить stability существующих
        let mut to_remove = Vec::new();
        for (hash, candidate) in &mut self.candidates {
            if new_hashes.contains(hash) {
                candidate.stability_count += 1;
            } else {
                to_remove.push(*hash);
            }
        }
        for hash in to_remove {
            self.candidates.remove(&hash);
        }

        // Добавить новые кандидаты
        for mut candidate in new_scan {
            self.candidates
                .entry(candidate.lineage_hash)
                .or_insert_with(|| {
                    candidate.detected_at_tick = current_tick;
                    candidate.stability_count = 1;
                    self.stats.candidates_detected += 1;
                    candidate
                });
        }
    }
}

// ============================================================================
// OverDomainComponent
// ============================================================================

impl OverDomainComponent for FrameWeaver {
    fn name(&self) -> &'static str {
        "FrameWeaver"
    }

    fn module_id(&self) -> ModuleId {
        ModuleId::FrameWeaver
    }

    fn on_boot(&mut self, genome: &Arc<Genome>) -> Result<(), OverDomainError> {
        use axiom_genome::{GenomeIndex, types::{Permission, ResourceId}};
        let index = GenomeIndex::build(genome);
        let module = ModuleId::FrameWeaver;

        // MAYA/Read — нужно для сканирования паттернов
        if !index.check_access(module, ResourceId::MayaOutput, Permission::Read) {
            return Err(OverDomainError::GenomeDenied);
        }
        // EXPERIENCE/ReadWrite — нужно для кристаллизации и реактивации Frame
        if !index.check_access(module, ResourceId::ExperienceMemory, Permission::ReadWrite) {
            return Err(OverDomainError::GenomeDenied);
        }
        // SUTRA/Control — нужно для промоции через CODEX
        if !index.check_access(module, ResourceId::SutraTokens, Permission::Control) {
            return Err(OverDomainError::GenomeDenied);
        }
        Ok(())
    }

    fn on_tick_interval(&self) -> u32 {
        self.config.scan_interval_ticks
    }

    fn on_tick(&mut self, tick: u64, ashti: &AshtiCore) -> Result<Vec<UclCommand>, OverDomainError> {
        let level = ashti.level_id();
        let maya_domain_id = level * 100 + 10;
        let exp_domain_id = level * 100 + 9;
        let _sutra_domain_id = level * 100;

        // Получить состояния доменов
        let maya_state = ashti.index_of(maya_domain_id).and_then(|i| ashti.state(i));
        let exp_state = ashti.index_of(exp_domain_id).and_then(|i| ashti.state(i));

        self.stats.scans_performed += 1;

        // ── 1. Сканировать MAYA ──────────────────────────────────────────────
        let new_candidates = if let Some(state) = maya_state {
            self.scan_state(state, maya_domain_id)
        } else {
            Vec::new()
        };

        // ── 2. Обновить кандидат-карту ───────────────────────────────────────
        self.update_candidates(new_candidates, tick);

        // ── 3. Обработать стабильные кандидаты ──────────────────────────────
        let stable_hashes: Vec<u64> = self
            .candidates
            .keys()
            .filter(|&&hash| {
                self.candidates[&hash].stability_count >= self.config.stability_threshold
            })
            .copied()
            .collect();

        for hash in stable_hashes {
            let mut candidate = match self.candidates.get(&hash) {
                Some(c) => c.clone(),
                None => continue,
            };

            // Проверить оценку правил кристаллизации
            match self.evaluate_crystallization_rules(&candidate) {
                RuleAction::Reject => {
                    self.candidates.remove(&hash);
                    continue;
                }
                RuleAction::Defer { .. } => continue,
                RuleAction::CrystallizeFull | RuleAction::CrystallizeAnchorOnly => {}
            }

            // Проверить: уже есть Frame с таким lineage_hash в EXPERIENCE?
            let existing_anchor = exp_state
                .and_then(|state| Self::find_existing_anchor(state, candidate.lineage_hash));

            if let Some(anchor_id) = existing_anchor {
                // Реактивация существующего Frame
                let reinforce_cmd = self.build_reinforce_command(anchor_id);
                self.pending_commands.push(reinforce_cmd);
                *self.reactivation_counts.entry(anchor_id).or_insert(0) += 1;
                self.last_reactivation_tick.insert(anchor_id, tick);
                self.stats.frame_reactivations += 1;
            } else {
                // Новая кристаллизация в EXPERIENCE
                // V7-A1: определить родительские Frame-анкеры и записать в candidate
                let composed_of = exp_state
                    .map(|s| Self::detect_composed_of(&candidate, s))
                    .unwrap_or_default();
                candidate.composed_of = composed_of;

                let new_anchor_id = self.proposed_id_from_hash(candidate.lineage_hash);
                if !candidate.composed_of.is_empty() {
                    self.composition_store.record(new_anchor_id, candidate.composed_of.clone());
                }

                let cmds = self.build_crystallization_commands(&candidate, exp_domain_id);
                self.stats.crystallizations_approved += 1;
                self.stats.avg_crystallized_shell_similarity =
                    0.3 * candidate.shell_similarity + 0.7 * self.stats.avg_crystallized_shell_similarity;
                self.stats.candidates_proposed_to_dream += 1;
                for p in &candidate.participants {
                    let idx = (p.layer as usize).min(7);
                    self.stats.syntactic_layer_activations[idx] =
                        self.stats.syntactic_layer_activations[idx].saturating_add(1);
                }
                self.pending_commands.extend(cmds);
            }

            // Кандидат обработан — удалить из активных
            self.candidates.remove(&hash);
        }

        // ── 4. Обновить счётчик frames_in_experience ─────────────────────────
        if let Some(state) = exp_state {
            self.stats.frames_in_experience = state
                .tokens
                .iter()
                .filter(|t| {
                    (t.type_flags & TOKEN_FLAG_FRAME_ANCHOR) != 0
                        && (t.type_flags & TOKEN_FLAG_PROMOTED_FROM_EXPERIENCE) == 0
                })
                .count() as u64;
            self.stats.frames_in_sutra = state
                .tokens
                .iter()
                .filter(|t| (t.type_flags & TOKEN_FLAG_PROMOTED_FROM_EXPERIENCE) != 0)
                .count() as u64;
        }

        // ── 5. Промоция EXPERIENCE → SUTRA убрана из on_tick (DREAM Phase V1.0) ─
        // Промоция теперь только через DreamCycle: FrameWeaver::dream_propose()
        // вызывается из Engine при переходе в FallingAsleep.

        // Сбрасываем флаг после первого скана, который его увидел
        self.dream_cycle_completed = false;

        Ok(vec![])
    }

    fn on_shutdown(&mut self) -> Vec<UclCommand> {
        std::mem::take(&mut self.pending_commands)
    }
}

// ============================================================================
// Weaver trait
// ============================================================================

impl Weaver for FrameWeaver {
    type Pattern = FrameCandidate;

    fn scan(&mut self, tick: u64, maya_state: &DomainState) -> Vec<FrameCandidate> {
        // Вызывается напрямую (для unit-тестов и DREAM-интеграции).
        // В on_tick используется scan_state с явным domain_id.
        let candidates = self.scan_state(maya_state, 0);
        self.update_candidates(candidates.clone(), tick);
        candidates
    }

    fn propose_to_dream(&self, patterns: &[FrameCandidate]) -> Vec<CrystallizationProposal> {
        // DREAM-интеграция — Phase 4. Пока возвращаем каждый стабильный паттерн
        // как предложение с target_domain = EXPERIENCE.
        patterns
            .iter()
            .filter(|c| c.stability_count >= self.config.stability_threshold)
            .map(|_c| CrystallizationProposal {
                weaver_id: self.weaver_id(),
                target_domain: 109,
                commands: Vec::new(), // заполняется движком при обработке
                priority: 100,
            })
            .collect()
    }

    fn check_promotion(
        &self,
        tick: u64,
        experience_state: &DomainState,
        anchors: &[&Token],
    ) -> Vec<PromotionProposal> {
        let mut proposals = Vec::new();

        for anchor in anchors {
            if (anchor.type_flags & TOKEN_FLAG_FRAME_ANCHOR) == 0 {
                continue;
            }
            let participant_anchor_count =
                Self::count_participant_anchors(anchor.sutra_id, experience_state, experience_state);
            for rule in &self.config.promotion_rules {
                if self.qualifies_for_promotion(anchor, rule, tick, participant_anchor_count) {
                    proposals.push(PromotionProposal {
                        weaver_id: self.weaver_id(),
                        anchor_id: anchor.sutra_id,
                        commands: Vec::new(),
                    });
                    break;
                }
            }
        }

        let _ = experience_state;
        proposals
    }

    fn weaver_id(&self) -> WeaverId {
        FRAME_WEAVER_ID
    }

    fn target_domain(&self) -> u16 {
        109 // EXPERIENCE
    }
}

// ============================================================================
// DREAM Phase integration
// ============================================================================

impl FrameWeaver {
    /// Собрать DreamProposal-ы для всех Frame-анкеров в EXPERIENCE,
    /// которые квалифицируются для промоции по правилам PromotionRule.
    ///
    /// Вызывается из AxiomEngine при переходе FallingAsleep → Dreaming.
    pub fn dream_propose(&self, ashti: &AshtiCore, tick: u64) -> Vec<DreamProposal> {
        let level = ashti.level_id();
        let exp_domain_id = level * 100 + 9;
        let sutra_domain_id = level * 100;

        let exp_state = match ashti.index_of(exp_domain_id).and_then(|i| ashti.state(i)) {
            Some(s) => s,
            None => return Vec::new(),
        };

        // SUTRA-стейт нужен для cross-domain подсчёта participant-анкеров (FW-TD-02)
        let sutra_state_opt = ashti.index_of(sutra_domain_id).and_then(|i| ashti.state(i));

        let mut proposals = Vec::new();

        for token in &exp_state.tokens {
            if (token.type_flags & TOKEN_FLAG_FRAME_ANCHOR) == 0 {
                continue;
            }
            if (token.type_flags & TOKEN_FLAG_PROMOTED_FROM_EXPERIENCE) != 0 {
                continue;
            }

            // Кол-во участников этого frame, которые уже являются SUTRA-анкерами
            let participant_anchor_count = match sutra_state_opt {
                Some(sutra_state) => {
                    Self::count_participant_anchors(token.sutra_id, exp_state, sutra_state)
                }
                None => 0,
            };

            for rule in &self.config.promotion_rules {
                if self.qualifies_for_promotion(token, rule, tick, participant_anchor_count) {
                    proposals.push(DreamProposal {
                        source: FRAME_WEAVER_ID,
                        priority: 100,
                        created_at_event: token.last_event_id,
                        kind: DreamProposalKind::Promotion {
                            anchor_id: token.sutra_id,
                            source_domain: exp_domain_id,
                            target_domain: sutra_domain_id,
                            rule_id: rule.id.clone(),
                        },
                    });
                    break; // одна промоция на frame за цикл
                }
            }
        }

        proposals
    }
}

/// Cosine similarity between two 8-dim u8 shell vectors. Returns [0, 1].
fn cosine_sim_shells(a: [u8; 8], b: [u8; 8]) -> f32 {
    let dot: f32 = a.iter().zip(b.iter()).map(|(&ai, &bi)| ai as f32 * bi as f32).sum();
    let norm_a: f32 = a.iter().map(|&ai| (ai as f32).powi(2)).sum::<f32>().sqrt();
    let norm_b: f32 = b.iter().map(|&bi| (bi as f32).powi(2)).sum::<f32>().sqrt();
    if norm_a < 1e-6 || norm_b < 1e-6 {
        return 0.0;
    }
    (dot / (norm_a * norm_b)).clamp(0.0, 1.0)
}

// ============================================================================
// Тесты
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use axiom_config::DomainConfig;
    use axiom_domain::{AshtiCore, DomainState};
    use axiom_ucl::OpCode;

    // ── helpers ──────────────────────────────────────────────────────────────

    fn make_syn_conn(source: u32, target: u32, layer: u8) -> Connection {
        let mut c = Connection::new(source, target, 110, 1);
        c.link_type = 0x0800 | ((layer as u16) << 4);
        c
    }

    fn empty_state() -> DomainState {
        DomainState::new(&DomainConfig::default())
    }

    fn state_with_conns(conns: Vec<Connection>) -> DomainState {
        let mut s = empty_state();
        s.connections = conns;
        s
    }

    // ── fnv1a_lineage_hash ───────────────────────────────────────────────────

    #[test]
    fn fnv1a_deterministic() {
        let h1 = FrameWeaver::fnv1a_lineage_hash(&[1, 2, 3]);
        let h2 = FrameWeaver::fnv1a_lineage_hash(&[1, 2, 3]);
        assert_eq!(h1, h2);
    }

    #[test]
    fn fnv1a_order_independent() {
        let h1 = FrameWeaver::fnv1a_lineage_hash(&[1, 2, 3]);
        let h2 = FrameWeaver::fnv1a_lineage_hash(&[3, 1, 2]);
        assert_eq!(h1, h2);
    }

    #[test]
    fn fnv1a_different_ids_differ() {
        let h1 = FrameWeaver::fnv1a_lineage_hash(&[1, 2, 3]);
        let h2 = FrameWeaver::fnv1a_lineage_hash(&[1, 2, 4]);
        assert_ne!(h1, h2);
    }

    // ── proposed_id_from_hash ───────────────────────────────────────────────

    // КТ1 3б: номер больше не формула (нижние 32 бита hash), а строка реестра Сутры.

    #[test]
    fn proposed_id_same_hash_same_id_never_zero() {
        let fw = FrameWeaver::with_default_config();
        let a = fw.proposed_id_from_hash(0xDEAD_BEEF_0000_0000);
        assert_ne!(a, 0);
        assert_eq!(fw.proposed_id_from_hash(0xDEAD_BEEF_0000_0000), a);
        assert_ne!(fw.proposed_id_from_hash(0x0000_0000_0000_ABCD), a);
    }

    #[test]
    fn proposed_id_comes_from_shared_registry() {
        let shared = SharedSutraRegistry::new();
        let mut fw = FrameWeaver::with_default_config();
        fw.set_sutra_registry(shared.clone());
        let id = fw.proposed_id_from_hash(0xABCD);
        assert_eq!(shared.source_of(id), Some((SourceKind::Frame, 0xABCD)));
    }

    // ── scan_state ──────────────────────────────────────────────────────────

    #[test]
    fn scan_empty_state_returns_no_candidates() {
        let fw = FrameWeaver::with_default_config();
        assert!(fw.scan_state(&empty_state(), 110).is_empty());
    }

    #[test]
    fn scan_single_layer_not_detected() {
        let fw = FrameWeaver::with_default_config();
        let state = state_with_conns(vec![make_syn_conn(10, 20, 1), make_syn_conn(10, 30, 1)]);
        assert!(fw.scan_state(&state, 110).is_empty());
    }

    #[test]
    fn scan_two_layer_pattern_detected() {
        let fw = FrameWeaver::with_default_config();
        let state = state_with_conns(vec![make_syn_conn(10, 20, 1), make_syn_conn(10, 30, 2)]);
        let result = fw.scan_state(&state, 110);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].participants.len(), 3); // head + 2 targets
    }

    #[test]
    fn scan_inactive_connections_ignored() {
        let fw = FrameWeaver::with_default_config();
        let mut c1 = make_syn_conn(10, 20, 1);
        let mut c2 = make_syn_conn(10, 30, 2);
        c1.flags = 0;
        c2.flags = 0;
        assert!(fw
            .scan_state(&state_with_conns(vec![c1, c2]), 110)
            .is_empty());
    }

    #[test]
    fn scan_non_syntactic_connections_ignored() {
        let fw = FrameWeaver::with_default_config();
        let mut c = Connection::new(10, 20, 110, 1);
        c.link_type = 0x0110; // category 0x01, not 0x08
        assert!(fw.scan_state(&state_with_conns(vec![c]), 110).is_empty());
    }

    #[test]
    fn scan_lineage_hash_order_independent() {
        let fw = FrameWeaver::with_default_config();
        let s1 = state_with_conns(vec![make_syn_conn(10, 20, 1), make_syn_conn(10, 30, 2)]);
        let s2 = state_with_conns(vec![make_syn_conn(10, 30, 2), make_syn_conn(10, 20, 1)]);
        let r1 = fw.scan_state(&s1, 110);
        let r2 = fw.scan_state(&s2, 110);
        assert_eq!(r1[0].lineage_hash, r2[0].lineage_hash);
    }

    #[test]
    fn scan_category_is_syntax() {
        let fw = FrameWeaver::with_default_config();
        let state = state_with_conns(vec![make_syn_conn(10, 20, 1), make_syn_conn(10, 30, 2)]);
        let result = fw.scan_state(&state, 110);
        assert_eq!(result[0].category, FRAME_CATEGORY_SYNTAX);
    }

    // ── build_crystallization_commands ──────────────────────────────────────

    #[test]
    fn crystallization_commands_count() {
        let fw = FrameWeaver::with_default_config();
        let state = state_with_conns(vec![make_syn_conn(10, 20, 1), make_syn_conn(10, 30, 2)]);
        let candidates = fw.scan_state(&state, 110);
        let cmds = fw.build_crystallization_commands(&candidates[0], 109);
        assert_eq!(cmds.len(), 4); // 1 anchor + 3 bonds (head + 2 targets)
    }

    #[test]
    fn crystallization_first_cmd_is_inject_token() {
        let fw = FrameWeaver::with_default_config();
        let state = state_with_conns(vec![make_syn_conn(10, 20, 1), make_syn_conn(10, 30, 2)]);
        let candidates = fw.scan_state(&state, 110);
        let cmds = fw.build_crystallization_commands(&candidates[0], 109);
        assert_eq!(cmds[0].opcode, OpCode::InjectToken as u16);
    }

    #[test]
    fn crystallization_remaining_cmds_are_bond_tokens() {
        let fw = FrameWeaver::with_default_config();
        let state = state_with_conns(vec![make_syn_conn(10, 20, 1), make_syn_conn(10, 30, 2)]);
        let candidates = fw.scan_state(&state, 110);
        let cmds = fw.build_crystallization_commands(&candidates[0], 109);
        for cmd in &cmds[1..] {
            assert_eq!(cmd.opcode, OpCode::BondTokens as u16);
        }
    }

    // ── update_candidates ───────────────────────────────────────────────────

    #[test]
    fn update_candidates_adds_new_with_stability_one() {
        let mut fw = FrameWeaver::with_default_config();
        let state = state_with_conns(vec![make_syn_conn(10, 20, 1), make_syn_conn(10, 30, 2)]);
        let scan = fw.scan_state(&state, 110);
        let hash = scan[0].lineage_hash;
        fw.update_candidates(scan, 1);
        assert_eq!(fw.candidates[&hash].stability_count, 1);
    }

    #[test]
    fn update_candidates_increments_stability_on_repeat() {
        let mut fw = FrameWeaver::with_default_config();
        let state = state_with_conns(vec![make_syn_conn(10, 20, 1), make_syn_conn(10, 30, 2)]);
        let hash = fw.scan_state(&state, 110)[0].lineage_hash;
        fw.update_candidates(fw.scan_state(&state, 110), 1);
        fw.update_candidates(fw.scan_state(&state, 110), 2);
        assert_eq!(fw.candidates[&hash].stability_count, 2);
    }

    #[test]
    fn update_candidates_removes_disappeared() {
        let mut fw = FrameWeaver::with_default_config();
        let state = state_with_conns(vec![make_syn_conn(10, 20, 1), make_syn_conn(10, 30, 2)]);
        let hash = fw.scan_state(&state, 110)[0].lineage_hash;
        fw.update_candidates(fw.scan_state(&state, 110), 1);
        fw.update_candidates(Vec::new(), 2);
        assert!(!fw.candidates.contains_key(&hash));
    }

    // ── on_tick — кристаллизация ─────────────────────────────────────────────

    #[test]
    fn on_tick_crystallizes_at_stability_threshold() {
        let mut fw = FrameWeaver::new(FrameWeaverConfig {
            scan_interval_ticks: 1,
            stability_threshold: 2,
            ..Default::default()
        });
        let mut ashti = AshtiCore::new(1);
        ashti
            .inject_connection(110, make_syn_conn(10, 20, 1))
            .unwrap();
        ashti
            .inject_connection(110, make_syn_conn(10, 30, 2))
            .unwrap();

        fw.on_tick(1, &ashti).unwrap();
        assert!(
            fw.drain_commands().is_empty(),
            "tick 1: stability=1, not yet stable"
        );

        fw.on_tick(2, &ashti).unwrap();
        let cmds = fw.drain_commands();
        assert!(
            !cmds.is_empty(),
            "tick 2: stability=2 >= threshold, should crystallize"
        );
        assert_eq!(cmds[0].opcode, OpCode::InjectToken as u16);
    }

    #[test]
    fn on_tick_no_crystallization_below_threshold() {
        let mut fw = FrameWeaver::new(FrameWeaverConfig {
            scan_interval_ticks: 1,
            stability_threshold: 5,
            ..Default::default()
        });
        let mut ashti = AshtiCore::new(1);
        ashti
            .inject_connection(110, make_syn_conn(10, 20, 1))
            .unwrap();
        ashti
            .inject_connection(110, make_syn_conn(10, 30, 2))
            .unwrap();

        for tick in 1..5 {
            fw.on_tick(tick, &ashti).unwrap();
            assert!(
                fw.drain_commands().is_empty(),
                "tick {tick}: still below threshold"
            );
        }
    }

    // ── on_tick — реактивация ────────────────────────────────────────────────

    #[test]
    fn on_tick_reactivates_existing_anchor() {
        let mut fw = FrameWeaver::new(FrameWeaverConfig {
            scan_interval_ticks: 1,
            stability_threshold: 2,
            ..Default::default()
        });
        let mut ashti = AshtiCore::new(1);
        ashti
            .inject_connection(110, make_syn_conn(10, 20, 1))
            .unwrap();
        ashti
            .inject_connection(110, make_syn_conn(10, 30, 2))
            .unwrap();

        // Вычислить hash и proposed_id, пока borrow на ashti ещё не активен
        let hash = {
            let maya = ashti.state(ashti.index_of(110).unwrap()).unwrap();
            fw.scan_state(maya, 110)[0].lineage_hash
        };
        let proposed_id = fw.proposed_id_from_hash(hash);

        // Посадить анкер в EXPERIENCE заранее
        let mut anchor = Token::new(proposed_id, 109, [0; 3], 1);
        anchor.type_flags = TOKEN_FLAG_FRAME_ANCHOR;
        anchor.lineage_hash = hash;
        ashti.inject_token(109, anchor).unwrap();

        fw.on_tick(1, &ashti).unwrap();
        fw.drain_commands(); // tick 1: stability=1, skip

        fw.on_tick(2, &ashti).unwrap();
        let cmds = fw.drain_commands();
        assert!(!cmds.is_empty());
        assert_eq!(cmds[0].opcode, OpCode::ReinforceFrame as u16);
    }

    // ── drain_commands ───────────────────────────────────────────────────────

    #[test]
    fn drain_commands_empties_pending() {
        let mut fw = FrameWeaver::with_default_config();
        let state = state_with_conns(vec![make_syn_conn(10, 20, 1), make_syn_conn(10, 30, 2)]);
        let candidates = fw.scan_state(&state, 110);
        fw.pending_commands
            .extend(fw.build_crystallization_commands(&candidates[0], 109));

        assert!(!fw.drain_commands().is_empty());
        assert!(fw.pending_commands.is_empty());
    }

    // ── check_promotion ──────────────────────────────────────────────────────

    #[test]
    fn check_promotion_fails_without_reactivations() {
        let fw = FrameWeaver::with_default_config();
        let mut anchor = Token::new(42, 109, [0; 3], 0);
        anchor.type_flags = TOKEN_FLAG_FRAME_ANCHOR;
        anchor.temperature = 255;
        anchor.mass = 255;
        // min_reactivations=10, но reactivation_counts пустой
        let proposals = fw.check_promotion(0, &empty_state(), &[&anchor]);
        assert!(proposals.is_empty());
    }

    #[test]
    fn check_promotion_skips_non_anchors() {
        let fw = FrameWeaver::with_default_config();
        let token = Token::new(42, 109, [0; 3], 0);
        // type_flags=0, не TOKEN_FLAG_FRAME_ANCHOR
        let proposals = fw.check_promotion(0, &empty_state(), &[&token]);
        assert!(proposals.is_empty());
    }

    // ── stats ────────────────────────────────────────────────────────────────

    #[test]
    fn stats_scans_increments_on_tick() {
        let mut fw = FrameWeaver::new(FrameWeaverConfig {
            scan_interval_ticks: 1,
            ..Default::default()
        });
        let ashti = AshtiCore::new(1);
        fw.on_tick(1, &ashti).unwrap();
        fw.on_tick(2, &ashti).unwrap();
        assert_eq!(fw.stats.scans_performed, 2);
    }

    // ── этап 1: tick в трейт-методах ────────────────────────────────────────

    #[test]
    fn check_promotion_respects_min_age() {
        let config = FrameWeaverConfig {
            promotion_rules: vec![PromotionRule {
                min_age_ticks: 500,
                min_reactivations: 0,
                min_temperature: 0,
                min_mass: 0,
                min_participant_anchors: 0,
                requires_codex_approval: false,
                id: "test".to_string(),
            }],
            ..Default::default()
        };
        let fw = FrameWeaver::new(config);
        let mut anchor = Token::new(42, 109, [0; 3], 100); // last_event_id = 100
        anchor.type_flags = TOKEN_FLAG_FRAME_ANCHOR;

        // tick=200: возраст = 200-100 = 100 < 500 → не дозрел
        let proposals = fw.check_promotion(200, &empty_state(), &[&anchor]);
        assert!(
            proposals.is_empty(),
            "не должен продвигать слишком молодой Frame"
        );

        // tick=700: возраст = 700-100 = 600 >= 500 → дозрел
        let proposals = fw.check_promotion(700, &empty_state(), &[&anchor]);
        assert!(
            !proposals.is_empty(),
            "должен предложить промоцию зрелого Frame"
        );
    }

    #[test]
    fn check_promotion_respects_min_participant_anchors() {
        let config = FrameWeaverConfig {
            promotion_rules: vec![PromotionRule {
                min_age_ticks: 0,
                min_reactivations: 0,
                min_temperature: 0,
                min_mass: 0,
                min_participant_anchors: 2,
                requires_codex_approval: false,
                id: "test_pa".to_string(),
            }],
            ..Default::default()
        };
        let fw = FrameWeaver::new(config);

        let anchor_id = 100u32;
        let participant_ids = [200u32, 300u32];

        let mut anchor = Token::new(anchor_id, 109, [0; 3], 0);
        anchor.type_flags = TOKEN_FLAG_FRAME_ANCHOR;

        // Без участников-анкеров → не квалифицируется
        let proposals = fw.check_promotion(0, &empty_state(), &[&anchor]);
        assert!(proposals.is_empty(), "без participant-анкеров промоция не должна происходить");

        // Создаём EXPERIENCE-стейт с двумя participant-анкерами и связями к ним
        let mut exp_state = empty_state();
        exp_state.tokens.push(anchor);
        for &pid in &participant_ids {
            let mut pt = Token::new(pid, 109, [0; 3], 0);
            pt.type_flags = TOKEN_FLAG_FRAME_ANCHOR; // участники сами являются анкерами
            exp_state.tokens.push(pt);
            let mut conn = Connection::new(anchor_id, pid, 109, 0);
            conn.link_type = 0x0810u16; // syntactic bond layer 1
            exp_state.connections.push(conn);
        }

        // check_promotion использует experience_state для аппроксимации → должен квалифицироваться
        let proposals = fw.check_promotion(0, &exp_state, &[&anchor]);
        assert!(!proposals.is_empty(), "с двумя participant-анкерами промоция должна быть предложена");
    }

    #[test]
    fn dream_propose_respects_min_participant_anchors() {
        // Правило: min_participant_anchors = 2
        let config = FrameWeaverConfig {
            scan_interval_ticks: 1,
            promotion_rules: vec![PromotionRule {
                min_age_ticks: 0,
                min_reactivations: 0,
                min_temperature: 200,
                min_mass: 100,
                min_participant_anchors: 2,
                requires_codex_approval: false,
                id: "test_pa2".to_string(),
            }],
            ..Default::default()
        };
        let fw = FrameWeaver::new(config);

        let anchor_id = 5000u32;
        let participant_ids = [5001u32, 5002u32, 5003u32];

        // Сборка ashti: участники НЕ являются анкерами в SUTRA
        let (ashti_no_sutra_anchors, _) = make_promotion_ashti(anchor_id, &participant_ids);
        let proposals = fw.dream_propose(&ashti_no_sutra_anchors, 0);
        assert!(
            proposals.is_empty(),
            "без SUTRA-анкеров среди участников min_participant_anchors=2 не выполняется"
        );

        // Сборка ashti: два участника являются анкерами в SUTRA-домене
        let (mut ashti_with_anchors, _) = make_promotion_ashti(anchor_id, &participant_ids);
        for &pid in &participant_ids[..2] {
            let sutra_idx = ashti_with_anchors.index_of(100).unwrap();
            if let Some(state) = ashti_with_anchors.state_mut(sutra_idx) {
                if let Some(t) = state.tokens.iter_mut().find(|t| t.sutra_id == pid) {
                    t.type_flags |= TOKEN_FLAG_FRAME_ANCHOR;
                }
            }
        }
        let proposals = fw.dream_propose(&ashti_with_anchors, 0);
        assert!(
            !proposals.is_empty(),
            "с двумя SUTRA-анкерами среди участников min_participant_anchors=2 должна быть промоция"
        );
    }

    #[test]
    fn trigger_high_confidence_fires_on_threshold() {
        let rule = CrystallizationRule {
            id: "hc".to_string(),
            priority: 10,
            trigger: RuleTrigger::HighConfidence(0.7),
            conditions: vec![],
            action: RuleAction::CrystallizeFull,
        };
        let fw = FrameWeaver::new(FrameWeaverConfig {
            crystallization_rules: vec![rule],
            // stability_threshold высокий чтобы baseline не мешал тесту правил
            stability_threshold: 1000,
            ..Default::default()
        });

        let make_candidate = |confidence: f32| FrameCandidate {
            anchor_position: [0; 3],
            participants: vec![],
            detected_at_tick: 0,
            stability_count: 100,
            category: FRAME_CATEGORY_SYNTAX,
            lineage_hash: 1,
            confidence,
            shell_similarity: 0.0,
            composed_of: vec![],
        };

        assert!(
            matches!(
                fw.evaluate_crystallization_rules(&make_candidate(0.5)),
                RuleAction::Defer { .. }
            ),
            "confidence 0.5 < 0.7 → Defer"
        );
        assert!(
            matches!(
                fw.evaluate_crystallization_rules(&make_candidate(0.8)),
                RuleAction::CrystallizeFull
            ),
            "confidence 0.8 >= 0.7 → CrystallizeFull"
        );
    }

    #[test]
    fn trigger_repeated_assembly_fires_after_window() {
        let rule = CrystallizationRule {
            id: "ra".to_string(),
            priority: 10,
            trigger: RuleTrigger::RepeatedAssembly { window_ticks: 100 },
            conditions: vec![],
            action: RuleAction::CrystallizeFull,
        };
        let fw = FrameWeaver::new(FrameWeaverConfig {
            scan_interval_ticks: 20,
            crystallization_rules: vec![rule],
            // stability_threshold высокий чтобы baseline не мешал тесту правил
            stability_threshold: 1000,
            ..Default::default()
        });

        let make_candidate = |stability_count: u32| FrameCandidate {
            anchor_position: [0; 3],
            participants: vec![],
            detected_at_tick: 0,
            stability_count,
            category: FRAME_CATEGORY_SYNTAX,
            lineage_hash: 2,
            confidence: 0.0,
            shell_similarity: 0.0,
            composed_of: vec![],
        };

        // 4 сканов × 20 тиков = 80 < 100 → Defer
        assert!(
            matches!(
                fw.evaluate_crystallization_rules(&make_candidate(4)),
                RuleAction::Defer { .. }
            ),
            "80 ticks assembled < window 100 → Defer"
        );
        // 5 сканов × 20 тиков = 100 >= 100 → CrystallizeFull
        assert!(
            matches!(
                fw.evaluate_crystallization_rules(&make_candidate(5)),
                RuleAction::CrystallizeFull
            ),
            "100 ticks assembled >= window 100 → CrystallizeFull"
        );
    }

    #[test]
    fn trigger_dream_cycle_fires_after_on_dream_wake() {
        let rule = CrystallizationRule {
            id: "dc".to_string(),
            priority: 10,
            trigger: RuleTrigger::DreamCycle,
            conditions: vec![],
            action: RuleAction::CrystallizeFull,
        };
        let mut fw = FrameWeaver::new(FrameWeaverConfig {
            scan_interval_ticks: 1,
            crystallization_rules: vec![rule],
            ..Default::default()
        });

        let candidate = FrameCandidate {
            anchor_position: [0; 3],
            participants: vec![],
            detected_at_tick: 0,
            stability_count: 0,
            category: FRAME_CATEGORY_SYNTAX,
            lineage_hash: 3,
            confidence: 0.0,
            shell_similarity: 0.0,
            composed_of: vec![],
        };

        // До on_dream_wake → Defer
        assert!(
            matches!(
                fw.evaluate_crystallization_rules(&candidate),
                RuleAction::Defer { .. }
            ),
            "без dream wake → Defer"
        );

        // После on_dream_wake → CrystallizeFull
        fw.on_dream_wake();
        assert!(
            matches!(
                fw.evaluate_crystallization_rules(&candidate),
                RuleAction::CrystallizeFull
            ),
            "после on_dream_wake → CrystallizeFull"
        );

        // Флаг сбрасывается после on_tick
        let ashti = AshtiCore::new(1);
        fw.on_tick(1, &ashti).unwrap();
        assert!(
            matches!(
                fw.evaluate_crystallization_rules(&candidate),
                RuleAction::Defer { .. }
            ),
            "после on_tick флаг сброшен → Defer"
        );
    }

    #[test]
    fn scan_state_computes_confidence_from_connection_strength() {
        let mut c1 = make_syn_conn(10, 20, 1);
        c1.strength = 0.8;
        let mut c2 = make_syn_conn(10, 30, 2);
        c2.strength = 0.4;
        let state = state_with_conns(vec![c1, c2]);
        let fw = FrameWeaver::new(FrameWeaverConfig {
            min_participants: 2,
            ..Default::default()
        });
        let candidates = fw.scan_state(&state, 110);
        assert_eq!(candidates.len(), 1);
        let conf = candidates[0].confidence;
        assert!(
            (conf - 0.6).abs() < 0.001,
            "ожидаемый confidence = (0.8+0.4)/2 = 0.6, получено {conf}"
        );
    }

    #[test]
    fn scan_records_correct_detection_tick() {
        let mut fw = FrameWeaver::new(FrameWeaverConfig {
            scan_interval_ticks: 1,
            ..Default::default()
        });
        let state = state_with_conns(vec![make_syn_conn(10, 20, 1), make_syn_conn(10, 30, 2)]);
        fw.scan(50, &state);
        // после scan() кандидат должен быть добавлен с detected_at_tick = 50
        let hash = fw.scan_state(&state, 0)[0].lineage_hash;
        assert_eq!(fw.candidates[&hash].detected_at_tick, 50);
    }

    #[test]
    fn stats_candidates_detected_increments() {
        let mut fw = FrameWeaver::new(FrameWeaverConfig {
            scan_interval_ticks: 1,
            ..Default::default()
        });
        let mut ashti = AshtiCore::new(1);
        ashti
            .inject_connection(110, make_syn_conn(10, 20, 1))
            .unwrap();
        ashti
            .inject_connection(110, make_syn_conn(10, 30, 2))
            .unwrap();

        fw.on_tick(1, &ashti).unwrap();
        assert_eq!(fw.stats.candidates_detected, 1);
        // Второй тик: тот же кандидат уже существует в map → не детектируется снова
        fw.on_tick(2, &ashti).unwrap();
        assert_eq!(fw.stats.candidates_detected, 1);
    }

    // ── этап 2: restore_frame_from_anchor ────────────────────────────────────

    fn make_frame_state(anchor_id: u32, participant_ids: &[u32]) -> DomainState {
        let mut state = empty_state();
        // Anchor token
        let mut anchor = Token::new(anchor_id, 109, [0; 3], 0);
        anchor.type_flags = TOKEN_FLAG_FRAME_ANCHOR | FRAME_CATEGORY_SYNTAX;
        anchor.lineage_hash = FrameWeaver::fnv1a_lineage_hash(
            &std::iter::once(anchor_id)
                .chain(participant_ids.iter().copied())
                .collect::<Vec<_>>(),
        );
        state.tokens.push(anchor);
        // Participant tokens + connections
        for (i, &pid) in participant_ids.iter().enumerate() {
            let ptok = Token::new(pid, 100, [0; 3], 0);
            state.tokens.push(ptok);
            let layer = (i as u8 % 8) + 1;
            let link_type = 0x0800u16 | ((layer as u16) << 4);
            let mut conn = Connection::new(anchor_id, pid, 109, 1);
            conn.link_type = link_type;
            conn.reserved_gate[0] = 0; // origin_domain BE hi
            conn.reserved_gate[1] = 110; // origin_domain BE lo (=110=MAYA)
            state.connections.push(conn);
        }
        state
    }

    #[test]
    fn restore_simple_frame() {
        let state = make_frame_state(1000, &[1001, 1002]);
        let r = restore_frame_from_anchor(1000, &state).unwrap();
        assert_eq!(r.anchor_id, 1000);
        assert_eq!(r.category, FRAME_CATEGORY_SYNTAX);
        assert_eq!(r.participants.len(), 2);
        assert!(r.participants.iter().all(|p| p.origin_domain_id == 110));
    }

    #[test]
    fn restore_returns_error_for_non_anchor() {
        let mut state = empty_state();
        let tok = Token::new(42, 109, [0; 3], 0); // type_flags=0
        state.tokens.push(tok);
        let err = restore_frame_from_anchor(42, &state).unwrap_err();
        assert!(matches!(err, RestoreError::NotAFrameAnchor));
    }

    #[test]
    fn restore_returns_error_for_missing_anchor() {
        let err = restore_frame_from_anchor(9999, &empty_state()).unwrap_err();
        assert!(matches!(err, RestoreError::AnchorNotFound));
    }

    #[test]
    fn restore_detects_dangling_participant() {
        let mut state = empty_state();
        let mut anchor = Token::new(1000, 109, [0; 3], 0);
        anchor.type_flags = TOKEN_FLAG_FRAME_ANCHOR;
        state.tokens.push(anchor);
        // Связь к target 9999, которого нет в tokens
        let mut conn = Connection::new(1000, 9999, 109, 1);
        conn.link_type = 0x0810; // syntactic, layer 1
        state.connections.push(conn);
        let err = restore_frame_from_anchor(1000, &state).unwrap_err();
        assert!(matches!(err, RestoreError::DanglingParticipant(9999)));
    }

    #[test]
    fn restore_extracts_correct_layers() {
        let mut state = empty_state();
        let mut anchor = Token::new(1000, 109, [0; 3], 0);
        anchor.type_flags = TOKEN_FLAG_FRAME_ANCHOR;
        state.tokens.push(anchor);
        // 8 участников, по одному на каждый слой
        for layer in 1u8..=8 {
            let pid = 2000 + layer as u32;
            state.tokens.push(Token::new(pid, 100, [0; 3], 0));
            let link_type = 0x0800u16 | ((layer as u16) << 4);
            let mut conn = Connection::new(1000, pid, 109, 1);
            conn.link_type = link_type;
            state.connections.push(conn);
        }
        let r = restore_frame_from_anchor(1000, &state).unwrap();
        assert_eq!(r.participants.len(), 8);
        let mut found_layers: Vec<u8> = r.participants.iter().map(|p| p.layer).collect();
        found_layers.sort_unstable();
        assert_eq!(found_layers, vec![1, 2, 3, 4, 5, 6, 7, 8]);
    }

    // ── этап 2: промоция с restore_frame_from_anchor ─────────────────────────

    fn make_promotion_ashti(anchor_id: u32, participant_ids: &[u32]) -> (AshtiCore, u64) {
        let mut ashti = AshtiCore::new(1);
        // EXPERIENCE = level*100+9 = 109
        let mut anchor = Token::new(anchor_id, 109, [0; 3], 0);
        anchor.type_flags = TOKEN_FLAG_FRAME_ANCHOR | FRAME_CATEGORY_SYNTAX;
        anchor.lineage_hash = FrameWeaver::fnv1a_lineage_hash(
            &std::iter::once(anchor_id)
                .chain(participant_ids.iter().copied())
                .collect::<Vec<_>>(),
        );
        anchor.temperature = 255;
        anchor.mass = 255;
        ashti.inject_token(109, anchor).unwrap();
        // Inject participant tokens into SUTRA (100) и в EXPERIENCE (109) для restore_frame_from_anchor
        for &pid in participant_ids {
            ashti
                .inject_token(100, Token::new(pid, 100, [0; 3], 0))
                .unwrap();
            ashti
                .inject_token(109, Token::new(pid, 109, [0; 3], 0))
                .unwrap();
        }
        // Inject syntactic bonds in EXPERIENCE
        for (i, &pid) in participant_ids.iter().enumerate() {
            let layer = (i as u8 % 8) + 1;
            let link_type = 0x0800u16 | ((layer as u16) << 4);
            let mut conn = Connection::new(anchor_id, pid, 109, 1);
            conn.link_type = link_type;
            conn.reserved_gate[1] = 110; // origin_domain=110
            ashti.inject_connection(109, conn).unwrap();
        }
        let hash = FrameWeaver::fnv1a_lineage_hash(
            &std::iter::once(anchor_id)
                .chain(participant_ids.iter().copied())
                .collect::<Vec<_>>(),
        );
        (ashti, hash)
    }

    #[test]
    fn promotion_creates_sutra_frame_with_participants() {
        // DREAM Phase V1.0: промоция убрана из on_tick.
        // Теперь промоция инициируется через dream_propose() при засыпании.
        let config = FrameWeaverConfig {
            scan_interval_ticks: 1,
            promotion_rules: vec![PromotionRule {
                min_age_ticks: 0,
                min_reactivations: 0,
                min_temperature: 200,
                min_mass: 100,
                min_participant_anchors: 0,
                requires_codex_approval: false,
                id: "test_promo".to_string(),
            }],
            ..Default::default()
        };
        let fw = FrameWeaver::new(config);
        let anchor_id = 5000u32;
        let participants = &[5001u32, 5002, 5003];
        let (ashti, _hash) = make_promotion_ashti(anchor_id, participants);

        // dream_propose() должна найти Frame и вернуть Promotion proposal
        let proposals = fw.dream_propose(&ashti, 0);
        assert_eq!(proposals.len(), 1, "ожидается одно Promotion proposal");
        assert!(
            matches!(
                &proposals[0].kind,
                crate::over_domain::dream_phase::cycle::DreamProposalKind::Promotion { anchor_id: aid, .. }
                if *aid == 5000
            ),
            "proposal должен содержать anchor_id=5000"
        );

        // on_tick больше не генерирует promotion-команды
        let mut fw_mut = FrameWeaver::new(FrameWeaverConfig {
            scan_interval_ticks: 1,
            promotion_rules: vec![PromotionRule {
                min_age_ticks: 0,
                min_reactivations: 0,
                min_temperature: 200,
                min_mass: 100,
                min_participant_anchors: 0,
                requires_codex_approval: false,
                id: "test_promo".to_string(),
            }],
            ..Default::default()
        });
        fw_mut.on_tick(200_000, &ashti).unwrap();
        let cmds = fw_mut.drain_commands();
        let bond_count = cmds
            .iter()
            .filter(|c| c.opcode == OpCode::BondTokens as u16)
            .count();
        assert_eq!(
            bond_count, 0,
            "on_tick не должен генерировать promotion BondTokens"
        );
    }

    #[test]
    fn promotion_skipped_for_dangling_anchor() {
        let config = FrameWeaverConfig {
            scan_interval_ticks: 1,
            promotion_rules: vec![PromotionRule {
                min_age_ticks: 0,
                min_reactivations: 0,
                min_temperature: 200,
                min_mass: 100,
                min_participant_anchors: 0,
                requires_codex_approval: false,
                id: "test_promo".to_string(),
            }],
            ..Default::default()
        };
        let mut fw = FrameWeaver::new(config);
        let mut ashti = AshtiCore::new(1);
        // Анкер есть, но нет связей → restore вернёт Ok с пустыми participants
        let mut anchor = Token::new(7000, 109, [0; 3], 0);
        anchor.type_flags = TOKEN_FLAG_FRAME_ANCHOR | FRAME_CATEGORY_SYNTAX;
        anchor.temperature = 255;
        anchor.mass = 255;
        ashti.inject_token(109, anchor).unwrap();
        // Добавить связь к несуществующему токену
        let mut bad_conn = Connection::new(7000, 9999, 109, 1);
        bad_conn.link_type = 0x0810;
        ashti.inject_connection(109, bad_conn).unwrap();

        fw.on_tick(200_000, &ashti).unwrap();
        let cmds = fw.drain_commands();
        // restore вернёт DanglingParticipant → промоция пропущена
        assert!(
            cmds.is_empty(),
            "промоция не должна выполняться при dangling participant"
        );
        assert_eq!(fw.stats.promotions_proposed, 0);
    }

    #[test]
    fn on_boot_passes_with_default_genome() {
        let genome = Arc::new(Genome::default_ashti_core());
        let mut fw = FrameWeaver::with_default_config();
        assert!(
            fw.on_boot(&genome).is_ok(),
            "дефолтный GENOME должен давать FrameWeaver доступ ко всем нужным ресурсам"
        );
    }

    #[test]
    fn on_boot_fails_when_genome_denies_access() {
        use axiom_genome::types::{ModuleId as M, ResourceId as R};

        // Строим Genome без права ExperienceMemory для FrameWeaver
        let mut genome = Genome::default_ashti_core();
        genome.access_rules.retain(|rule| {
            !(rule.module == M::FrameWeaver && rule.resource == R::ExperienceMemory)
        });
        let genome = Arc::new(genome);

        let mut fw = FrameWeaver::with_default_config();
        assert!(
            matches!(fw.on_boot(&genome), Err(OverDomainError::GenomeDenied)),
            "без ExperienceMemory/ReadWrite on_boot должен вернуть GenomeDenied"
        );
    }

    // ── V7-A1: Composition bonds ──────────────────────────────────────────────

    fn make_frame_candidate(participant_ids: &[u32]) -> FrameCandidate {
        let participants = participant_ids
            .iter()
            .map(|&id| Participant {
                sutra_id: id,
                origin_domain_id: 110,
                role_link_type: link_types::SYNTACTIC_SUBJECT,
                layer: 1,
            })
            .collect();
        let lineage_hash = FrameWeaver::fnv1a_lineage_hash(participant_ids);
        FrameCandidate {
            anchor_position: [0; 3],
            participants,
            detected_at_tick: 0,
            stability_count: 3,
            category: FRAME_CATEGORY_SYNTAX,
            lineage_hash,
            confidence: 1.0,
            shell_similarity: 0.0,
            composed_of: vec![],
        }
    }

    fn exp_state_with_frame_anchors(anchor_ids: &[u32]) -> DomainState {
        let mut s = empty_state();
        for &id in anchor_ids {
            let mut tok = Token::new(id, 109, [0; 3], 0);
            tok.type_flags = TOKEN_FLAG_FRAME_ANCHOR;
            s.tokens.push(tok);
        }
        s
    }

    #[test]
    fn detect_composed_of_empty_when_no_parent_frames() {
        let candidate = make_frame_candidate(&[10, 20, 30]);
        let exp = empty_state(); // нет Frame-анкеров
        let result = FrameWeaver::detect_composed_of(&candidate, &exp);
        assert!(result.is_empty());
    }

    #[test]
    fn detect_composed_of_finds_participant_frame_anchor() {
        let candidate = make_frame_candidate(&[10, 200, 30]);
        // 200 — Frame-анкер в EXPERIENCE
        let exp = exp_state_with_frame_anchors(&[200]);
        let result = FrameWeaver::detect_composed_of(&candidate, &exp);
        assert_eq!(result, vec![200]);
    }

    #[test]
    fn detect_composed_of_finds_multiple_parents() {
        let candidate = make_frame_candidate(&[100, 200, 300, 400]);
        // 200 и 400 — Frame-анкеры
        let exp = exp_state_with_frame_anchors(&[200, 400]);
        let result = FrameWeaver::detect_composed_of(&candidate, &exp);
        assert_eq!(result.len(), 2);
        assert!(result.contains(&200));
        assert!(result.contains(&400));
    }

    #[test]
    fn detect_composed_of_ignores_non_anchor_tokens() {
        let candidate = make_frame_candidate(&[10, 20, 30]);
        // токен 20 есть в EXPERIENCE, но НЕ является Frame-анкером
        let mut exp = empty_state();
        let tok = Token::new(20, 109, [0; 3], 0); // type_flags = 0
        exp.tokens.push(tok);
        let result = FrameWeaver::detect_composed_of(&candidate, &exp);
        assert!(result.is_empty());
    }

    #[test]
    fn crystallization_commands_include_composition_bond() {
        let mut candidate = make_frame_candidate(&[10, 200, 30]);
        candidate.composed_of = vec![200]; // участник 200 = родительский Frame

        let fw = FrameWeaver::with_default_config();
        let cmds = fw.build_crystallization_commands(&candidate, 109);

        // Должен быть хотя бы один BondTokens с COMPOSITION_BOND link_type
        let has_comp_bond = cmds.iter().any(|cmd| {
            if cmd.opcode != OpCode::BondTokens as u16 {
                return false;
            }
            let payload: BondTokensPayload = cmd.get_payload();
            payload.link_type == link_types::COMPOSITION_BOND && payload.target_id == 200
        });
        assert!(has_comp_bond, "должен быть COMPOSITION_BOND → 200");
    }

    #[test]
    fn crystallization_commands_no_composition_bond_when_no_parents() {
        let candidate = make_frame_candidate(&[10, 20, 30]);
        // composed_of = [] (по умолчанию)
        let fw = FrameWeaver::with_default_config();
        let cmds = fw.build_crystallization_commands(&candidate, 109);

        let has_comp_bond = cmds.iter().any(|cmd| {
            if cmd.opcode != OpCode::BondTokens as u16 {
                return false;
            }
            let payload: BondTokensPayload = cmd.get_payload();
            payload.link_type == link_types::COMPOSITION_BOND
        });
        assert!(!has_comp_bond, "не должно быть COMPOSITION_BOND без родителей");
    }

    #[test]
    fn composition_store_updated_after_on_tick_crystallization() {
        let mut fw = FrameWeaver::new(FrameWeaverConfig {
            scan_interval_ticks: 1,
            stability_threshold: 2,
            ..Default::default()
        });
        let mut ashti = AshtiCore::new(1);
        // MAYA: два синтаксических conn от токена 10
        ashti.inject_connection(110, make_syn_conn(10, 20, 1)).unwrap();
        ashti.inject_connection(110, make_syn_conn(10, 30, 2)).unwrap();

        // EXPERIENCE: токен 20 = Frame-анкер (родитель)
        let mut parent_anchor = Token::new(20, 109, [0; 3], 0);
        parent_anchor.type_flags = TOKEN_FLAG_FRAME_ANCHOR;
        parent_anchor.lineage_hash = 9999; // другой hash (не пересекается)
        ashti.inject_token(109, parent_anchor).unwrap();

        // Tick 1: stability = 1 (below threshold)
        fw.on_tick(1, &ashti).unwrap();
        fw.drain_commands();

        // Tick 2: stability = 2 → кристаллизация
        fw.on_tick(2, &ashti).unwrap();
        fw.drain_commands();

        // composition_store должен содержать запись: новый Frame → [20]
        assert!(
            !fw.composition_store.is_empty(),
            "composition_store должен быть заполнен после кристаллизации"
        );
        let new_hash = {
            let maya = ashti.state(ashti.index_of(110).unwrap()).unwrap();
            fw.scan_state_pub(maya, 110)[0].lineage_hash
        };
        let new_anchor_id = fw.proposed_id_from_hash(new_hash);
        let parents = fw.composition_store.get(new_anchor_id);
        assert!(parents.is_some());
        assert!(parents.unwrap().contains(&20));
    }

    #[test]
    fn composition_store_level_c1_atom_no_parents() {
        let store = FrameCompositionStore::default();
        assert!(matches!(store.composition_level(42), FrameComposition::C1Atom));
    }

    #[test]
    fn composition_store_level_c2_molecule_one_parent() {
        let mut store = FrameCompositionStore::default();
        store.record(42, vec![100]);
        assert!(matches!(
            store.composition_level(42),
            FrameComposition::C2Molecule
        ));
    }

    #[test]
    fn composition_store_level_c3_structure_two_parents() {
        let mut store = FrameCompositionStore::default();
        store.record(42, vec![100, 200]);
        assert!(matches!(
            store.composition_level(42),
            FrameComposition::C3Structure
        ));
    }

    // ── Shell-TD-01: stability_threshold baseline ────────────────────────────

    #[test]
    fn shell_proximity_rule_alone_still_crystallizes_at_threshold() {
        // Shell-TD-01: ShellProximity rule alone (threshold=1.1, невозможно достичь)
        // при stability_count >= stability_threshold должна кристаллизовать через baseline.
        use crate::over_domain::weavers::frame::{
            CrystallizationRule, FrameWeaverConfig, RuleAction, RuleTrigger,
        };
        let config = FrameWeaverConfig {
            scan_interval_ticks: 1,
            stability_threshold: 2,
            crystallization_rules: vec![CrystallizationRule {
                id: "shell_high".to_string(),
                trigger: RuleTrigger::ShellProximity(1.1), // невозможный порог
                conditions: vec![],
                action: RuleAction::CrystallizeFull,
                priority: 10,
            }],
            ..Default::default()
        };
        let mut fw = FrameWeaver::new(config);
        let mut ashti = AshtiCore::new(1);
        ashti.inject_connection(110, make_syn_conn(10, 20, 1)).unwrap();
        ashti.inject_connection(110, make_syn_conn(10, 30, 2)).unwrap();

        fw.on_tick(1, &ashti).unwrap();
        assert!(fw.drain_commands().is_empty(), "tick 1: below threshold");

        fw.on_tick(2, &ashti).unwrap();
        let cmds = fw.drain_commands();
        assert!(!cmds.is_empty(),
            "Shell-TD-01: stability_threshold baseline must fire even when ShellProximity rule never matches");
    }

    #[test]
    fn scan_finds_0x0b_bond_participants_and_computes_shell_similarity() {
        // Интеграционный тест: scan_state должен находить 0x0B bond участников
        // и вычислять ненулевой shell_similarity при заполненном shell_registry.
        let source_id: u32 = 0x4000_0042;  // text_stable_id
        let anchor_a: u32 = 0x8000_0101;
        let anchor_b: u32 = 0x8000_0202;

        // Syntactic connections (0x08) — минимум 2 разных слоя
        let mut syn1 = Connection::new(source_id, 0x0001_0001, 110, 1);
        syn1.link_type = 0x0810; syn1.flags = FLAG_ACTIVE;
        let mut syn2 = Connection::new(source_id, 0x0001_0002, 110, 2);
        syn2.link_type = 0x0820; syn2.flags = FLAG_ACTIVE;

        // 0x0B bonds (SEMANTIC_ANCHOR_BOND)
        let mut bond_a = Connection::new(source_id, anchor_a, 110, 3);
        bond_a.link_type = 0x0B01; bond_a.flags = FLAG_ACTIVE;
        let mut bond_b = Connection::new(source_id, anchor_b, 110, 4);
        bond_b.link_type = 0x0B01; bond_b.flags = FLAG_ACTIVE;

        let mut state = empty_state();
        state.connections = vec![syn1, syn2, bond_a, bond_b];

        let shell_a: [u8; 8] = [200, 100, 50, 20, 10, 0, 0, 0];
        let shell_b: [u8; 8] = [0, 10, 50, 100, 200, 150, 80, 30];

        let mut fw = FrameWeaver::with_default_config();
        let mut registry = HashMap::new();
        registry.insert(anchor_a, shell_a);
        registry.insert(anchor_b, shell_b);
        fw.set_shell_registry(registry);
        fw.set_anchor_shell_refs(vec![
            ([5000i16, 0, 8000], shell_a),
            ([0i16, 5000, 2000], shell_b),
        ]);

        let candidates = fw.scan_state(&state, 110);
        assert_eq!(candidates.len(), 1, "должен найти 1 кандидат");
        assert!(
            candidates[0].shell_similarity > 0.0,
            "shell_similarity должен быть > 0 с 0x0B bond участниками, got {}",
            candidates[0].shell_similarity
        );
    }

    #[test]
    fn shell_similarity_nonzero_with_anchor_participants() {
        // Проверяет что compute_shell_similarity > 0 когда участники-якоря в shell_registry.
        let anchor_sutra_id_a: u32 = 0x8000_0101;
        let anchor_sutra_id_b: u32 = 0x8000_0202;
        let shell_a: [u8; 8] = [200, 100, 50, 20, 10, 0, 0, 0];
        let shell_b: [u8; 8] = [0, 10, 50, 100, 200, 150, 80, 30];

        let mut registry = HashMap::new();
        registry.insert(anchor_sutra_id_a, shell_a);
        registry.insert(anchor_sutra_id_b, shell_b);

        let participants = vec![
            Participant { sutra_id: 0x4000_0001, origin_domain_id: 110, role_link_type: 0x0810, layer: 1 },
            Participant { sutra_id: anchor_sutra_id_a, origin_domain_id: 110, role_link_type: 0x0B01, layer: 0 },
            Participant { sutra_id: anchor_sutra_id_b, origin_domain_id: 110, role_link_type: 0x0B01, layer: 0 },
        ];
        let anchor_shell_refs = vec![
            ([5000i16, 0, 8000], shell_a),
            ([0i16, 5000, 2000], shell_b),
        ];

        let sim = FrameWeaver::compute_shell_similarity(
            &participants,
            &registry,
            [0i16; 3],
            &anchor_shell_refs,
        );
        assert!(sim > 0.0, "shell_similarity должен быть > 0 при якорных участниках, got {}", sim);
    }

    #[test]
    fn no_rules_empty_list_crystallizes_at_threshold() {
        // Убедиться что пустой список правил продолжает работать корректно
        let mut fw = FrameWeaver::new(FrameWeaverConfig {
            scan_interval_ticks: 1,
            stability_threshold: 2,
            crystallization_rules: vec![],
            ..Default::default()
        });
        let mut ashti = AshtiCore::new(1);
        ashti.inject_connection(110, make_syn_conn(10, 20, 1)).unwrap();
        ashti.inject_connection(110, make_syn_conn(10, 30, 2)).unwrap();

        fw.on_tick(1, &ashti).unwrap();
        assert!(fw.drain_commands().is_empty());
        fw.on_tick(2, &ashti).unwrap();
        assert!(!fw.drain_commands().is_empty(), "empty rules: threshold baseline must work");
    }
}

/// КТ1 шаг 4: значения хешей сняты до перевода на общий `sutra_ids::Fnv1a`
/// и закреплены — хеши кадров и дилемм служат ключами реестра Сутры и лежат на диске.
#[cfg(test)]
mod fnv_golden {
    use super::*;
    #[test]
    fn lineage_hash_value_is_frozen() {
        assert_eq!(FrameWeaver::fnv1a_lineage_hash(&[3, 1, 2]), 0xd0aa6218672cf5ab);
        assert_eq!(FrameWeaver::fnv1a_lineage_hash(&[40, 10, 30, 20]), 0xdfd466d299e427e5);
    }
}
