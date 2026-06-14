# Axiom Development Guide

**Версия:** 3.8  
**Дата:** 2026-06-14

---

## Структура репозитория

```
Axiom/
├── crates/
│   ├── axiom-core/        # Token, Connection, Event — базовые структуры
│   ├── axiom-config/      # DomainConfig, ConfigLoader, AnchorSet, JsonSchema
│   ├── axiom-genome/      # Genome, GenomeInvariants, ModuleId, types
│   ├── axiom-space/       # Семантическое пространство, физика, SpatialHashGrid
│   ├── axiom-shell/       # ShellProfile, SemanticContributionTable, link_types
│   ├── axiom-frontier/    # CausalFrontier V2.0, Storm Control
│   ├── axiom-heartbeat/   # Heartbeat V2.0
│   ├── axiom-ucl/         # UCL V2.0 — бинарный протокол команд (64B)
│   ├── axiom-upo/         # UPO v2.3 — динамические следы опыта
│   ├── axiom-arbiter/     # Arbiter, Experience, Reflector, SkillSet, AshtiCore
│   ├── axiom-domain/      # Domain, DomainState, FractalChain
│   ├── axiom-runtime/     # AxiomEngine, Guardian, Over-Domain Layer, Gateway
│   │   └── src/over_domain/
│   │       ├── traits.rs          # OverDomainComponent, Weaver
│   │       └── weavers/
│   │           └── frame.rs       # FrameWeaver V1.3
│   ├── axiom-persist/     # Персистентность: bincode, AutoSaver, exchange
│   ├── axiom-protocol/    # UCL protocol: адаптеры, bench-команды, низкоуровневые типы
│   ├── axiom-experience/  # FatigueStore, SubsystemFatigue — семантические хранилища
│   ├── axiom-broadcasting/ # WS/SSE рассылка: BroadcastingConfig, DropStrategy, BroadcastHandle
│   ├── axiom-neural/      # Neural Integration Этап 1: ReactivationDepthModel, FftFrontend, ConfidenceCalibrator
│   ├── axiom-seed/        # Crystal Layout Seed Compiler + C1 биграммные семена
│   │   ├── layout/crystal.rs   # CrystalLayout (полярный веер, 8 слоёв d-оси)
│   │   ├── layout/collision.rs # CollisionChecker
│   │   └── compiler.rs         # SeedCompiler → seeds/crystal_c0.yaml

│   ├── axiom-agent/       # CLI, tick_loop, External Adapters, Perceptors, FileIngester
│   │   └── src/ingester/       # FileIngester (.md/.axiom.yaml → UCL), C1 seeds
│   ├── axiom-corpus/      # Детерминированный генератор текстов для тестирования движка
│   ├── axiom-observe/     # ObsRunner, OBS-01: автоматизация прогонов, MetricsCollector, report.md
│   ├── axiom-bench/       # Criterion бенчмарки
│   └── axiom-node/        # HTTP-сервер: WS JSON bridge, advisory REST, /api/status, ServeDir
├── tools/
│   ├── axiom-dashboard/   # egui/eframe GUI (legacy)
│   ├── axiom-tray/        # Системный трей (ksni): poll /api/status, Start/Stop axiom-node
│   ├── axiom-web/         # Workstation V2: React 18 SPA (Vite + Zustand)
│   │   ├── src/           # App, components, store, ws/
│   │   └── vite.config.ts # proxy /api → axiom-node (dev), outDir=dist
├── config/
│   ├── genome.yaml        # Конституция системы (должна совпадать с Genome::default_ashti_core())
│   ├── axiom.yaml         # Основная конфигурация
│   ├── anchors/           # Семантические якоря (axes/, layers/, domains/)
│   ├── charsets/          # ru_en_base.yaml (107 графем для Crystal C0)
│   └── presets/           # Пресеты DomainConfig
├── seeds/
│   ├── crystal_c0.yaml         # 107 C0 графемных якорей, origin=[26500,26500,26500]
│   ├── all_subsystems_c1.yaml  # Объединённый C1 seed всех подсистем (30 якорей)
│   ├── writing_c1.yaml         # C1 seed: writing (3 якоря)
│   ├── mathematics_c1.yaml     # C1 seed: mathematics (7 якорей)
│   ├── logic_c1.yaml           # C1 seed: logic (7 якорей)
│   ├── time_c1.yaml            # C1 seed: time (7 якорей)
│   ├── values_c1.yaml          # C1 seed: values (7 якорей)
│   └── morality_c1.yaml        # C1 seed: morality (8 якорей)
├── corpora/                # Реальные тексты для OBS прогонов
│   ├── writing/            # 3 .txt: chekhov_style, essay_rhetoric, narrative_structure
│   ├── mathematics/        # 3 .txt: analysis, algebra, combinatorics
│   ├── logic/              # 2 .txt: deduction, argumentation
│   ├── time/               # 2 .txt: chronology, duration
│   ├── values/             # 2 .txt: utilitarian, axiology
│   ├── morality/           # 3 .txt: haidt_foundations, moral_dilemma, deontology
│   └── texts/              # Органические тексты (Бхагавад_гита.md, Стихи_2025.md)
│   crystal_region.yaml     # Конфиг региона кристалла (в config/)
├── docs/
│   ├── spec/              # Спецификации (канон)
│   │   └── Weaver/        # Over-Domain Layer, FrameWeaver
│   ├── guides/            # Руководства для разработчиков
│   ├── arch/              # Архитектурные решения
│   └── bench/             # Результаты бенчмарков
├── INVARIANTS.md          # Справочник инвариантов: все размеры, типы, константы — НЕЛЬЗЯ НАРУШАТЬ
├── STATUS.md              # Текущее состояние: тесты, архитектура
├── ROADMAP.md             # Активные задачи (удалять завершённое)
├── DEFERRED.md            # Технический долг и отложенные задачи
├── DEVELOPMENT_GUIDE.md   # Этот файл
├── showcase/
│   ├── SHOWCASE.md        # Сводный отчёт: OBS-прогон + бенчмарки (актуальный срез)
│   ├── obs_out/           # OBS-результаты из Lab (report.md)
│   └── bench_out/         # Сырые логи Criterion
└── docs/
    └── BLUEPRINT.md       # Плотный технический контекст для AI-ассистента
```

