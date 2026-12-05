// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2024-2026 Chernov Denys
//
// Snapshot — сохранение и восстановление состояния Engine

use axiom_config::DomainConfig;
use crate::sutra_registry::SutraRow;
use axiom_core::{Connection, Token};
use std::collections::HashMap;

/// Слепок состояния одного домена
#[derive(Debug, Clone)]
pub struct DomainSnapshot {
    /// ID домена
    pub domain_id: u16,
    /// Конфигурация домена
    pub config: DomainConfig,
    /// Токены домена
    pub tokens: Vec<Token>,
    /// Связи домена
    pub connections: Vec<Connection>,
}

/// Полный слепок состояния Engine.
///
/// Frontier **не** включается — он восстанавливается из последних событий
/// (Causal Frontier V1, §14).
#[derive(Debug, Clone)]
pub struct EngineSnapshot {
    /// Состояния всех доменов
    pub domains: Vec<DomainSnapshot>,
    /// Следующий event_id глобального COM счётчика
    pub com_next_id: u64,
    /// Монотонный счётчик тиков на момент snapshot
    pub tick_count: u64,
    /// Event_id на момент создания snapshot
    pub created_at: u64,
    /// Строки реестра Сутры по порядку номеров (AXMONE КТ1). Без них восстановленный
    /// движок начал бы выдавать номера заново и столкнулся бы с собственными токенами.
    pub sutra_rows: Vec<SutraRow>,
    /// Сущности приёмной до сна, по порядку номеров (docs/specs/spec-receiving.md).
    pub receiving: Vec<Token>,
    /// Состав новичков приёмной: номер узла → номера частей.
    pub receiving_parts: Vec<(u32, Vec<u32>)>,
    /// Пометки новичков для сна: (номер, узнан раз, «безопасность»).
    pub receiving_marks: Vec<(u32, u32, bool)>,
}

impl EngineSnapshot {
    /// Создать пустой snapshot (для тестов и инициализации)
    pub fn empty() -> Self {
        Self {
            domains: Vec::new(),
            com_next_id: 1,
            tick_count: 0,
            created_at: 0,
            sutra_rows: Vec::new(),
            receiving: Vec::new(),
            receiving_parts: Vec::new(),
            receiving_marks: Vec::new(),
        }
    }

    /// Число доменов в snapshot
    pub fn domain_count(&self) -> usize {
        self.domains.len()
    }

    /// Суммарное число токенов по всем доменам
    pub fn total_token_count(&self) -> usize {
        self.domains.iter().map(|d| d.tokens.len()).sum()
    }

    /// Event_id момента snapshot — граница безопасного pruning.
    ///
    /// Следы с `last_used < snapshot_event_id` каузально устарели.
    pub fn snapshot_event_id(&self) -> u64 {
        self.created_at
    }

    /// Найти snapshot домена по ID
    pub fn find_domain(&self, domain_id: u16) -> Option<&DomainSnapshot> {
        self.domains.iter().find(|d| d.domain_id == domain_id)
    }

    /// Получить конфигурации доменов для восстановления
    pub fn domain_configs(&self) -> HashMap<u16, DomainConfig> {
        self.domains
            .iter()
            .map(|d| (d.domain_id, d.config))
            .collect()
    }
}
