// Copyright (C) 2024-2026 Chernov Denys
//
// UCL V2.0 - Unified Command Language (Zero-Allocation FFI Frame)
// 64 байта, repr(C, align(64))

/// Статус выполнения команды
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CommandStatus {
    Success = 0,
    PhysicsViolation = 1,
    TargetNotFound = 2,
    InvalidPayload = 3,
    AccessDenied = 4,
    SystemError = 5,
    Timeout = 6,
    UnknownOpcode = 7,
}

/// Коды операций (OpCodes)
#[repr(u16)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum OpCode {
    // --- Генезис и Пространство (1000+) ---
    SpawnDomain = 1000,    // Рождение домена
    CollapseDomain = 1001, // Уничтожение домена
    LockMembrane = 1002,   // Изменение мембраны
    ReshapeDomain = 1003,  // Изменение формы домена

    // --- Токены и Кинематика (2000+) ---
    InjectToken = 2000,     // Вброс нового смысла
    ApplyForce = 2001,      // Векторный толчок токена
    AnnihilateToken = 2002, // Уничтожение токена
    BondTokens = 2003,      // Связать токены
    SplitToken = 2004,      // Разделить токен
    InjectNode = 2005,      // Узел энкодера через приёмную (docs/specs/spec-port.md, §5)

    // --- Хронодинамика и Система (3000+) ---
    TickForward = 3000,       // Шаг симуляции
    ChangeTemperature = 3001, // Изменение термодинамики
    ApplyGravity = 3002,      // Изменение гравитации
    PhaseTransition = 3003,   // Фазовый переход

    // --- Dual-Path Processing (4000+) ---
    ProcessTokenDualPath = 4000, // Обработка токена через Arbiter (reflex + ASHTI)
    FinalizeComparison = 4001,   // Финализация сравнения и обучение
    UnfoldFrame = 4002,          // Развернуть Frame из EXPERIENCE в целевой домен
    ReinforceFrame = 4003,       // Усилить существующий Frame-анкер по lineage_hash

    // --- Семантическая оценка (5000+) ---
    ProposeAxialAdjustment = 5000,  // AxialEvaluator: предложить скорректировать позицию токена

    // --- ContextRecognizer (5100+) ---
    RefreshPrimitiveScan = 5100,       // Принудительное сканирование на уровне примитивов
    QueryDepthDistribution = 5101,     // Запрос распределения глубин по октанту (Workstation)
    ResetDepthForFrame = 5102,         // Сбросить SutraDepth для Frame (debug, GUARDIAN)

    // --- NeuralAdvisor (5200+) ---
    NotifyEmergentCandidate = 5200,  // NeuralAdvisor → Workstation: Frame-кандидат в примитивы
    ApproveEmergentCandidate = 5201, // chrnv → NeuralAdvisor: одобрить кандидата

    // --- SubsystemDiscovery / H1+H2 (5300+) ---
    NotifySubsystemCandidate = 5300,  // DreamPhase → Workstation: кластер → кандидат в подсистемы
    ApproveSubsystemCandidate = 5301, // chrnv → Engine: повысить кандидата до Candidate

    // --- Администрирование (9000+) ---
    CoreShutdown = 9000, // Остановка реактора
    CoreReset = 9001,    // Сброс состояния
    BackupState = 9002,  // Резервное копирование
    RestoreState = 9003, // Восстановление состояния
}

/// Флаги команд
pub mod flags {
    pub const SYNC: u8 = 0x01; // Синхронное выполнение
    pub const FORCE: u8 = 0x02; // Принудительное выполнение
    pub const BYPASS_MEMBRANE: u8 = 0x04; // Обойти мембрану
    pub const NO_EVENTS: u8 = 0x08; // Не генерировать события
    pub const CRITICAL: u8 = 0x10; // Критический приоритет
    pub const FRAME_ANCHOR: u8 = 0x20; // InjectToken использует InjectFrameAnchorPayload
}

/// Основная структура команды - 64 байта
#[repr(C, align(64))]
#[derive(Debug, Clone, Copy)]
pub struct UclCommand {
    // --- ПОЛЕЗНАЯ НАГРУЗКА (PAYLOAD) [48 байт] ---
    pub payload: [u8; 48], // 48b | Raw данные для разных команд

