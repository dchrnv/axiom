//! AXIOM Config — система конфигурации
//!
//! Загрузка, парсинг и валидация конфигураций из YAML.
//!
//! # Модули
//!
//! - `domain_config` — DomainConfig (128 байт) с 5 блоками конфигурации
//! - `heartbeat_config` — HeartbeatConfig для периодической активации
//! - `loader` — ConfigLoader для загрузки и валидации YAML
//!
//! # Примеры
//!
//! ```
//! use axiom_config::{DomainConfig, HeartbeatConfig, StructuralRole, DomainType};
//!
//! // Создание DomainConfig
//! let config = DomainConfig::new(1, DomainType::Logic, StructuralRole::Logic);
//! assert_eq!(config.domain_id, 1);
//!
//! // Создание HeartbeatConfig
//! let heartbeat = HeartbeatConfig::medium();
//! assert_eq!(heartbeat.interval, 1024);
//! ```

#![deny(unsafe_code)]
#![warn(missing_docs)]

/// Якорные токены — калибровка семантического пространства
pub mod anchor;
pub mod domain_config;
pub mod dream_config;
pub mod heartbeat_config;
pub mod loader;
/// Бюджет памяти и доли Сутры
pub mod memory_config;
/// Пресеты токенов и связей
pub mod preset;
/// JSON-схемы и валидация
pub mod schema;
/// Граф зависимостей когнитивных подсистем
pub mod subsystem_dependencies;
/// Горячая перезагрузка конфигурации
pub mod watcher;

pub use anchor::{Anchor, AnchorLayer, AnchorMatch, AnchorSet, MatchType};
pub use domain_config::{
    DomainConfig, DomainType, StructuralRole, DOMAIN_ACTIVE, DOMAIN_LOCKED, DOMAIN_TEMPORARY,
    GUARDIAN_CHECK_REQUIRED, MEMBRANE_ADAPTIVE, MEMBRANE_CLOSED, MEMBRANE_OPEN, MEMBRANE_SEMI,
    PROCESSING_ACTIVE, PROCESSING_FROZEN, PROCESSING_IDLE,
};
pub use dream_config::{CycleConfig, DreamConfig, FatigueWeightsConfig, SchedulerConfig};
pub use heartbeat_config::HeartbeatConfig;
pub use loader::{
    AxiomConfig, ConfigError, ConfigLoader, LoadedAxiomConfig, LoaderConfig, PresetsConfig,
    RuntimeConfig, SchemaConfig,
};
pub use memory_config::{BudgetSetting, MemoryConfig};
pub use preset::{ConnectionPreset, TokenPreset};
pub use subsystem_dependencies::{NaturalTension, SubsystemDep, SubsystemDependencies};
pub use watcher::ConfigWatcher;
