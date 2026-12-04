# AXIOM Roadmap V3.0

**Версия:** 3.0  
**Дата:** 2026-03-28  
**Статус предыдущего плана:** Все 8 этапов закрыты. ROADMAP.md пуст. 387 тестов, бенчмарки v3.  
**Философия:** Кристалл продолжает расти. Каждый этап — работающая система.

---

## Текущее состояние

### Что сделано (полностью)

- **Cargo Workspace:** 11 crates, все компилируются и тестируются независимо.
- **Core-структуры:** Token V5.2 (64B), Connection V5.0 (64B), COM Event (32B), DomainConfig V2.1 (128B). Compile-time size assertions.
- **AshtiCore pipeline:** 11 доменов (0=SUTRA, 1-8=ASHTI, 9=EXPERIENCE, 10=MAYA). Полный dual-path: SUTRA→EXPERIENCE→Arbiter→ASHTI(1-8)→MAYA. Бенчмарк: ~40 µs на акт.
- **Arbiter V1.0:** Классификация, маршрутизация, обратная связь. Пороги из DomainConfig. ~4 µs.
- **Guardian:** Базовая CODEX-валидация рефлексов (без GENOME). Живёт в axiom-runtime/guardian.rs.
- **Shell V3.0:** compute (150 ns/100 связей), incremental_update (3 µs/100 dirty), reconcile (33 ns/токен).
- **SpatialHashGrid:** Zero-alloc, rebuild 5000 токенов за 34 µs, find_neighbors 1000 за 1.4 µs.
- **Causal Frontier V2.0:** Реализован в коде (push/pop, дедупликация).
- **Heartbeat V2.0:** Генератор по числу событий, батчевая загрузка frontier.
- **Snapshot/Restore:** capture ~9 µs, restore ~400 µs (11 доменов).
- **Адаптивные пороги:** run_adaptation ~30 µs (200 traces).
- **Causal Horizon:** 22 ns — практически бесплатен. snapshot_and_prune ~40 µs.
- **Gateway (базовый):** process ~20 µs, process_channel 50 команд ~25 µs.
- **Тесты:** 387.
- **Бенчмарки:** v3, полное покрытие горячего пути.

### Технический долг (из DEFERRED.md)

- Token/Connection preset loading из YAML.
- Event Bus pub/sub (подписочная модель поверх EventObserver).
- Config hot reload + JSON-schema валидация.

### Что специфицировано, но не реализовано

- GENOME V1.0 — конституционный слой (новый crate axiom-genome).
- GUARDIAN V1.0 — расширение guardian.rs с GENOME-enforcement.
- Ashti_Core V2.1 — GENOME/GUARDIAN в архитектуре, REFLECTOR/SKILLSET в EXPERIENCE(9).
- Storm Control — state machine (FrontierState), causal budget, batching (поверх существующего Frontier).
- External Integration Layer V1.0 — Perceptors, Effectors, Channels, ML Inference.
- GridHash-индекс — O(1) ускорение resonance_search.

---

## Этапы

### ЭТАП 1: GENOME (Конституция системы)

**Цель:** Создать неизменяемый конституционный слой. Все модули получают `Arc<Genome>`.

**Почему первым:** GENOME — фундамент для GUARDIAN enforcement, безопасного Gateway, контроля доступа. Без него нельзя безопасно подключать внешний мир.

**Подзадачи:**

**1A. Crate `axiom-genome` (чистая работа, независимая)**
- `Genome` struct: инварианты, права доступа, протоколы, конфигурация.
- `GenomeIndex`: предвычисленная матрица для O(1) lookup.
- Начать с `Genome::default_ashti_core()` — захардкоженные константы, без serde_yaml.
- Зависимости: только axiom-core.

**1B. Интеграция `Arc<Genome>` в цепочку конструкторов**
- `AxiomEngine::try_new(genome: Arc<Genome>, ...) -> Result<Self, AxiomError>`.
- Guardian, Arbiter, AshtiCore получают `Arc<Genome>` при создании.
- Существующие тесты: `new()` → `try_new().unwrap()`.