    // --- ЗАГОЛОВОК [16 байт] ---
    pub command_id: u64, // 8b | Уникальный ID транзакции (COM)
    pub target_id: u32,  // 4b | Цель (Domain ID или Token ID)
    pub opcode: u16,     // 2b | Тип команды (OpCode)
    pub priority: u8,    // 1b | 0 (Low) - 255 (Critical)
    pub flags: u8,       // 1b | Битовая маска (Sync, Force, Bypass_Membrane)
}

/// Ответ ядра - 32 байта
#[repr(C, align(32))]
#[derive(Debug, Clone, Copy)]
pub struct UclResult {
    pub command_id: u64,        // 8b | Ссылка на исходную команду
    pub execution_time_us: u32, // 4b | Время выполнения в микросекундах
    pub consumed_energy: f32,   // 4b | Затраченная энергия Домена на операцию
    pub error_code: u16,        // 2b | Детальный код аномалии
    pub events_generated: u16,  // 2b | Кол-во порожденных событий в шине COM
    pub status: u8,             // 1b | Статус выполнения
    pub reserved: [u8; 7],      // 7b | Добивка до 32 байт
}

/// Payload для SpawnDomain
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct SpawnDomainPayload {
    pub parent_domain_id: u16, // 2b | Родительский домен
    pub factory_preset: u8,    // 1b | 0=Void, 1=Sutra, 6=Logic, 7=Dream, 10=Maya
    pub structural_role: u8,   // 1b | Для валидации
    pub initial_energy: f32,   // 4b | Начальная энергия
    pub seed: u32,             // 4b | Сид генерации для детерминизма
    pub reserved: [u8; 36],    // 36b | Резерв
}

/// Payload для ApplyForce
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct ApplyForcePayload {
    pub force_vector: [f32; 3], // 12b | Направление X, Y, Z
    pub magnitude: f32,         // 4b  | Сила импульса
    pub duration_ticks: u32,    // 4b  | Как долго действует сила
    pub target_token_id: u32,   // 4b  | ID целевого токена
    pub force_type: u8,         // 1b  | Тип силы (гравитация, электромагнитная)
    pub reserved: [u8; 23],     // 23b | Резерв
}

/// Payload для InjectToken
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct InjectTokenPayload {
    pub target_domain_id: u16, // 2b | Целевой домен
    pub token_type: u8,        // 1b | Тип токена
    pub mass: f32,             // 4b | Масса токена
    pub position: [f32; 3],    // 12b | Позиция X, Y, Z
    pub velocity: [f32; 3],    // 12b | Скорость X, Y, Z
    pub semantic_weight: f32,  // 4b | Семантический вес
    pub temperature: f32,      // 4b | Температура токена
    pub reserved: [u8; 6],     // 6b | Резерв
}

/// Payload для ChangeTemperature
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct ChangeTemperaturePayload {
    pub target_domain_id: u16,  // 2b | Целевой домен
    pub delta_temperature: f32, // 4b | Изменение температуры
    pub transfer_rate: f32,     // 4b | Скорость передачи тепла
    pub source_point: [f32; 3], // 12b | Точка источника тепла
    pub radius: f32,            // 4b | Радиус воздействия
    pub duration_ticks: u32,    // 4b | Длительность воздействия
    pub reserved: [u8; 14],     // 14b | Резерв
}

/// Payload для ProcessTokenDualPath (4000)
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct ProcessTokenPayload {
    pub token_id: u32,       // 4b | ID токена для обработки
    pub source_domain: u8,   // 1b | Домен-источник
    pub enable_learning: u8, // 1b | 1=включить обучение, 0=только inference
    pub reserved: [u8; 42],  // 42b | Резерв
}

/// Payload для FinalizeComparison (4001)
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct FinalizeComparisonPayload {
    pub event_id: u64,      // 8b | ID события для финализации
    pub reserved: [u8; 40], // 40b | Резерв
}

