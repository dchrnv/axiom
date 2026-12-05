// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2024-2026 Chernov Denys
//
// AXIOM: AshtiCore — архитектурная композиция из 11 доменов (Ashti_Core v2.0)
//
// Собирает все готовые компоненты в один работающий уровень:
//   SUTRA(0) → EXPERIENCE(9) ⇄ ASHTI(1-8) → MAYA(10)
//
// Связанные спецификации:
//   - docs/spec/Ashti_Core_v2_0.md (каноническая)
//   - docs/spec/Arbiter_V1_0.md

use crate::{CausalHorizon, Domain, DomainState};
use axiom_arbiter::{Arbiter, MembraneProfile, RoutingResult, COM};
use axiom_config::DomainConfig;
use axiom_core::{Event, Token};
use axiom_space::SpatialHashGrid;
use std::collections::HashMap;

/// Один фрактальный уровень Ashti_Core: 11 доменов + маршрутизатор.
///
/// Порядок доменов по structural_role:
/// - 0:  SUTRA      — единственный источник истины
/// - 1:  EXECUTION  — реализация решений
/// - 2:  SHADOW     — симуляция угроз и сценариев
/// - 3:  CODEX      — конституция, пассивный фильтр правил
/// - 4:  MAP        — статичная база фактов
/// - 5:  PROBE      — активное зондирование среды
/// - 6:  LOGIC      — чистое вычисление и дедукция
/// - 7:  DREAM      — фоновая оптимизация и обучение
/// - 8:  VOID       — сбор неопределённостей и аномалий
/// - 9:  EXPERIENCE — ассоциативная память, рефлексы
/// - 10: MAYA       — проекция результата, интерфейс выхода
pub struct AshtiCore {
    /// 11 Domain instances (физика поля каждого домена)
    domains: Vec<Domain>,
    /// 11 DomainState instances (токены и связи каждого домена)
    states: Vec<DomainState>,
    /// Arbiter — над-доменный маршрутизатор (dual-path routing)
    arbiter: Arbiter,
    /// Идентификатор фрактального уровня
    level_id: u16,
    /// Текущий пульс (для handle_heartbeat)
    pulse: u64,
    /// S6: Speculative Layer — предвычисленные гриды для reconcile_all
    speculative_grids: Vec<Option<SpatialHashGrid>>,
    /// S6: число успешных подмен грида (speculative hit)
    speculative_hits: u64,
    /// S6: число обычных перестроек (speculative miss)
    speculative_misses: u64,
}

impl AshtiCore {
    /// Создать новый уровень Ashti_Core.
    ///
    /// `level_id` определяет пространство domain_id: домены получают ID
    /// `level_id * 100 + role` (0..10), что исключает коллизии между уровнями.
    pub fn new(level_id: u16) -> Self {
        let base = level_id as u32 * 100;
        let sutra_id = base as u16;

        // Конфиги всех 11 доменов в порядке structural_role
        let role_configs: [(u8, DomainConfig); 11] = [
            (0, DomainConfig::factory_sutra(sutra_id)),
            (
                1,
                DomainConfig::factory_execution(base as u16 + 1, sutra_id),
            ),
            (2, DomainConfig::factory_shadow(base as u16 + 2, sutra_id)),
            (3, DomainConfig::factory_codex(base as u16 + 3, sutra_id)),
            (4, DomainConfig::factory_map(base as u16 + 4, sutra_id)),
            (5, DomainConfig::factory_probe(base as u16 + 5, sutra_id)),
            (6, DomainConfig::factory_logic(base as u16 + 6, sutra_id)),
            (7, DomainConfig::factory_dream(base as u16 + 7, sutra_id)),
            (8, DomainConfig::factory_void(base as u16 + 8, sutra_id)),
            (
                9,
                DomainConfig::factory_experience(base as u16 + 9, sutra_id),
            ),
            (10, DomainConfig::factory_maya(base as u16 + 10, sutra_id)),
        ];

        let mut domain_map: HashMap<u16, DomainConfig> = HashMap::with_capacity(11);
        let mut domains: Vec<Domain> = Vec::with_capacity(11);
        let mut states: Vec<DomainState> = Vec::with_capacity(11);

        for (_, config) in &role_configs {
            states.push(DomainState::new(config));
            domain_map.insert(config.domain_id, *config);
            domains.push(Domain::new(*config));
        }

        let mut arbiter = Arbiter::new(domain_map, COM::new());

        for (role, config) in &role_configs {
            let _ = arbiter.register_domain(*role, config.domain_id);
        }

        Self {
            domains,
            states,
            arbiter,
            level_id,
            pulse: 0,
            speculative_grids: vec![None; 11],
            speculative_hits: 0,
            speculative_misses: 0,
        }
    }