---

## Архитектурные принципы

### Асимметрия Token и Connection

**Источник:** `docs/spec/Симетрия.md`

| Сущность | Слой | Вопрос | Ответственность |
|----------|------|--------|-----------------|
| **Token** | Бытие | "Что это?" | Состояние, идентичность |
| **Connection** | Действие | "Что это делает?" | Динамика, взаимодействие |

**Правило при добавлении поля:**
> "Кто несёт ответственность, если атрибут нарушен?"
> - Нарушена **сущность** → Token
> - Нарушено **взаимодействие** → Connection

Запрещено: зеркальные поля в обеих структурах, смешивание статики и динамики.

### Модель времени

**Источник:** `docs/spec/time/Time_Model_V1_0.md`

| Слой | Механизм | Где живёт |
|------|----------|-----------|
| Причинный порядок | `event_id` (u64) | Ядро |
| Причинный возраст | `current_event_id - last_event_id` | Ядро |
| Реальное время | wall-clock | Только адаптеры |

Запрещено в ядре: `std::time`, `SystemTime`, `Instant`, `sleep()`, `timestamp_ms`.

### Over-Domain Layer

**Источник:** `docs/spec/Weaver/Over_Domain_Layer_V1_1.md`  
**Гайд:** `docs/guides/FrameWeaver_Guide_V1_1.md`

Компоненты над AshtiCore. Три правила:
1. Читают состояние только через `&AshtiCore` (иммутабельно)
2. Пишут только через UCL-команды, исполняемые Engine
3. Не хранят собственных доменных данных

**При добавлении нового Weaver:**
- Новый `ModuleId` в `axiom-genome/src/types.rs`
- Access rules в `Genome::default_ashti_core()` **и** в `config/genome.yaml` (должны совпадать)
- Тест `test_from_yaml_matches_default` подтвердит синхронность

---

## Быстрый старт (разработка)

```bash
# Сборка и тесты
cargo test --workspace          # 1816 тестов (all features: --features telegram,opensearch,serde,adapters)
cargo build --release

# Запуск одной командой
just run        # production: axiom-node раздаёт dist/ на :8080
just dev        # dev: axiom-node :8080 + npm run dev :5173 (hot reload)
just run-build  # принудительная пересборка + запуск

# Вручную — axiom-node (бэкенд)
cargo run -p axiom-node --release
# → http://127.0.0.1:8080

# Вручную — Workstation V2 (dev)
cd tools/axiom-web && npm install && npm run dev
# → http://localhost:5173  (proxy /api → :8080)

```

Полный гайд: [QUICKSTART.md](../QUICKSTART.md)

---

## Workflow

### Стандартный цикл

```
1. Читаем спецификацию (docs/spec/)
2. Реализуем в нужном crate
3. Пишем тесты
4. Обновляем STATUS.md, ROADMAP.md, DEFERRED.md
5. Обновляем Core Invariants.md при изменении инвариантов
6. Обновляем docs/BLUEPRINT.md при изменении API, crates, структур
7. Коммит + пуш
```

### Правила

