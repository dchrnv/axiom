// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2024-2026 Chernov Denys
//
// Domain V1.4: DomainState — предвыделённые буферы токенов и связей

use axiom_config::DomainConfig;
use axiom_core::{Connection, Token, STATE_LOCKED, STATE_SLEEPING};
use std::collections::HashMap;

/// Ошибка превышения ёмкости домена.
#[derive(Debug, PartialEq)]
pub struct CapacityExceeded;

/// Рантаймовое состояние домена: предвыделённые буферы токенов и связей.
pub struct DomainState {
    pub tokens: Vec<Token>,
    pub connections: Vec<Connection>,
    /// Scratch-буфер для find_neighbors — pre-allocated, zero-alloc в hot path.
    pub neighbor_buffer: Vec<u32>,
    token_capacity: usize,
    connection_capacity: usize,
    /// Номер → индекс первого токена с этим номером. Ведётся `add_token`; удаление
    /// сбрасывает индекс (`drop_index`), `reindex` собирает заново. Верен, пока
    /// `indexed == tokens.len()`; иначе (удаление, токены добавлены в обход
    /// `add_token`) поиск идёт перебором.
    index: HashMap<u32, usize>,
    indexed: usize,
}

/// Больше этого заранее не резервируется: большая ёмкость (Сутра от бюджета
/// памяти) — предел, а не выделение; буфер растёт по мере заполнения.
pub const PREALLOC_LIMIT: usize = 100_000;

impl DomainState {
    pub fn new(config: &DomainConfig) -> Self {
        let token_cap = config.token_capacity as usize;
        let conn_cap = config.connection_capacity as usize;
        Self {
            tokens: Vec::with_capacity(token_cap.min(PREALLOC_LIMIT)),
            connections: Vec::with_capacity(conn_cap.min(PREALLOC_LIMIT)),
            neighbor_buffer: Vec::with_capacity(64),
            token_capacity: token_cap,
            connection_capacity: conn_cap,
            index: HashMap::new(),
            indexed: 0,
        }
    }

    /// Добавить токен. Если домен заполнен — сначала вытесняет спящие (STATE_SLEEPING) токены.
    /// Возвращает индекс или `CapacityExceeded` если нет ни места, ни спящих.
    pub fn add_token(&mut self, token: Token) -> Result<usize, CapacityExceeded> {
        if self.tokens.len() >= self.token_capacity {
            // Освобождаем место вытесняя спящие токены (они уже «умерли» функционально)
            self.evict_sleeping(1);
        }
        if self.tokens.len() >= self.token_capacity {
            return Err(CapacityExceeded);
        }
        let idx = self.tokens.len();
        let synced = self.indexed == idx;
        self.tokens.push(token);
        if synced {
            self.index.entry(token.sutra_id).or_insert(idx);
            self.indexed = idx + 1;
        }
        Ok(idx)
    }

    /// Индекс первого токена с номером. По индексу, если он верен; иначе перебором.
    pub fn find_index(&self, sutra_id: u32) -> Option<usize> {
        if self.indexed == self.tokens.len() {
            return self.index.get(&sutra_id).copied().filter(|&i| self.tokens[i].sutra_id == sutra_id);
        }
        self.tokens.iter().position(|t| t.sutra_id == sutra_id)
    }

    /// Индекс больше не верен (токены удалены): поиск перебором до `reindex`.
    /// Пересборка — O(n); в домене, который вытесняет на каждом входе (Майя),
    /// она стоила бы дороже перебора.
    pub fn drop_index(&mut self) {
        self.index.clear();
        self.indexed = usize::MAX;
    }

    /// Пересобрать индекс номеров.
    pub fn reindex(&mut self) {
        self.index.clear();
        for (i, t) in self.tokens.iter().enumerate() {
            self.index.entry(t.sutra_id).or_insert(i);
        }
        self.indexed = self.tokens.len();
    }