    /// Обработать входящий токен — полный dual-path цикл.
    ///
    /// Запускает маршрут SUTRA(0) → EXPERIENCE(9) → ASHTI(1-8) + optional reflex → MAYA(10).
    /// Возвращает `RoutingResult` с reflex, slow_path и consolidated.
    pub fn process(&mut self, token: Token) -> RoutingResult {
        self.arbiter.route_token(token, 0)
    }

    /// Параллельная обработка токена (Axiom Sentinel V1.0, Фаза 2).
    ///
    /// Идентична `process()`, но при наличии достаточного числа traces в Experience
    /// Phase 2 resonance search выполняется параллельно через `pool`.
    /// При `traces.len() < PARALLEL_THRESHOLD` — автоматический fallback на sequential.
    pub fn process_parallel(&mut self, token: Token, pool: &rayon::ThreadPool) -> RoutingResult {
        self.arbiter.route_token_parallel(token, 0, pool)
    }

    /// Routing с ограниченным набором ролей (S5 TickBudget layer priority).
    ///
    /// `max_role` = 3 → только EXECUTION/SHADOW/CODEX.
    pub fn process_parallel_limited(
        &mut self,
        token: Token,
        pool: &rayon::ThreadPool,
        max_role: u8,
    ) -> RoutingResult {
        self.arbiter.route_token_limited(token, Some(pool), max_role)
    }

    /// Применить обратную связь после завершения сравнения.
    ///
    /// Усиляет или ослабляет след в Experience в зависимости от совпадения
    /// рефлекса с результатом ASHTI.
    pub fn apply_feedback(&mut self, event_id: u64) -> Result<(), String> {
        self.arbiter.finalize_comparison(event_id)
    }

    /// Тик физики всех 11 доменов.
    ///
    /// Вызывает `on_event()`, `handle_heartbeat()` и `process_frontier()` для каждого домена.
    /// Возвращает все физические события, сгенерированные за этот тик.
    pub fn tick(&mut self) -> Vec<Event> {
        use rayon::prelude::*;

        self.pulse += 1;

        // Phase 1 (sequential): heartbeat mutations — on_event + handle_heartbeat per domain.
        // These modify internal heartbeat/frontier state and must run sequentially.
        let pulses: Vec<Option<u64>> = self.domains.iter_mut()
            .map(|d| d.on_event().map(|p| { d.handle_heartbeat(p); p }))
            .collect();

        // Phase 2 (parallel): process_frontier — reads tokens/connections, writes only to
        // each domain's own frontier. Domains are independent so all 11 run concurrently.
        let states = &self.states;
        let all_events: Vec<Event> = self.domains
            .par_iter_mut()
            .zip(pulses.par_iter())
            .zip(states.par_iter())
            .filter_map(|((domain, pulse_opt), state)| {
                pulse_opt.map(|pulse| {
                    let mut gen = crate::physics::EventGenerator::new();
                    gen.set_pulse_id(pulse);
                    domain.process_frontier(&state.tokens, &state.connections, &mut gen)
                })
            })
            .flatten()
            .collect();

        all_events
    }

    /// Все 11 доменов зарегистрированы и Arbiter готов к маршрутизации.
    pub fn is_ready(&self) -> bool {
        self.arbiter.is_ready()
    }

    /// Идентификатор фрактального уровня.
    pub fn level_id(&self) -> u16 {
        self.level_id
    }

    /// Иммутабельный доступ к модулю Experience (для диагностики).
    pub fn experience(&self) -> &axiom_arbiter::ExperienceModule {
        self.arbiter.experience()
    }

    /// Mutable доступ к модулю Experience для прямого управления следами.
    pub fn experience_mut(&mut self) -> &mut axiom_arbiter::ExperienceModule {
        self.arbiter.experience_mut()
    }