/// Payload для UnfoldFrame (4002)
///
/// Разворачивает Frame из EXPERIENCE (или SUTRA для промотированных) в целевой домен.
/// GUARDIAN проверяет права запрашивающего домена на чтение EXPERIENCE.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct UnfoldFramePayload {
    pub frame_anchor_id: u32,  // 4b | sutra_id анкер-токена Frame в EXPERIENCE
    pub target_domain_id: u16, // 2b | домен назначения для развёртывания
    pub unfold_depth: u8,      // 1b | глубина развёртывания (0 = default из конфига)
    pub reserved: [u8; 41],    // 41b | Резерв
}

/// Payload для InjectToken с флагом FRAME_ANCHOR (flags::FRAME_ANCHOR = 0x20).
///
/// Инжектирует Frame-анкер с полными метаданными (type_flags, state, lineage_hash).
/// Используется FrameWeaver при кристаллизации Frame в EXPERIENCE или при промоции в SUTRA.
///
/// Layout (repr(C), без паддинга, поля упорядочены по убыванию выравнивания):
/// lineage_hash[0..8] + proposed_sutra_id[8..12] + target_domain_id[12..14] +
/// type_flags[14..16] + position[16..22] + state[22] + mass[23] +
/// temperature[24] + valence[25] + reserved[26..48] = 48 байт.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct InjectFrameAnchorPayload {
    pub lineage_hash: u64, // 8b | FNV-1a хэш sutra_id участников (для дедупликации)
    pub proposed_sutra_id: u32, // 4b | предлагаемый sutra_id (0 = движок назначит сам)
    pub target_domain_id: u16, // 2b | 109=EXPERIENCE, 100=SUTRA
    pub type_flags: u16,   // 2b | TOKEN_FLAG_FRAME_ANCHOR | FRAME_CATEGORY_*
    pub position: [i16; 3], // 6b | центр масс позиций участников
    pub state: u8,         // 1b | STATE_ACTIVE (EXPERIENCE) или STATE_LOCKED (SUTRA)
    pub mass: u8,          // 1b | начальная масса
    pub temperature: u8,   // 1b | начальная температура
    pub valence: i8,       // 1b | валентность (обычно 0)
    pub reserved: [u8; 22], // 22b | резерв
}

/// Payload для InjectNode (2005) — узел энкодера через приёмную.
///
/// Раскладка — `docs/specs/spec-port.md`, раздел 5: вид[0] + полка[1] + число частей[2] +
/// флаги[3] + вес[4..8] + ключ[8..16] + часть 1[16..24] + часть 2[24..32] +
/// позиция-подсказка[32..38] + домен[38..40] + место в потоке[40..48] = 48 байт.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct InjectNodePayload {
    pub kind: u8,           // 1b | вид источника: node_kind::*
    pub shelf: u8,          // 1b | уровень сущности у энкодера (0 — первая полка)
    pub part_count: u8,     // 1b | 0, 1 или 2
    pub flags: u8,          // 1b | node_flags::*
    pub weight: u32,        // 4b | счётчик энкодера
    pub key: u64,           // 8b | ключ узла (хеш)
    pub part1: u64,         // 8b | ключ части 1 (того же вида)
    pub part2: u64,         // 8b | ключ части 2
    pub position: [i16; 3], // 6b | позиция-подсказка (если node_flags::HAS_POSITION)
    pub domain_id: u16,     // 2b | домен входа (0 — SUTRA уровня)
    pub stream_offset: u64, // 8b | смещение во входном потоке
}

/// Флаги узла `InjectNode` (байт 3).
pub mod node_flags {
    /// Позиция-подсказка задана.
    pub const HAS_POSITION: u8 = 0x01;
    /// Продолжение списка частей предыдущего узла.
    pub const CONTINUATION: u8 = 0x02;
    /// Сигнал безопасности (docs/specs/spec-receiving.md, §6).
    pub const SAFETY: u8 = 0x04;
}

/// Виды источника узла (байт 0). Коды стабильны и не зависят от порядка в ядре.
/// Внутренние виды (якорь, кадр, дилемма, след, конец связи роли) снаружи не принимаются.
pub mod node_kind {
    pub const AXMG: u8 = 1;
    pub const MAYA_UP: u8 = 2;
    pub const MAYA_DOWN: u8 = 3;
    pub const EXTERNAL: u8 = 9;
}