**1C. YAML-загрузка (Фаза B)**
- Добавить serde + serde_yaml в axiom-genome.
- `Genome::from_yaml(path)`.
- Тест: `from_yaml("genome.yaml")` == `default_ashti_core()`.
- Файл `config/genome.yaml`.

**Тесты:** GenomeIndex O(1) checks, try_new() Ok/Err, pipeline с Arc<Genome>.  
**Бенчмарк:** enforce_access < 5 ns.  
**Критерий:** Все модули получают Arc<Genome>. Невалидный GENOME → Err.

---

### ЭТАП 2: GUARDIAN расширенный (Исполнитель конституции)

**Цель:** Guardian читает GENOME + CODEX, контролирует доступ и протоколы, управляет CODEX(3).

**Почему вторым:** Зависит от GENOME (Этап 1). Guardian уже существует — это расширение, не написание с нуля.

**Подзадачи:**

**2A. GENOME-enforcement в Guardian**
- `enforce_access(module, resource, operation) -> bool` — O(1) через GenomeIndex.
- `enforce_protocol(source, target) -> bool` — O(1) через GenomeIndex.
- Интеграция в Arbiter: при GUARDIAN_CHECK_REQUIRED → validate_reflex() проверяет GENOME + CODEX.

**2B. Управление CODEX(3)**
- Guardian — единственный модуль с правом Write на CODEX.
- `update_codex()`: StrengthenRule, WeakenRule, InhibitRule, CreateRule.
- COM-события: CodexRuleUpdated, CodexRuleInhibited.

**2C. Сканирование доменов**
- `scan_domain()` через `peek_state()` — периодическое через Heartbeat.
- Ингибирование узоров нарушающих GENOME или CODEX (INHIBITED флаг, не удаление).

**Тесты:** Access allow/deny, protocol allow/deny, CODEX update, reflex approve/veto с GENOME.  
**Бенчмарк:** validate_reflex < 500 ns, pipeline overhead vs текущие ~40 µs.  
**Критерий:** Guardian проверяет по GENOME + CODEX. Неавторизованный доступ блокируется.

---

### ЭТАП 3: Storm Control (Защита от каскадов)

**Цель:** Causal Frontier защищён от причинных лавин.

**Почему третьим:** Перед тем как добавлять новую функциональность (REFLECTOR, GridHash), нужна защита от каскадов при интенсивной обработке.

**Подзадачи:**

**3A. FrontierState (state machine)**
- Enum: Empty, Active, Storm, Stabilizing, Idle.
- Переходы по правилам из Causal Frontier V2.0.

**3B. Causal Budget**
- `max_events_per_cycle` — pop() → None при исчерпании.

**3C. Frontier Size Limit**
- `max_frontier_size` — push отбрасывает при переполнении (Heartbeat подхватит).

**3D. FrontierConfig**
- Три пресета: weak/medium/strong hardware.

**Тесты:** State transitions, budget enforcement, size limit, determinism.  
**Бенчмарк:** TickForward с 1000+ токенами и Storm Control.  
**Критерий:** Система не зависает при каскаде из 10000+ событий.

---

### ЭТАП 4: REFLECTOR + SKILLSET (Обучающаяся память)

**Цель:** EXPERIENCE(9) накапливает статистику и кристаллизует навыки.

**Подзадачи:**

**4A. REFLECTOR**
- `ReflexStats`: per-reflex счётчик совпадений/расхождений.
- `DomainProfile`: Shell-профили → успешность per-domain.
- Обновление при обратной связи MAYA → Arbiter → EXPERIENCE.

**4B. SKILLSET**
- Критерии кристаллизации: weight, подтверждения, устойчивость кластера.
- `Skill` struct: группа token_indices + connection_indices.
- Активация скилла как единого целого.
- Экспорт/импорт.

**4C. resonance_search со скиллами**
- Резонанс со скиллом → весь скилл как единый ответ.

**Тесты:** Статистика, кристаллизация, активация, экспорт/импорт.  
**Бенчмарк:** resonance_search с SKILLSET vs без.  
**Критерий:** Рефлексы имеют статистику. Скиллы кристаллизуются и активируются.

---

### ЭТАП 5: GridHash (O(1) Fast Path)