    // ──────────────────────────────────────────────────────────────
    // S6: Speculative Layer
    // ──────────────────────────────────────────────────────────────

    /// S6: Предвычислить spatial grid для доменов, которым скоро нужен rebuild.
    ///
    /// Клонирует позиции токенов и параллельно перестраивает грид через `pool`.
    /// Результаты хранятся до ближайшего `reconcile_all()`, где используются
    /// вместо синхронного rebuild (~9 µs swap vs ~40 µs полный rebuild).
    pub fn prepare_speculative_grids(&mut self, pool: &rayon::ThreadPool) {
        use rayon::prelude::*;

        let work: Vec<(usize, usize, Vec<(i16, i16, i16)>)> = (0..11)
            .filter(|&i| self.domains[i].should_rebuild_spatial_grid())
            .map(|i| {
                let n = self.domains[i].active_tokens;
                let positions: Vec<(i16, i16, i16)> = self.states[i]
                    .tokens
                    .iter()
                    .take(n)
                    .map(|t| (t.position[0], t.position[1], t.position[2]))
                    .collect();
                (i, n, positions)
            })
            .collect();

        if work.is_empty() {
            return;
        }

        let results: Vec<(usize, SpatialHashGrid)> = pool.install(|| {
            work.into_par_iter()
                .map(|(i, n, positions)| {
                    let mut grid = SpatialHashGrid::new();
                    grid.rebuild(n, |idx| {
                        positions.get(idx).copied().unwrap_or((0, 0, 0))
                    });
                    (i, grid)
                })
                .collect()
        });

        for (i, grid) in results {
            self.speculative_grids[i] = Some(grid);
        }
    }

    /// S6: Статистика (hits, misses) — число раз, когда speculative grid был использован
    /// vs. когда пришлось делать синхронный rebuild.
    pub fn speculative_stats(&self) -> (u64, u64) {
        (self.speculative_hits, self.speculative_misses)
    }

    /// Доступ к Domain (физика поля) по его позиции (0–10).
    pub fn domain(&self, index: usize) -> Option<&Domain> {
        self.domains.get(index)
    }

    /// Mutable доступ к Domain по его позиции (0–10).
    pub fn domain_mut(&mut self, index: usize) -> Option<&mut Domain> {
        self.domains.get_mut(index)
    }

    /// Доступ к состоянию домена по его позиции (0–10).
    pub fn state(&self, index: usize) -> Option<&DomainState> {
        self.states.get(index)
    }

    /// Mutable доступ к состоянию домена по его позиции (0–10).
    pub fn state_mut(&mut self, index: usize) -> Option<&mut DomainState> {
        self.states.get_mut(index)
    }

    /// domain_id домена по его позиции (0–10).
    ///
    /// Формула: `level_id * 100 + index`.
    pub fn domain_id_at(&self, index: usize) -> Option<u16> {
        if index > 10 {
            return None;
        }
        Some((self.level_id as u32 * 100 + index as u32) as u16)
    }

    /// Найти позицию домена по domain_id.
    /// Новые пределы домена: токены и связи (состояние и конфиг домена). Меньше
    /// занятого не ставится. Возвращает поставленные пределы.
    pub fn set_capacity(&mut self, domain_id: u16, tokens: usize, connections: usize) -> Option<(usize, usize)> {
        let i = self.index_of(domain_id)?;
        let st = &mut self.states[i];
        st.set_capacity(tokens, connections);
        let (t, c) = (st.token_capacity(), st.connection_capacity());
        let cfg = &mut self.domains[i].config;
        cfg.token_capacity = t.min(u32::MAX as usize) as u32;
        cfg.connection_capacity = c.min(u32::MAX as usize) as u32;
        Some((t, c))
    }

    pub fn index_of(&self, domain_id: u16) -> Option<usize> {
        let base = self.level_id as u32 * 100;
        let id = domain_id as u32;
        if id < base || id > base + 10 {
            return None;
        }
        Some((id - base) as usize)
    }

    /// Число токенов в домене с заданным domain_id.
    pub fn token_count(&self, domain_id: u16) -> usize {
        self.index_of(domain_id)
            .and_then(|i| self.states.get(i))
            .map_or(0, |s| s.token_count())
    }