/// Ответ ядра на `InjectNode`: номер и признак в резерве `UclResult` (байты 0..5).
pub mod node_answer {
    /// Узел новый: номер выдан, сущность — в приёмной.
    pub const NEW: u8 = 1;
    /// Узел уже был: тот же номер.
    pub const KNOWN: u8 = 2;

    /// Прочитать (номер, признак) из резерва ответа.
    pub fn read(reserved: &[u8; 7]) -> (u32, u8) {
        (u32::from_le_bytes([reserved[0], reserved[1], reserved[2], reserved[3]]), reserved[4])
    }

    /// Режим усталости приёмной из резерва ответа (байт 5; `fatigue::*`).
    /// Ставится и в ответе, и в отказе.
    pub fn fatigue(reserved: &[u8; 7]) -> u8 {
        reserved[5]
    }
}

/// Режим усталости приёмной в ответе двери (docs/specs/spec-receiving.md, §6).
pub mod fatigue {
    /// До 60 %.
    pub const RESTED: u8 = 0;
    /// 60–80 %: «устаю».
    pub const TIRED: u8 = 1;
    /// 80–90 %: «хочу спать».
    pub const SLEEPY: u8 = 2;
    /// 90 % и выше: новое — только с пометкой «безопасность».
    pub const RESERVE: u8 = 3;
}

/// Payload для BondTokens (2003) — создать Connection между двумя токенами.
///
/// Применяется FrameWeaver для связывания Frame-анкера с участниками.
/// origin_domain и role_id кодируются в reserved_gate[0..4] Connection.
///
/// Layout: 4+4+2+2+4+4+2+2+24 = 48 байт.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct BondTokensPayload {
    pub source_id: u32,     // 4b | sutra_id источника (Frame-анкер)
    pub target_id: u32,     // 4b | sutra_id цели (участник)
    pub domain_id: u16,     // 2b | домен связи (109=EXPERIENCE)
    pub link_type: u16,     // 2b | синтаксическая роль (0x08XX)
    pub strength: f32,      // 4b | сила связи (обычно 1.0)
    pub conn_flags: u32,    // 4b | FLAG_ACTIVE=1, ...
    pub origin_domain: u16, // 2b | исходный домен участника (→ reserved_gate[0..2])
    pub role_id: u16,       // 2b | роль участника (→ reserved_gate[2..4])
    pub reserved: [u8; 24], // 24b | резерв
}

/// Payload для ReinforceFrame (4003)
///
/// Усиливает существующий Frame-анкер: увеличивает mass и temperature.
/// Используется FrameWeaver когда lineage_hash совпадает с существующим Frame.
/// GUARDIAN проверяет TOKEN_FLAG_FRAME_ANCHOR у целевого токена.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct ReinforceFramePayload {
    pub anchor_id: u32,        // 4b | sutra_id Frame-анкера в EXPERIENCE
    pub delta_mass: u8,        // 1b | приращение mass
    pub delta_temperature: u8, // 1b | приращение temperature
    pub reserved: [u8; 42],    // 42b | Резерв
}

/// Payload для ProposeAxialAdjustment (5000)
///
/// AxialEvaluator предлагает скорректировать позицию токена на основе накопленных
/// осевых оценок. GUARDIAN проверяет право AxialEvaluator на запись позиции.
/// Выполняется только в DREAMING-фазе.
///
/// Layout: 4+6+1+1+36 = 48 байт.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct ProposeAxialAdjustmentPayload {
    pub sutra_id: u32,             // 4b | sutra_id целевого токена
    pub suggested_position: [i16; 3], // 6b | предлагаемая позиция [x, y, z]
    pub reason: u8,                // 1b | код причины (0=accumulated_eval, 1=conflict_resolved)
    pub confidence: u8,            // 1b | уверенность предложения (0..255)
    pub reserved: [u8; 36],        // 36b | резерв
}

/// Payload для QueryDepthDistribution (5101) — запрос распределения глубин по октанту.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct QueryDepthDistributionPayload {
    pub octant: u8,          // 1b | индекс октанта 0..7
    pub reserved: [u8; 47],  // 47b | резерв
}

/// Payload для ResetDepthForFrame (5102) — сброс SutraDepth (debug).
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct ResetDepthForFramePayload {
    pub sutra_id: u32,       // 4b | sutra_id Frame для сброса
    pub reserved: [u8; 44],  // 44b | резерв
}