- **НИКОГДА не менять спецификации** (`docs/spec/`) без явного запроса — канон
- **README.md — только по явному запросу** пользователя, даже если данные устарели
- **[INVARIANTS.md](INVARIANTS.md) — абсолютный закон.** Все размеры структур, типы полей, константы флагов, адреса доменов и архитектурные запреты зафиксированы там. Нарушение любого HARD-значения из этого файла недопустимо. При изменении базовых структур — сначала обновить INVARIANTS.md, потом код.
- **ВСЕГДА обновлять docs/BLUEPRINT.md** при добавлении crates, изменении публичного API, новых полях структур, изменении числа тестов
- **ВСЕГДА обновлять [docs/architecture/AXIOM_Technical_Diagram.svg](docs/architecture/AXIOM_Technical_Diagram.svg)** при добавлении/удалении компонентов Over-Domain Layer, новых перцепторов, новых хранилищ в axiom-experience, смене статуса компонента (◇→◐→●), добавлении крейтов
- **ВСЕГДА проверять синхронность** `Genome::default_ashti_core()` ↔ `config/genome.yaml`
- **Нет wall-clock в ядре** — проверять при любом изменении core/domain/runtime
- **Нет unsafe** — `#![deny(unsafe_code)]` во всех crates ядра

### Критерии готовности задачи

- [ ] Код реализован согласно спецификации
- [ ] Тесты написаны и проходят
- [ ] STATUS.md обновлён (тесты, архитектура)
- [ ] ROADMAP.md обновлён (выполненное удалено)
- [ ] DEFERRED.md пополнен (если остались заглушки)
- [ ] [INVARIANTS.md](INVARIANTS.md) обновлён (если изменились размеры структур, типы, константы)
- [ ] docs/BLUEPRINT.md обновлён (если изменились crates, API, структуры, тесты)
- [ ] [docs/architecture/AXIOM_Technical_Diagram.svg](docs/architecture/AXIOM_Technical_Diagram.svg) обновлён (если добавились компоненты, сменился статус ◇/◐/●)
- [ ] Коммит создан и запушен

---

## Документация

### STATUS.md
- Одна страница — текущее состояние, не история
- Только факты: число тестов, список crates, архитектурное дерево
- Удалять всё устаревшее немедленно

### ROADMAP.md
- Только активные задачи — удалять завершённое сразу
- Принципы документации в конце файла

### DEFERRED.md
- Технический долг с ID (FW-TD-01, EA-TD-07, ...)
- Для каждого: где в коде, что нужно, когда делать

### INVARIANTS.md
- Полный справочник: размеры структур, типы полей, константы, адреса доменов, флаги
- Обновлять при любом изменении базовых структур, новых флагах, новых правилах
- Содержит колонку HARD / soft — HARD нельзя менять без compile-time assert-ов
- Текущая версия: 6.0

### docs/BLUEPRINT.md
- Плотный технический контекст для AI-ассистента — не документация для людей
- Обновлять при: добавлении/удалении crates, изменении публичного API, новых полях Token/Connection, изменении числа тестов, новых модулях Engine
- Формат: карта crates + ключевые структуры + API + константы — максимально плотно

### docs/architecture/AXIOM_Technical_Diagram.svg
- Визуальная схема: data-flow, компоненты, хранилища, пути мутации
- Статусы: `●` реализовано · `◐` частично · `◇` только спека
- Обновлять при:
  - добавлении/удалении компонентов Over-Domain Layer (Weaver, советник)
  - новых перцепторах (TextPerceptor, AudioPerceptor, ...)
  - новых хранилищах в axiom-experience
  - смене статуса компонента (◇→◐→●)
  - добавлении новых крейтов в архитектуру
- Формат SVG: viewBox="0 0 1820 1280", легенда стрелок в `<defs>`, секции с комментариями-разделителями

---

## Бенчмарки

**Расположение:** `crates/axiom-bench/`

```
crates/axiom-bench/benches/
├── core_bench.rs    # Token, Connection, Event
├── space_bench.rs   # SpatialHashGrid, distance2
├── domain_bench.rs  # AshtiCore, resonance_search
└── engine_bench.rs  # AxiomEngine полный цикл
```

```bash
cargo test --benches -p axiom-bench          # проверка без измерений
cargo bench -p axiom-bench --bench engine_bench
cargo bench -p axiom-bench
```

Результаты фиксируются в `docs/bench/RESULTS.md`.

Сводный отчёт (OBS + бенчмарки вместе): [showcase/SHOWCASE.md](showcase/SHOWCASE.md)

---

## Тестирование

```bash
cargo test                                   # все тесты
cargo test -p axiom-runtime                  # один crate
cargo test over_domain::weavers::frame       # один модуль
cargo test --features telegram,opensearch    # все features
```

Требования: unit-тесты для всех pub-функций, integration-тесты для модулей.

---

## Git

```bash
git add <files>
git commit -m "type: subject

- detail

Co-Authored-By: Claude Sonnet 4.6 <noreply@anthropic.com>"
git push
```

Типы: `feat:` `fix:` `docs:` `test:` `refactor:` `chore:`