    /// Впрыснуть токен в домен по domain_id.
    ///
    /// Добавляет токен в DomainState и синхронизирует счётчик active_tokens домена,
    /// чтобы следующий тик heartbeat учитывал реальное число токенов.
    pub fn inject_token(
        &mut self,
        domain_id: u16,
        token: axiom_core::Token,
    ) -> Result<usize, crate::CapacityExceeded> {
        let idx = self.index_of(domain_id).ok_or(crate::CapacityExceeded)?;
        let result = self.states[idx].add_token(token)?;
        self.domains[idx].active_tokens = self.states[idx].token_count();
        Ok(result)
    }

    /// Добавить токен по индексу во frontier домена (CR-TD-01).
    ///
    /// Вызывается после `inject_token` для E1-fix токенов чтобы они попадали
    /// в frontier и переходили в STATE_SLEEPING через check_decay.
    /// Игнорирует невалидные domain_id.
    pub fn push_to_frontier(&mut self, domain_id: u16, token_idx: usize) {
        if let Some(i) = self.index_of(domain_id) {
            self.domains[i].frontier.push_token(token_idx as u32);
        }
    }

    /// Перевести самый старый ACTIVE (valence!=0, не LOCKED) токен домена в STATE_SLEEPING.
    ///
    /// Используется E1-fix при переполнении MAYA: E1-fix токены имеют valence=1 и
    /// не попадают в frontier (поэтому никогда не засыпают через check_decay).
    /// Принудительный перевод в SLEEPING освобождает слот для нового токена.
    pub fn sleep_oldest_active_token(&mut self, domain_id: u16) {
        use axiom_core::{STATE_ACTIVE, STATE_LOCKED, STATE_SLEEPING};
        let idx = match self.index_of(domain_id) {
            Some(i) => i,
            None => return,
        };
        let oldest = self.states[idx]
            .tokens
            .iter_mut()
            .filter(|t| t.state == STATE_ACTIVE && t.state != STATE_LOCKED && t.valence != 0)
            .min_by_key(|t| t.last_event_id);
        if let Some(t) = oldest {
            t.state = STATE_SLEEPING;
            t.valence = 0;
        }
    }

    /// Добавить Connection в указанный домен.
    ///
    /// Используется Over-Domain компонентами (FrameWeaver) для кристаллизации
    /// реляционных структур. Аналог inject_token для связей.
    pub fn inject_connection(
        &mut self,
        domain_id: u16,
        conn: axiom_core::Connection,
    ) -> Result<usize, crate::CapacityExceeded> {
        let idx = self.index_of(domain_id).ok_or(crate::CapacityExceeded)?;
        let result = self.states[idx].add_connection(conn)?;
        self.domains[idx].active_connections = self.states[idx].connection_count();
        Ok(result)
    }

    /// Найти токен по sutra_id в указанном домене. Возвращает копию токена если найден.
    pub fn find_token_by_sutra_id(&self, domain_id: u16, sutra_id: u32) -> Option<Token> {
        let idx = self.index_of(domain_id)?;
        let st = &self.states[idx];
        st.find_index(sutra_id).map(|i| st.tokens[i])
    }

    /// Обновить mass и temperature токена по sutra_id в указанном домене.
    ///
    /// Используется ReinforceFrame: повышает активность существующего Frame-анкера.
    pub fn reinforce_token(
        &mut self,
        domain_id: u16,
        sutra_id: u32,
        delta_mass: u8,
        delta_temperature: u8,
    ) -> bool {
        let idx = match self.index_of(domain_id) {
            Some(i) => i,
            None => return false,
        };
        for token in &mut self.states[idx].tokens {
            if token.sutra_id == sutra_id {
                token.mass = token.mass.saturating_add(delta_mass);
                token.temperature = token.temperature.saturating_add(delta_temperature);
                return true;
            }
        }
        false
    }

    /// Доступ к REFLECTOR — статистика рефлексов для адаптации порогов.
    pub fn reflector(&self) -> &axiom_arbiter::Reflector {
        &self.arbiter.reflector
    }