/// Payload для NotifyEmergentCandidate (5200).
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct NotifyEmergentCandidatePayload {
    pub sutra_id: u32,          // 4b | sutra_id Frame-кандидата
    pub octant: u8,             // 1b | октант в котором обнаружен
    pub confidence_scaled: u8,  // 1b | confidence * 255
    pub depth: u16,             // 2b | текущая глубина в октанте
    pub reserved: [u8; 40],     // 40b | резерв
}

/// Payload для ApproveEmergentCandidate (5201).
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct ApproveEmergentCandidatePayload {
    pub sutra_id: u32,      // 4b | sutra_id для одобрения
    pub reserved: [u8; 44], // 44b | резерв
}

/// Payload для NotifySubsystemCandidate (5300).
///
/// Layout: 4+1+1+1+1+6+2+32 = 48 байт.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct NotifySubsystemCandidatePayload {
    pub candidate_id: u32,          // 4b | ID кандидата в SubsystemCandidateStore
    pub primary_octant_index: u8,   // 1b | октант кластера (0-7)
    pub primitive_count: u8,        // 1b | число примитивов в кластере
    pub evidence_scaled: u8,        // 1b | evidence_strength * 255
    pub reserved0: u8,              // 1b | выравнивание
    pub centroid_position: [i16; 3], // 6b | центр масс октанта [x, y, z]
    pub lifecycle_state: u16,       // 2b | SubsystemLifecycleState as u16 (0=Proposed)
    pub reserved: [u8; 32],         // 32b | резерв
}

/// Payload для ApproveSubsystemCandidate (5301).
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct ApproveSubsystemCandidatePayload {
    pub candidate_id: u32,  // 4b | ID кандидата для одобрения
    pub reserved: [u8; 44], // 44b | резерв
}

impl UclCommand {
    /// Создать новую команду с автоматическим ID
    pub fn new(opcode: OpCode, target_id: u32, priority: u8, flags: u8) -> Self {
        Self {
            command_id: generate_command_id(),
            opcode: opcode as u16,
            target_id,
            priority,
            flags,
            payload: [0; 48],
        }
    }

    /// Установить payload для команды
    pub fn with_payload<T>(mut self, payload: &T) -> Self {
        unsafe {
            let payload_ptr = payload as *const T as *const u8;
            let payload_slice = std::slice::from_raw_parts(payload_ptr, std::mem::size_of::<T>());
            self.payload[..payload_slice.len()].copy_from_slice(payload_slice);
        }
        self
    }

    /// Получить payload как конкретный тип
    pub fn get_payload<T>(&self) -> T
    where
        T: Copy + Clone,
    {
        unsafe { std::ptr::read_unaligned(self.payload.as_ptr() as *const T) }
    }

    /// Проверить валидность команды
    pub fn is_valid(&self) -> bool {
        match self.opcode {
            1000 => true, // SpawnDomain - создает новый домен, target_id может быть 0
            1001 => self.target_id != 0, // CollapseDomain требует target_id
            2001 => self.target_id != 0, // ApplyForce требует target_id
            2000 => self.target_id != 0, // InjectToken требует target_id
            3001 => self.target_id != 0, // ChangeTemperature требует target_id
            _ => true,    // Остальные команды валидны
        }
    }
}

impl UclResult {
    /// Создать успешный результат
    pub fn success(command_id: u64) -> Self {
        Self {
            command_id,
            status: CommandStatus::Success as u8,
            error_code: 0,
            consumed_energy: 0.0,
            events_generated: 0,
            execution_time_us: 0,
            reserved: [0; 7],
        }
    }

    /// Создать результат с ошибкой
    pub fn error(command_id: u64, status: CommandStatus, error_code: u16) -> Self {
        Self {
            command_id,
            status: status as u8,
            error_code,
            consumed_energy: 0.0,
            events_generated: 0,
            execution_time_us: 0,
            reserved: [0; 7],
        }
    }

    /// Проверить успешность выполнения
    pub fn is_success(&self) -> bool {
        self.status == CommandStatus::Success as u8
    }
}