**Цель:** Знакомые ситуации обрабатываются за 30-50 ns вместо 10+ µs.

**Почему после REFLECTOR:** GridHash индексирует следы — нужно чтобы следы имели статистику (REFLECTOR) для определения что индексировать.

**Подзадачи:**

**5A. GridHash функция**
- Shell-профиль [u8; 8] + position → u64. XOR + rotate_left + bit shift.

**5B. AssociativeIndex**
- Предвыделённая хэш-таблица в DomainState домена 9.

**5C. Двухфазный resonance_search**
- Phase 1: GridHash O(1) lookup. Hit + высокий weight → ранний выход.
- Phase 2: Физика поля (текущий алгоритм) при Miss.

**5D. Обучение индекса**
- Запись нового опыта → GridHash → AssociativeIndex.
- Ослабление ниже порога → удаление из индекса.

**Тесты:** Детерминизм хэша, Hit/Miss, двухфазный поиск, обучение.  
**Бенчмарк:** GridHash < 30 ns, resonance_search с GridHash 10x+ ускорение при Hit.  
**Критерий:** Знакомые ситуации за 30-50 ns. Незнакомые — без изменений.

---

### ЭТАП 6: Технический долг + Event Bus

**Цель:** Закрыть DEFERRED.md. Подготовить инфраструктуру для внешних подключений.

**Подзадачи:**

**6A. Token/Connection preset loading из YAML**
- Загрузка предустановленных конфигураций токенов и связей.

**6B. Event Bus pub/sub**
- Подписочная модель поверх EventObserver.
- Модули подписываются на типы событий, получают уведомления.
- Основа для GENOME subscription (будущее обновление GENOME).
- Основа для Gateway channels (подписка на события MAYA).