    /// Загрузить мембранные профили из GENOME (Domain_Membrane_Profiles_V1_0).
    ///
    /// Вызывается из `AxiomEngine::try_new` после создания AshtiCore.
    pub fn apply_membrane_profiles(
        &mut self,
        profiles: std::collections::HashMap<u16, MembraneProfile>,
        blend_factor: f32,
    ) {
        self.arbiter.configure_membranes(profiles, blend_factor);
    }

    /// Mutable доступ к HashMap конфигураций доменов в Arbiter.
    ///
    /// Используется Guardian для адаптации порогов без раскрытия всего Arbiter.
    pub fn arbiter_domain_configs_mut(
        &mut self,
    ) -> &mut std::collections::HashMap<u16, axiom_config::DomainConfig> {
        self.arbiter.domain_configs_mut()
    }

    // ──────────────────────────────────────────────────────────────
    // Этап 7 Шаг 4: Обмен скиллами
    // ──────────────────────────────────────────────────────────────

    /// Экспортировать все кристаллизованные навыки.
    pub fn export_skills(&self) -> Vec<axiom_arbiter::Skill> {
        self.arbiter.skillset.export()
    }

    /// Число кристаллизованных навыков.
    pub fn skills_count(&self) -> usize {
        self.arbiter.skillset.skill_count()
    }

    /// Импортировать пакет навыков из другого экземпляра.
    ///
    /// Возвращает число фактически импортированных (без дублей).
    pub fn import_skills(&mut self, skills: &[axiom_arbiter::Skill]) -> usize {
        self.arbiter.skillset.import_batch(skills)
    }

    /// Импортировать навык с явным weight factor (для knowledge exchange).
    ///
    /// Возвращает true если навык был добавлен (не дубликат).
    pub fn import_skill_exchange(
        &mut self,
        skill: axiom_arbiter::Skill,
        weight_factor: f32,
    ) -> bool {
        self.arbiter
            .skillset
            .import_skill_exchange(skill, weight_factor)
    }

    /// Применить пороги EXPERIENCE-домена к модулю Experience.
    ///
    /// Вызывать после обновления конфигов через `arbiter_domain_configs_mut`.
    pub fn apply_experience_thresholds(&mut self) {
        self.arbiter.apply_experience_thresholds();
    }

    // ──────────────────────────────────────────────────────────────
    // Этап 7: Causal Horizon
    // ──────────────────────────────────────────────────────────────

    /// Вычислить текущий причинный горизонт — min(token.last_event_id).
    pub fn compute_horizon(&self) -> u64 {
        let state_refs: Vec<&DomainState> = self.states.iter().collect();
        CausalHorizon::compute(&state_refs)
    }

    /// Архивировать следы Experience, каузально устаревшие за горизонтом.
    ///
    /// Возвращает число удалённых следов.
    pub fn run_horizon_gc(&mut self) -> usize {
        let horizon = self.compute_horizon();
        self.arbiter
            .experience_mut()
            .archive_behind_horizon(horizon)
    }

    /// Конфигурации всех доменов (domain_id, DomainConfig) — для snapshot.
    /// Получить конфиг домена по domain_id.
    pub fn config_of(&self, domain_id: u16) -> Option<axiom_config::DomainConfig> {
        let idx = self.index_of(domain_id)?;
        Some(self.domains[idx].config)
    }

    pub fn all_configs(&self) -> Vec<(u16, axiom_config::DomainConfig)> {
        (0..11)
            .filter_map(|i| {
                let id = self.domain_id_at(i)?;
                Some((id, self.domains[i].config))
            })
            .collect()
    }

    /// Состояния всех доменов (domain_id, tokens, connections) — для snapshot.
    pub fn all_states(&self) -> Vec<(u16, &DomainState)> {
        (0..11)
            .filter_map(|i| {
                let id = self.domain_id_at(i)?;
                Some((id, &self.states[i]))
            })
            .collect()
    }

    /// Статистика Causal Frontier по всем доменам.
    ///
    /// Возвращает `(domain_id, frontier_size, memory_usage_pct)`.
    pub fn frontier_stats(&self) -> Vec<(u16, usize, f32)> {
        (0..11)
            .filter_map(|i| {
                let id = self.domain_id_at(i)?;
                let size = self.domains[i].frontier.size();
                let mem = self.domains[i].frontier_memory_usage();
                Some((id, size, mem))
            })
            .collect()
    }

