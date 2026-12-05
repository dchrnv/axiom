// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2024-2026 Chernov Denys
//
// AXIOM Runtime — оркестрация всей системы
//
// Главный цикл: UCL → COM → Frontier → State.
// Интеграция всех компонентов в единый Engine.

//! AXIOM Runtime — оркестрация всей системы: Engine, Guardian, Snapshot, Adapters.

#![deny(unsafe_code)]
#![allow(missing_docs)]

/// Adapters — trait-границы для внешних адаптеров
pub mod adapters;
/// AdaptiveTickRate — Variable Tick Rate (Axiom Sentinel V1.0, Фаза 3)
pub mod adaptive;
/// Broadcast-типы для внешних адаптеров (детальные снапшоты, domain detail).
/// LastDreamSummary всегда доступна; DomainDetailSnapshot и связанные — при feature "adapters".
pub mod broadcast;
/// Channel — in-process очередь команд и событий
pub mod channel;
/// Engine — центральный оркестратор
pub mod engine;
/// Gateway — единая точка входа для внешних запросов
pub mod gateway;
/// Guardian — надоменный контроль CODEX-правил
pub mod guardian;
mod orchestrator;
/// Over-Domain Layer: Guardians + Weavers (Over_Domain_Layer_V1_1.md)
pub mod over_domain;
/// ProcessingResult — диагностический результат process_and_observe()
pub mod result;
/// Snapshot — сохранение и восстановление состояния
pub mod snapshot;
/// Все места рождения sutra_id (AXMONE КТ1)
pub(crate) mod sutra_ids;
/// Реестр Сутры — единственное место выдачи sutra_id (AXMONE КТ1, шаг 2). Паспорт: sutra_registry/PASSPORT.md
pub mod sutra_registry;
/// Приёмная — буфер между ядром и миром, единственный выдающий номера (AXMONE). Паспорт: receiving/PASSPORT.md
pub mod receiving;
/// Subsystem Gravity — PRIM-TD-03: семантическое притяжение/отталкивание к якорям
pub mod subsystem_gravity;

pub use adapters::{DirectAdapter, Effector, EventBus, EventObserver, Perceptor, RuntimeAdapter};
pub use adaptive::{AdaptiveTickRate, TickRateReason};
pub use broadcast::LastDreamSummary;
#[cfg(feature = "adapters")]
pub use broadcast::{ConnectionSnapshot, DomainDetailSnapshot, TokenSnapshot};
pub use channel::{Channel, ChannelBatchResult};
pub use engine::{
    domain_name, AnchorLoadReport, LINK_PART_OF, AnchorRefusal, AxiomEngine, AxiomError, Place, SleepTransfer, TickSchedule,
};
pub use subsystem_gravity::SubsystemGravityRule;
pub use gateway::Gateway;
pub use guardian::{
    CodexAction, Guardian, GuardianConfig, GuardianError, GuardianStats, InhibitAction,
    InhibitReason, ReflexDecision, RoleStats, VetoReason,
};
pub use over_domain::{
    CrystallizationProposal, OverDomainComponent, OverDomainError, PromotionProposal, Weaver,
    WeaverId,
};
pub use over_domain::{
    DreamPhaseEvent, DreamPhaseState, DreamPhaseStats, GatewayPriority, SleepTrigger, WakeReason,
};
pub use over_domain::{
    DreamScheduler, DreamSchedulerConfig, DreamSchedulerStats, SleepDecision, SleepTriggerKind,
};
pub use over_domain::{FatigueSnapshot, FatigueTracker, FatigueWeights, IdleTracker};
pub use over_domain::{FrameWeaver, FrameWeaverConfig, FrameWeaverStats};
pub use result::{ProcessingPath, ProcessingResult};
pub use receiving::{Fatigue, MemoryBudget, NoRoom, Receiving};
pub use snapshot::{DomainSnapshot, EngineSnapshot};
pub use sutra_registry::{
    RegistryFull, RestoreError, SharedSutraRegistry, SourceKind, SutraRegistry, SutraRow,
};