**6C. Config hot reload**
- Отслеживание изменений config/*.yaml.
- Перезагрузка без перезапуска (для DomainConfig, HeartbeatConfig — НЕ для GENOME).

**Тесты:** YAML loading, pub/sub delivery, hot reload.  
**Критерий:** DEFERRED.md пуст. Event Bus работает.

---

### ЭТАП 7: External Integration Layer (Мост к миру)

**Цель:** AXIOM взаимодействует с внешним миром через Perceptors, Effectors, Channels.

**Почему после Event Bus:** Channels подписываются на события через Event Bus. Guardian enforce_access нужен для безопасности Effectors.

**Подзадачи:**

**7A. Gateway crate (вне workspace ядра)**
- Отдельный workspace или binary. Зависит от axiom-runtime + tokio + reqwest.
- Trait `Perceptor`, trait `Effector`, trait `Channel`.

**7B. CLI Channel (MVP)**
- stdin → TextPerceptor → UCL Command → ядро → UclResult → stdout.
- Минимальный цикл: текст → обработка → ответ.

**7C. Telegram Channel**
- Telegram Bot API (polling).
- MessagePerceptor → токен → ядро → MessageEffector → ответ в чат.

**7D. Shell Effector**
- Безопасное выполнение shell-команд.
- Белый список (из CODEX или config). GUARDIAN проверяет перед исполнением.

**7E. axiom-agent бинарник**
- Точка входа: загрузить GENOME → создать ядро → подключить channels.
- config/channels.yaml: какие каналы активировать.

**Тесты:** CLI round-trip, Telegram mock, Shell whitelist.  
**Бенчмарк:** Gateway overhead < 25 µs (подтверждено бенчмарком v3: 20 µs).  
**Критерий:** CLI-агент отвечает на текстовые команды. Telegram-бот работает.

---

### ЭТАП 8: ML Inference (Восприятие)

**Цель:** AXIOM видит и слышит через нейросети.

**Подзадачи:**

**8A. ML Engine wrapper**
- Обёртка над tract (чистый Rust, ONNX).
- Загрузка моделей из `models/` при старте Gateway.
- Асинхронный инференс в отдельном потоке.

**8B. VisionPerceptor**
- Кадр видео → YOLO tiny → токены объектов с координатами.

**8C. AudioPerceptor**
- Аудио поток → Whisper tiny / Silero VAD → токен распознанной речи.

**8D. GUARDIAN фильтры для ML**
- Проверка confidence выхода модели.
- Отклонение подозрительных результатов (adversarial defense).

**Тесты:** Инференс на тестовых данных, токенизация результатов.  
**Критерий:** Агент распознаёт объекты на изображении и речь.

---

### ЭТАП 9: Адаптивная эволюция

**Цель:** Система самонастраивается на основе опыта.

**Подзадачи:**

**9A. Адаптивные пороги через GUARDIAN**
- REFLECTOR статистика → GUARDIAN → обновление reflex_threshold/association_threshold в DomainConfig.

**9B. DREAM(7) как оптимизатор**
- Фоновый анализ EXPERIENCE(9) через Heartbeat.
- Предложения изменений CODEX → GUARDIAN.

**9C. Динамическая реконфигурация**
- DomainConfig изменяемый в рантайме через GUARDIAN.
- Температура, гравитация, resonance_freq адаптируются.

**Тесты:** Пороги изменяются при накоплении статистики, DREAM генерирует предложения.  
**Критерий:** Система улучшает свои параметры автономно.

---

### ЭТАП 10: Фракталы и масштаб

**Цель:** Многоуровневая обработка. Долгие запуски без деградации.

**Подзадачи:**

**10A. Протокол 10→0**
- Выход MAYA одного уровня → вход SUTRA следующего.
- Два+ уровня Ashti_Core.

**10B. Event Log pruning (автоматический)**
- causal_horizon вычисляется каждый тик (22 ns — бесплатно).
- Периодическая очистка за горизонтом.

**10C. Обмен скиллами между экземплярами**
- Экспорт/импорт SKILLSET.
- Импортированные скиллы с низким начальным weight.

**10D. SIMD-оптимизация физики поля**
- Векторные операции для batch-обработки токенов.

**Тесты:** Двухуровневая цепочка, часовой запуск без роста памяти, SIMD correctness.  
**Критерий:** Система работает часами. Фрактальная цепочка функционирует.

---

## Сводка

| Этап | Название | Ключевой результат | Зависимости |
|------|---------|-------------------|-------------|
| 1 | GENOME | Конституция, Arc<Genome>, try_new() | — |
| 2 | GUARDIAN расширенный | Enforce access/protocol, управление CODEX | 1 |
| 3 | Storm Control | State machine, budget, size limit | 1-2 |
| 4 | REFLECTOR + SKILLSET | Статистика рефлексов, кристаллизация | 1-3 |
| 5 | GridHash | O(1) fast path, 30-50 ns | 4 |
| 6 | Tech Debt + Event Bus | YAML presets, pub/sub, hot reload | 1 |
| 7 | External Integration | CLI, Telegram, Shell, axiom-agent | 2, 6 |
| 8 | ML Inference | Vision, Audio через ONNX | 7 |
| 9 | Адаптивная эволюция | Самонастройка, DREAM оптимизатор | 4-5 |
| 10 | Фракталы и масштаб | 10→0, pruning, SIMD | 1-9 |

**Параллелизм:** Этапы 6-7 можно делать параллельно с 4-5 (Event Bus не зависит от SKILLSET). Этап 8 зависит от 7 (нужен Gateway).

```
Этап 1 ──→ Этап 2 ──→ Этап 3 ──→ Этап 4 ──→ Этап 5 ──→ Этап 9 ──→ Этап 10
              │                                    │
              └──→ Этап 6 ──→ Этап 7 ──→ Этап 8   │
                                                   │
                              ←─────────────────────┘
```

---

## История изменений

- **V3.0**: Новый роадмап от текущего состояния (все 8 старых этапов закрыты, 387 тестов, бенчмарки v3). 10 этапов: GENOME, GUARDIAN, Storm Control, REFLECTOR/SKILLSET, GridHash, Tech Debt, Gateway, ML, Адаптация, Фракталы. Включён технический долг из DEFERRED.md. Включён External Integration Layer V1.0. Включён GridHash из IntuitionEngine NeuroGraph.
- **V2.1**: Обратная связь Sonnet. Двухфазный GENOME, try_new().
- **V2.0**: 6 этапов от мигрированного workspace.
- **V1.0**: Оригинальный роадмап NeuroGraph (закрыт).