/// Генератор ID команд
///
/// Time Model V1.0: использует атомарный счётчик вместо wall-clock времени.
/// В реальной системе command_id должны выдаваться через COM.
fn generate_command_id() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COMMAND_COUNTER: AtomicU64 = AtomicU64::new(1);
    COMMAND_COUNTER.fetch_add(1, Ordering::SeqCst)
}

/// Билдер для удобного создания команд
pub struct UclBuilder;

/// Преобразовать UCL factory_preset в числовое значение StructuralRole.
///
/// UCL и StructuralRole enum используют разные числовые коды для одних ролей:
/// | Роль  | UCL preset | StructuralRole |
/// |-------|-----------|----------------|
/// | Void  | 0         | 8              |
/// | Sutra | 1         | 0              |
/// | Остальные | n    | n              |
pub fn ucl_preset_to_structural_role(preset: u8) -> u8 {
    match preset {
        0 => 8, // Void
        1 => 0, // Sutra
        n => n, // Остальные совпадают
    }
}

impl UclBuilder {
    /// Создать команду SpawnDomain
    pub fn spawn_domain(target_id: u32, preset: u8) -> UclCommand {
        let payload = SpawnDomainPayload {
            parent_domain_id: 0,
            factory_preset: preset,
            structural_role: ucl_preset_to_structural_role(preset),
            initial_energy: 100.0,
            seed: target_id,
            reserved: [0; 36],
        };

        UclCommand::new(OpCode::SpawnDomain, target_id, 100, 0).with_payload(&payload)
    }

    /// Создать команду ApplyForce
    pub fn apply_force(target_id: u32, force: [f32; 3], magnitude: f32) -> UclCommand {
        let payload = ApplyForcePayload {
            force_vector: force,
            magnitude,
            duration_ticks: 1,
            target_token_id: target_id,
            force_type: 1, // Гравитационная
            reserved: [0; 23],
        };

        UclCommand::new(OpCode::ApplyForce, target_id, 100, 0).with_payload(&payload)
    }

    /// Создать команду InjectToken
    pub fn inject_token(
        target_id: u32,
        token_type: u8,
        mass: f32,
        position: [f32; 3],
    ) -> UclCommand {
        let payload = InjectTokenPayload {
            target_domain_id: target_id as u16,
            token_type,
            mass,
            position,
            velocity: [0.0, 0.0, 0.0],
            semantic_weight: 1.0,
            temperature: 273.0,
            reserved: [0; 6],
        };

        UclCommand::new(OpCode::InjectToken, target_id, 100, 0).with_payload(&payload)
    }
}

#[cfg(test)]
mod inject_node_tests {
    use super::*;

    #[test]
    fn inject_node_payload_is_48_bytes_with_spec_offsets() {
        assert_eq!(std::mem::size_of::<InjectNodePayload>(), 48);
        let p = InjectNodePayload {
            kind: 1,
            shelf: 2,
            part_count: 2,
            flags: node_flags::HAS_POSITION,
            weight: 0x0403_0201,
            key: 0x1111_1111_1111_1111,
            part1: 0x2222_2222_2222_2222,
            part2: 0x3333_3333_3333_3333,
            position: [1, -1, 2],
            domain_id: 106,
            stream_offset: 0x4444_4444_4444_4444,
        };
        let cmd = UclCommand::new(OpCode::InjectNode, 100, 100, 0).with_payload(&p);
        let b = &cmd.payload;
        assert_eq!(&b[0..4], &[1, 2, 2, node_flags::HAS_POSITION]);
        assert_eq!(&b[4..8], &[1, 2, 3, 4]);
        assert_eq!(b[8], 0x11);
        assert_eq!(b[16], 0x22);
        assert_eq!(b[24], 0x33);
        assert_eq!(&b[32..38], &[1, 0, 0xff, 0xff, 2, 0]);
        assert_eq!(&b[38..40], &106u16.to_le_bytes());
        assert_eq!(b[40], 0x44);
    }

    #[test]
    fn node_answer_reads_number_and_flag() {
        let mut reserved = [0u8; 7];
        reserved[0..4].copy_from_slice(&77u32.to_le_bytes());
        reserved[4] = node_answer::KNOWN;
        assert_eq!(node_answer::read(&reserved), (77, node_answer::KNOWN));
    }
}