    /// Добавить связь. Возвращает её индекс или `CapacityExceeded`.
    pub fn add_connection(&mut self, conn: Connection) -> Result<usize, CapacityExceeded> {
        if self.connections.len() >= self.connection_capacity {
            return Err(CapacityExceeded);
        }
        let idx = self.connections.len();
        self.connections.push(conn);
        Ok(idx)
    }

    pub fn token_count(&self) -> usize { self.tokens.len() }
    pub fn token_capacity(&self) -> usize { self.token_capacity }
    pub fn connection_capacity(&self) -> usize { self.connection_capacity }

    /// Новые пределы токенов и связей. Меньше занятого не ставится.
    pub fn set_capacity(&mut self, tokens: usize, connections: usize) {
        self.token_capacity = tokens.max(self.tokens.len());
        self.connection_capacity = connections.max(self.connections.len());
    }
    pub fn connection_count(&self) -> usize { self.connections.len() }

    /// Перевести токен в STATE_SLEEPING и обнулить valence.
    /// Токен остаётся физически — просто становится инертным.
    /// STATE_LOCKED токены (якоря) не затрагиваются.
    pub fn mark_sleeping(&mut self, sutra_id: u32) -> bool {
        match self.find_index(sutra_id) {
            Some(i) if self.tokens[i].state != STATE_LOCKED => {
                self.tokens[i].state = STATE_SLEEPING;
                self.tokens[i].valence = 0;
                true
            }
            _ => false,
        }
    }

    /// Вытеснить до `n` спящих (STATE_SLEEPING) токенов для освобождения слотов.
    /// Это единственный легальный способ удалить токены — только «мёртвые».
    pub fn evict_sleeping(&mut self, n: usize) -> usize {
        let mut removed = 0;
        self.tokens.retain(|t| {
            if removed < n && t.state == STATE_SLEEPING {
                removed += 1;
                false
            } else {
                true
            }
        });
        if removed > 0 {
            self.drop_index();
        }
        removed
    }

    /// True если sutra_id упоминается в любой связи домена.
    pub fn is_connection_referenced(&self, sutra_id: u32) -> bool {
        self.connections
            .iter()
            .any(|c| c.source_id == sutra_id || c.target_id == sutra_id)
    }
}

#[cfg(test)]
mod index_tests {
    use super::*;

    fn tok(id: u32) -> Token {
        Token::new(id, 100, [0, 0, 0], 0)
    }

    #[test]
    fn find_index_agrees_with_search_after_add_evict_and_direct_push() {
        let mut cfg = DomainConfig::factory_sutra(100);
        cfg.token_capacity = 4;
        let mut st = DomainState::new(&cfg);
        let scan = |st: &DomainState, id: u32| st.tokens.iter().position(|t| t.sutra_id == id);
        for id in [10, 11, 12, 13] {
            st.add_token(tok(id)).unwrap();
        }
        for id in [10, 11, 12, 13, 99] {
            assert_eq!(st.find_index(id), scan(&st, id));
        }
        // Полный домен: вытеснение спящего сдвигает индексы.
        st.mark_sleeping(11);
        st.add_token(tok(14)).unwrap();
        for id in [10, 11, 12, 13, 14] {
            assert_eq!(st.find_index(id), scan(&st, id), "после вытеснения, номер {id}");
        }
        st.reindex();
        st.tokens.push(tok(15)); // в обход add_token
        for id in [10, 12, 15, 99] {
            assert_eq!(st.find_index(id), scan(&st, id), "после прямой записи, номер {id}");
        }
    }

    #[test]
    fn big_capacity_is_a_limit_not_an_allocation() {
        let mut cfg = DomainConfig::factory_sutra(100);
        cfg.token_capacity = 50_000_000;
        cfg.connection_capacity = 100_000_000;
        let mut st = DomainState::new(&cfg);
        assert!(st.tokens.capacity() <= PREALLOC_LIMIT && st.connections.capacity() <= PREALLOC_LIMIT);
        assert_eq!(st.token_capacity(), 50_000_000);
        st.add_token(tok(1)).unwrap();
        st.set_capacity(0, 0);
        assert_eq!(st.token_capacity(), 1, "меньше занятого не ставится");
    }
}
