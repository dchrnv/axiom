// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2024-2026 Chernov Denys
//
// Сериализуемые структуры данных хранилища.
//
// Отдельный слой между внутренними типами ядра и форматом на диске.
// Позволяет эволюционировать формат независимо от структур ядра.

use axiom_arbiter::{ExperienceTrace, TensionTrace};
use axiom_config::DomainConfig;
use axiom_core::{Connection, Token};
use serde::{Deserialize, Serialize};

/// Состояние одного домена на диске.
///
/// `config` опционален для обратной совместимости: файлы записанные до
/// Memory Persistence V1.1 не содержат это поле → десериализуется как `None`.
#[derive(Debug, Serialize, Deserialize)]
pub struct StoredDomain {
    pub domain_id: u32,
    pub tokens: Vec<Token>,
    pub connections: Vec<Connection>,
    /// DomainConfig домена на момент сохранения (None в старых файлах)
    #[serde(default)]
    pub config: Option<DomainConfig>,
}

/// Experience trace на диске.
/// Зеркало ExperienceTrace с weight уже применённым при загрузке.
#[derive(Debug, Serialize, Deserialize)]
pub struct StoredTrace {
    pub pattern: Token,
    pub weight: f32,
    pub created_at: u64,
    pub last_used: u64,
    pub success_count: u32,
    pub pattern_hash: u64,
}

impl From<&ExperienceTrace> for StoredTrace {
    fn from(t: &ExperienceTrace) -> Self {
        Self {
            pattern: t.pattern,
            weight: t.weight,
            created_at: t.created_at,
            last_used: t.last_used,
            success_count: t.success_count,
            pattern_hash: t.pattern_hash,
        }
    }
}

impl From<StoredTrace> for ExperienceTrace {
    fn from(s: StoredTrace) -> Self {
        Self {
            pattern: s.pattern,
            weight: s.weight,
            created_at: s.created_at,
            last_used: s.last_used,
            success_count: s.success_count,
            pattern_hash: s.pattern_hash,
        }
    }
}

/// Tension trace на диске.
#[derive(Debug, Serialize, Deserialize)]
pub struct StoredTensionTrace {
    pub pattern: Token,
    pub temperature: u8,
    pub created_at: u64,
}

impl From<&TensionTrace> for StoredTensionTrace {
    fn from(t: &TensionTrace) -> Self {
        Self {
            pattern: t.pattern,
            temperature: t.temperature,
            created_at: t.created_at,
        }
    }
}

impl From<StoredTensionTrace> for TensionTrace {
    fn from(s: StoredTensionTrace) -> Self {
        Self {
            pattern: s.pattern,
            temperature: s.temperature,
            created_at: s.created_at,
        }
    }
}

/// Калибровочная запись TrustConfig на диске: (source, advisory_type, min_confidence).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredTrustEntry {
    pub source: u8,
    pub advisory_type: u8,
    pub min_confidence: f32,
}

/// Полное состояние Engine на диске.
#[derive(Debug, Serialize, Deserialize)]
pub struct StoredEngineState {
    pub tick_count: u64,
    pub com_next_id: u64,
    pub domains: Vec<StoredDomain>,
    pub traces: Vec<StoredTrace>,
    pub tension: Vec<StoredTensionTrace>,
    /// ARB-TD-05: калиброванные min_confidence значения TrustConfig.
    #[serde(default)]
    pub trust_calibration: Vec<StoredTrustEntry>,
    /// ARB-TD-06: веса октантов CognitiveProfile.
    #[serde(default)]
    pub octant_weights: Option<[f32; 8]>,
    /// CR-TD-04: ActivityTrace history (bincode bytes).
    /// None в старых файлах → холодный старт истории активности.
    #[serde(default)]
    pub activity_trace: Option<Vec<u8>>,
    /// AXMONE КТ1: строки реестра Сутры (формат v2). Без них номера после загрузки
    /// выдавались бы заново и сталкивались бы с восстановленными токенами.
    #[serde(default)]
    pub sutra_rows: Vec<axiom_runtime::SutraRow>,
    /// AXMONE, приёмная (формат v3): сущности до сна, по порядку номеров.
    #[serde(default)]
    pub receiving: Vec<Token>,
    /// Состав новичков приёмной: номер узла → номера частей.
    #[serde(default)]
    pub receiving_parts: Vec<(u32, Vec<u32>)>,
    /// Пометки новичков для сна: (номер, узнан раз, «безопасность»).
    #[serde(default)]
    pub receiving_marks: Vec<(u32, u32, bool)>,
}

/// Состояние движка в формате v2 (до приёмной). Читается и переводится в v3:
/// `StoredEngineState::from_v2`.
#[derive(Debug, Serialize, Deserialize)]
pub struct StoredEngineStateV2 {
    pub tick_count: u64,
    pub com_next_id: u64,
    pub domains: Vec<StoredDomain>,
    pub traces: Vec<StoredTrace>,
    pub tension: Vec<StoredTensionTrace>,
    #[serde(default)]
    pub trust_calibration: Vec<StoredTrustEntry>,
    #[serde(default)]
    pub octant_weights: Option<[f32; 8]>,
    #[serde(default)]
    pub activity_trace: Option<Vec<u8>>,
    #[serde(default)]
    pub sutra_rows: Vec<axiom_runtime::SutraRow>,
}

impl StoredEngineState {
    /// Перевод v2 → v3. В v2 приёмной не было: кадры ткача жили в опыте целым
    /// токеном. По правилу v3 сущность кадра, ещё не перенесённого в Сутру, живёт
    /// в приёмной, токен в опыте — взгляд. Поэтому приёмная собирается из кадров
    /// опыта (домен `уровень × 100 + 9`), номеров которых нет в Сутре (`уровень × 100`).
    pub fn from_v2(v2: StoredEngineStateV2) -> Self {
        use std::collections::BTreeSet;
        let in_sutra: BTreeSet<u32> = v2
            .domains
            .iter()
            .filter(|d| d.domain_id % 100 == 0)
            .flat_map(|d| d.tokens.iter().map(|t| t.sutra_id))
            .collect();
        let mut receiving: Vec<Token> = v2
            .domains
            .iter()
            .filter(|d| d.domain_id % 100 == 9)
            .flat_map(|d| d.tokens.iter().copied())
            .filter(|t| t.type_flags & axiom_core::TOKEN_FLAG_FRAME_ANCHOR != 0)
            .filter(|t| t.sutra_id != 0 && !in_sutra.contains(&t.sutra_id))
            .collect();
        receiving.sort_by_key(|t| t.sutra_id);
        receiving.dedup_by_key(|t| t.sutra_id);
        Self {
            tick_count: v2.tick_count,
            com_next_id: v2.com_next_id,
            domains: v2.domains,
            traces: v2.traces,
            tension: v2.tension,
            trust_calibration: v2.trust_calibration,
            octant_weights: v2.octant_weights,
            activity_trace: v2.activity_trace,
            sutra_rows: v2.sutra_rows,
            receiving,
            receiving_parts: Vec::new(),
            receiving_marks: Vec::new(),
        }
    }
}