    // ──────────────────────────────────────────────────────────────
    // Этап 12: Фрактальные цепочки
    // ──────────────────────────────────────────────────────────────

    /// Забрать токен из MAYA(10) — выход фрактального уровня.
    ///
    /// Снимает последний токен из домена MAYA и синхронизирует счётчик.
    /// Возвращает `None` если MAYA пуста.
    pub fn take_maya_output(&mut self) -> Option<Token> {
        let maya_idx = 10;
        let token = self.states[maya_idx].tokens.pop()?;
        self.domains[maya_idx].active_tokens = self.states[maya_idx].token_count();
        Some(token)
    }

    /// Впрыснуть токен в SUTRA(0) — вход фрактального уровня.
    ///
    /// Эквивалентно `inject_token(level_id * 100, token)`.
    pub fn set_sutra_input(&mut self, token: Token) -> Result<usize, crate::CapacityExceeded> {
        let sutra_id = (self.level_id as u32 * 100) as u16;
        self.inject_token(sutra_id, token)
    }

    /// Обработать пульс Heartbeat в Arbiter (Cognitive Depth — tension traces).
    ///
    /// Охлаждает следы напряжения, возвращает список внутренних импульсов
    /// готовых к обработке. `enable_internal_drive = false` — система реактивна.
    pub fn arbiter_heartbeat_pulse(
        &mut self,
        pulse_number: u64,
        enable_internal_drive: bool,
    ) -> Vec<axiom_core::Token> {
        self.arbiter
            .on_heartbeat_pulse(pulse_number, enable_internal_drive)
    }

    /// Сгенерировать goal-импульсы (Cognitive Depth — цели из CODEX).
    pub fn generate_goal_impulses(
        &self,
        pulse_number: u64,
        check_interval: u64,
    ) -> Vec<axiom_arbiter::InternalImpulse> {
        self.arbiter
            .generate_goal_impulses(pulse_number, check_interval)
    }

    /// Согласование семантического пространства всех 11 доменов.
    ///
    /// Выполняет три задачи для каждого домена:
    /// 1. **Spatial grid rebuild** — перестраивает пространственный индекс если
    ///    `events_since_rebuild >= rebuild_frequency` (DomainConfig).
    /// 2. **Prune orphaned connections** — удаляет связи, у конца которых нет
    ///    сущности на уровне: ни токена в одном из доменов уровня, ни номера из
    ///    `extra_live` (приёмная). Связь между доменами — не сирота: связи ролей
    ///    кадра лежат в опыте, а участники — в Сутре, приёмной и взглядах Майи.
    /// 3. **Fix domain_id** — исправляет `token.domain_id` если токен оказался
    ///    в домене с другим ID (инвариант принадлежности).
    ///
    /// Возвращает число удалённых осиротевших связей по всем доменам.
    pub fn reconcile_all(&mut self) -> usize {
        self.reconcile_all_with(&std::collections::HashSet::new())
    }

    /// `reconcile_all`, где живыми считаются ещё и номера `extra_live`
    /// (сущности вне доменов — приёмная).
    pub fn reconcile_all_with(&mut self, extra_live: &std::collections::HashSet<u32>) -> usize {
        let mut pruned_total = 0;
        let mut live: std::collections::HashSet<u32> = extra_live.clone();
        for state in &self.states {
            live.extend(state.tokens.iter().map(|t| t.sutra_id));
        }

        for i in 0..11 {
            let domain_id = self.domains[i].config.domain_id;

            // 1. Spatial grid rebuild
            if self.domains[i].should_rebuild_spatial_grid() {
                if let Some(speculative) = self.speculative_grids[i].take() {
                    self.domains[i].spatial_grid = speculative;
                    self.domains[i].events_since_rebuild = 0;
                    self.speculative_hits += 1;
                } else {
                    let tokens = self.states[i].tokens.clone();
                    self.domains[i].rebuild_spatial_grid(&tokens);
                    self.speculative_misses += 1;
                }
            }

            // 2. Удалить осиротевшие связи (конец без сущности на уровне)
            let before = self.states[i].connections.len();
            self.states[i]
                .connections
                .retain(|c| live.contains(&c.source_id) && live.contains(&c.target_id));
            pruned_total += before - self.states[i].connections.len();

            // 3. Исправить domain_id токенов
            for token in &mut self.states[i].tokens {
                if token.domain_id != domain_id {
                    token.domain_id = domain_id;
                }
            }
        }

        pruned_total
    }

    /// Отпустить токены домена без внимания вместе с их связями: уснувшие
    /// (STATE_SLEEPING) и те, чьё последнее событие раньше `before_event`.
    /// Запертые (STATE_LOCKED) остаются всегда. Возвращает число отпущенных.
    /// Очистка Майи раз в N тиков (docs/specs/spec-one-token.md, шаг 6).
    pub fn release_unattended(&mut self, domain_id: u16, before_event: u64) -> usize {
        use axiom_core::{STATE_LOCKED, STATE_SLEEPING};
        let i = match self.index_of(domain_id) {
            Some(i) => i,
            None => return 0,
        };
        let goes = |t: &axiom_core::Token| {
            t.state != STATE_LOCKED && (t.state == STATE_SLEEPING || t.last_event_id < before_event)
        };
        let gone: std::collections::HashSet<u32> = self.states[i]
            .tokens
            .iter()
            .filter(|t| goes(t))
            .map(|t| t.sutra_id)
            .collect();
        if gone.is_empty() {
            return 0;
        }
        let before = self.states[i].tokens.len();
        self.states[i].tokens.retain(|t| !goes(t));
        self.states[i].drop_index();
        let removed = before - self.states[i].tokens.len();
        self.states[i]
            .connections
            .retain(|c| !gone.contains(&c.source_id) && !gone.contains(&c.target_id));
        self.domains[i].active_tokens = self.states[i].token_count();
        removed
    }

    /// Убрать взгляды номера из всех доменов уровня, кроме Сутры, вместе с их
    /// связями: сущность отпущена сном (AXMONE, `spec-receiving.md`). Возвращает
    /// число убранных токенов.
    pub fn remove_views(&mut self, sutra_id: u32) -> usize {
        let sutra_domain = self.level_id * 100;
        let mut removed = 0;
        for i in 0..self.states.len() {
            if self.domain_id_at(i) == Some(sutra_domain) {
                continue;
            }
            let before = self.states[i].tokens.len();
            self.states[i].tokens.retain(|t| t.sutra_id != sutra_id);
            let gone = before - self.states[i].tokens.len();
            if gone > 0 {
                self.states[i].drop_index();
            }
            if gone > 0 {
                self.states[i]
                    .connections
                    .retain(|c| c.source_id != sutra_id && c.target_id != sutra_id);
                self.domains[i].active_tokens = self.states[i].token_count();
                self.domains[i].active_connections = self.states[i].connection_count();
                removed += gone;
            }
        }
        removed
    }

    /// Внимание к токену номера в домене: новое последнее событие; уснувший —
    /// просыпается (STATE_ACTIVE, valence 1). Возвращает индекс, если токен спал
    /// (для frontier); `None` — токена нет или он не спал.
    pub fn touch_token(&mut self, domain_id: u16, sutra_id: u32, event_id: u64) -> Option<usize> {
        use axiom_core::{STATE_ACTIVE, STATE_LOCKED, STATE_SLEEPING};
        let i = self.index_of(domain_id)?;
        let idx = self.states[i].find_index(sutra_id)?;
        let t = &mut self.states[i].tokens[idx];
        if t.state == STATE_LOCKED {
            return None;
        }
        t.last_event_id = event_id;
        if t.state != STATE_SLEEPING {
            return None;
        }
        t.state = STATE_ACTIVE;
        t.valence = 1;
        Some(idx)
    }

    /// Перевести токен с данным sutra_id в STATE_SLEEPING, valence=0.
    /// Вызывается при обработке TokenDecayed события.
    /// Ищет токен во всех 11 доменах. Возвращает копию токена если нашёл
    /// (для eviction hook — сохранения в Experience).
    pub fn mark_token_sleeping(&mut self, sutra_id: u32) -> Option<axiom_core::Token> {
        for i in 0..self.states.len() {
            if self.states[i].mark_sleeping(sutra_id) {
                let token = self.states[i].tokens.iter()
                    .find(|t| t.sutra_id == sutra_id)
                    .copied();
                self.domains[i].active_tokens = self.states[i].token_count();
                return token;
            }
        }
        None
    }
}
