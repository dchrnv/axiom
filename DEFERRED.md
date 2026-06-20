# Axiom — Отложенные задачи

**Версия:** 87.0
**Обновлён:** 2026-06-20

---

## axiom-runtime

### EMERGENT-APPROVE-01 — approve emergent candidates после готовности C2+

**Где:** `crates/axiom-runtime/src/over_domain/neural_advisor/` + Workstation Lab

OBS на реальных текстах показал `Emergent pending | 8`, O7★50834, O8★7528.
Апрув заблокирован до готовности сложных примитивов (C2+ композиция):
- Сейчас все 1059 Frame-анкеров — C1 атомы, `composition_store = 0`
- Апрувить паттерны из C1 атомов = признавать подсистему по отдельным буквам
- H1 механизм (emergent → cluster → SubsystemCandidate → новая подсистема) корректен,
  но требует работающей иерархии C1→C7 в quality input

**Блокер:** FRACTAL-C2-01 (FractalChain C2 — Frame из Frames).

**Когда:** после того как composition_store начнёт наполняться (FrExp содержит C2+ узлы).

---

## axiom-experience

### STORE-OPT-03 — SoA внутри FatigueStore

**Где:** `crates/axiom-experience/src/fatigue_store.rs`

Сейчас `FatigueStore` хранит `[SubsystemFatigue; 9]` — AoS (Array of Structs):
```
память: load0 debt0 load1 debt1 load2 debt2 ...  (72 байта)
```

Переход на SoA:
```rust
pub struct FatigueStore {
    activation_loads: [f32; 9],
    recovery_debts:   [f32; 9],
}
```

`apply_to_weights` читает только `activation_loads` — 36 байт вместо 72 в cache.
Каждый массив помещается в полкэш-линии, без захвата `recovery_debts`.

**Когда:** до того как число вызовов `apply_to_weights` вырастет вместе с системой.
Рефактор при 9 подсистемах — чистая замена структуры. При 100+ подсистемах это будет ломать всё вокруг.

---

### STORE-OPT-04 — SoA по колонкам весов + SIMD scan в SutraStore

**Где:** `crates/axiom-experience/src/sutra_store.rs`

Сейчас `SutraStore` — `HashMap<u32, SutraRecord>` где `SutraRecord.profile.weights: [u8; 9]`.
Агрегатные запросы (dominant_primary, frames_with_primary) итерируют по всем записям.

SoA по колонкам весов:
```rust
pub struct SutraStoreSoA {
    sutra_ids:    Vec<u32>,
    primary:      Vec<SubsystemId>,   // колонка для scan
    weights:      [[u8; N_SUBSYSTEMS]],  // row-major или column-major
    // или явно:
    col_writing:  Vec<u8>,
    col_math:     Vec<u8>,
    // ...по колонке на каждую подсистему
}
```

**Выигрыш:**
- `dominant_primary()` → SIMD scan по `primary: Vec<SubsystemId>` (contiguous, AVX-vectorizable)
- `frames_with_primary(sub)` → один проход по одной колонке вместо итерации HashMap
- Масштаб: при 10K Frame-анкеров column scan с AVX-512 = качественно другая скорость

**Трейдофф:** `get_profile(sutra_id)` требует `binary_search` или вторичного индекса.
Решение: держать HashMap<u32, usize> как индекс → O(1) lookup + cache-friendly columns.

**Когда:** до того как SutraStore начнёт расти в production. Архитектурный переход
при 20 записях — чистый рефактор. При 10K — болезненная хирургия с переписыванием
всех потребителей. Axiom строится для масштаба — Foundation должен это отражать.

---

## axiom-runtime

### TEST-TD-01 — test_process_and_observe_slow_path_initially сломан

**Где:** `crates/axiom-runtime/tests/process_and_observe_tests.rs`

Тест падал до любых изменений текущей сессии — pre-existing регрессия.

**Когда:** при ближайшем свободном окне.

---


## Семантическая гравитация к якорям (Anchor Gravity)

### GRAVITY-TD-01 — Токены притягиваются к (0,0,0), а должны к позиции семантического якоря

**Проблема:**  
Сейчас `apply_gravity_batch` тянет все токены к `(0, 0, 0)` — константы `ANCHOR_X/Y/Z = 0`
в `crates/axiom-space/src/lib.rs:28-31`. Это "базовая" гравитация домена.

Но в нескольких спеках прямо написано, что ценности и абстракции должны работать как
**гравитационные аттракторы** — то есть токены тянутся не к центру домена, а к позиции
конкретного семантического якоря:

- **Values_V1_0.md §1:** "Ценности — это гравитационные аттракторы оценки. Токен 'помочь
  раненому' не содержит val_beneficial как компонент — он **гравитационно притягивается** к нему."
- **Values_V1_0.md §6:** "Может потребоваться специальный pass в apply_gravity_batch для
  ценностных якорей с бо́льшим radius_of_influence."
- **Abstractions_V1_0.md §2:** "Каждый Frame в SUTRA может гравитировать к одному из
  абстракционных якорей в зависимости от своей глубины."
- **Abstractions_V1_0.md §7:** "При apply_gravity_batch — дополнительный pass для
  абстракционных якорей: Frame с composition_level=C3 притягивается к abstraction_category."

**Текущее состояние:**  
PRIM-TD-03 ✅ реализован (2026-06-04): `crates/axiom-runtime/src/subsystem_gravity.rs`.
val_beneficial pull(0.20) / val_harmful push(0.20) / abstraction_theory+constructor pull(0.08, radius=8000).
Формула: нормализованный вектор × BASE_FORCE(16) × factor_256/256. Interval=500 тиков.

Но за PRIM-TD-03 стоит более широкий принцип, который пока не реализован:
любой STATE_LOCKED якорь с достаточной массой является потенциальным аттрактором.

**Якоря STATE_LOCKED → позиции фиксированы навечно** — кешируются в SubsystemGravityRule при boot.

**Ключевые позиции (сверено с yaml):**
```
val_beneficial       [8000, 12000, 13000]   — притяжение
val_harmful          [3000,  1000, 11000]   — отталкивание
abstraction_theory   [13000, 10000, 14000]  — C5/A5
abstraction_constructor [14000, 12000, 15000] — C5+/A6
```

**Когда:** после накопления реальных данных о том как якоря взаимодействуют.

---

## FrameWeaver

### FW-TD-02 — Per-pair co-activation не отслеживается

**Где:** `crates/axiom-runtime/src/over_domain/weavers/frame.rs`

Текущая структура: `reactivation_counts: HashMap<u32, u32>` — глобальный счётчик на Frame-анкер. Нет информации о том, какие Frame-ы активировались совместно.

Нужно для: CausalWeaver (причинные связи между Frame), AnalogyWeaver (похожие паттерны).

**Когда:** при проектировании CausalWeaver или AnalogyWeaver. Структуру не выбирать заранее — форма данных зависит от первого потребителя.

---


## Долгосрочный backlog (V8–V9)

### V8 — Axiogenesis through Dilemmas

Аксиогенетические конфликты → новые ценностные якоря в Values. Требует реальной истории дилемм.

**Зависимости:** SubsystemLifecycle ✅, реальная история дилемм (6+ месяцев), Ethics composite ✅.

**Когда:** после накопления живых данных.

---

### V9 — Active NeuralAdvisor (нейронные модели)

Заменить все 5 advisory-слотов обученными моделями (~1M параметров). Тренировка на `AdvisoryHistory` + `DivergenceLog`.

**Зависимости:** G1 ✅, G2 ✅, тысячи resolved advisories.

**Когда:** после накопленной истории.

---

## AxialEvaluator

### AE-TD-06 — NARRATIVE_WINDOW_SIZE: правильный ли размер окна?

**Где:** `crates/axiom-runtime/src/over_domain/axial_evaluator/narrative.rs:13`

`NARRATIVE_WINDOW_SIZE = 8` — не калибровалось. Слишком малое → ложные сдвиги; слишком большое → медленная реакция.

**Когда:** после накопления реального нарратива (тысячи инъекций).

---

## Для проекта Companion

### COMP-01 — Vital Signs окно

Ambient display — постоянное отображение состояния системы на физическом светильнике-банере. Вертикальная композиция, Raspberry Pi + HDMI.

**Когда:** первое окно Companion.

---

## axiom-agent

### AGENT-TD-01 — TextPerceptor: embeddings (Path A реализован)

**Где:** `crates/axiom-agent/src/perceptors/text.rs`

Path A (100% accuracy) ✅. Path B: заменить lookup-таблицы на векторные embeddings (ONNX/candle).

**Когда:** после накопления живых данных на OBS-02+ прогонах.

---

## Shell

### Shell-TD-02 — resonance_search shell bonus

**Где:** `axiom-arbiter` → `resonance_search`

Shell-бонус требует `ShellRegistry` в Experience/Arbiter. Сейчас живёт только в engine.

**Когда:** Shell Metrics V2+.

---

## NeuralAdvisor — Emergent

### EMERGENT-TD-01 — Калибровка порогов под неоднородный корпус

**Где:** `crates/axiom-runtime/src/over_domain/neural_advisor/implementations/emergent.rs`

Пороги откалиброваны по синтетическому корпусу. При реальном тексте потребуется пересмотр.

**Когда:** после production-прогона (10k+ инъекций).

---

### NEURAL-TD-01 — Обучить ReactivationDepthModel (Python/torch → .bin)

**Где:** `crates/axiom-neural/src/reactivation_depth.rs` + тренировочный скрипт (вне репо)

OBS пишет `training_data.jsonl` каждые 200 тиков: FFT-признаки `features[1539]` + teacher reactivation_weights[8].
Тренировка оффлайн (Python/torch): дистилляция rule-based teacher → student, сохранить в `models/reactivation_depth.bin`.
Загрузка: `ReactivationDepthModel::load_from_bin()` — готова.

**Когда:** после накопления ≥10K примеров — то есть после первого production OBS-прогона с реальным текстом (CORPUS-TD-01).

---

### NEURAL-TD-03 — ConfidenceCalibrator не подключён

**Где:** `crates/axiom-runtime/src/over_domain/neural_advisor/neural_depth.rs:128`

`AdvisorOutput.calibrated_confidence = raw_confidence` — `ConfidenceCalibrator` реализован в axiom-neural, но не вызывается.
Без калибровки нельзя переводить советника в AutoApply (confidence не отражает реальную точность).

**Когда:** после первого обученного `.bin` (после NEURAL-TD-01).

---

## Observability

### OBS-TD-03 — delta-energy per-text нерабочий (метод оставлен)

**Где:** `crates/axiom-runtime/src/engine.rs` → `snapshot_subsystem_energies`

Методы оставлены намеренно — пригодятся при embeddings (AGENT-TD-01), когда позиции будут семантически выровнены.

**Когда:** AGENT-TD-01 (embeddings).

---

### OBS-MON-01 — Мониторинг роста traces в production

Traces плато на синтетическом корпусе — нормально. Отслеживать: traces_count после 10k/50k/200k тиков, reflex_hit%.

**Когда:** первый production-прогон с реальным текстом.

---

### OBS-MON-02 — Мониторинг tension и activity dynamics в production

tension=0 на синтетическом корпусе — нормально. На реальном тексте: tension traces, "Converging"/"Oscillating".

**Когда:** первый production-прогон с реальным текстом.

---


## Корпус — Реальные тексты

### CORPUS-TD-01 — Real text corpus для OBS

**Где:** `crates/axiom-corpus/` + `config/obs/`

Синтетический `corpus_showcase.yaml` (18 текстов) даёт 100% accuracy, потому что написан под якоря.
Нужны реальные тексты по подсистемам: диалоги, книги, документация, форумы — 50–200 текстов на подсистему.
Формат: новый YAML-дескриптор + директория с `.txt` файлами. axiom-corpus загружает как `CorpusEntry`.

Польза:
- Реальная точность TextPerceptor (на диком тексте неизвестна)
- Накопление `training_data.jsonl` для NEURAL-TD-01 (нужно ≥10K примеров)
- Первый production OBS-прогон → OBS-MON-01/02 (tension, traces динамика)

**Когда:** до первого production OBS-прогона.

---

## Injection Tool — Семена для SUTRA

### INJECT-TD-01 — Seed Library + Injection Tool

**Идея:** инструмент для создания и инъекции структурированных «семян» в SUTRA в порядке абстракции C0→C5+.

**Seed Library:** YAML-файлы с упорядоченными наборами токенов по типу данных и уровню абстракции:
- По типу: writing, math, temporal, moral, logic, abstractions
- C0 — базовые символы/слова, C1 — простые паттерны, ..., C5+ — сложные концепты
- Каждый токен: подсистема, позиция (якорь), shell-профиль, порядок инъекции

**Injection Tool** — самостоятельный инструмент, не завязан на Workstation:
- CLI: `axiom-inject --seed-file seeds/math_c0.yaml --mode sequential`
- WS API: команды инъекции через WebSocket (доступен из любого клиента, в т.ч. скриптов)
- OBS интеграция: `inject_seeds_before_run: seeds/writing_c1.yaml` в corpus.yaml

**Когда:** после CORPUS-TD-01 (реальные тексты как ориентир для наполнения seed library).

---

### INJECT-TD-02 — Сложные примитивы через формулы

**Идея:** часть seed library (C3–C5+) не задаётся словами — нужна генерация из формул.

Примеры:
- Математические структуры: LaTeX → набор символов/операторов/отношений как токены
- Логические формулы: пропозиции, кванторы, импликации → логические примитивы
- Темпоральные паттерны: формульное описание ритмов (периодичность, фазы, интервалы)

Реализация: Rust-генератор (pure, без LaTeX-рендеринга) → `Vec<UclCommand>` для инъекции.
Может быть частью `axiom-inject` или отдельным `axiom-formula` крейтом.

**Когда:** после INJECT-TD-01.

---

## Cross-Modal Binding

### CMB-TD-01 — Stress-driven revocation

**Где:** `crates/axiom-runtime/src/over_domain/context_recognizer/cross_modal/`

Когда модальности расходятся — `current_stress` на CROSS_MODAL_BOND должен расти → INHIBITED → предложение к отзыву.

Инфраструктура: `current_stress` на Connection ✅, `cross_modal.allow_revocation` в genome ✅.

**Когда:** после накопления cross-modal bonds в реальной работе (требует Vision pipeline + реальные данные).

---

## axiom-seed

### SEED-TD-01 — Boot-инъекция кристалла: TextPerceptor 2-path

**Где:** `crates/axiom-agent/src/perceptors/`, `crates/axiom-config/src/anchor.rs`

Кристальные якоря (seeds/crystal_c0.yaml) нельзя напрямую класть в config/anchors/:
кратчайшие Exact-матчи на "—", ".", "," дают crystal → "writing" или crystal → "" в
`dominant_subsystem_of()` и создают регрессии в subsystem detection.

Нужна TextPerceptor 2-path архитектура:
- Path 1 (текущая): match_text → позиция + subsystem (семантические якоря, без crystal)
- Path 2 (новая): crystal_match_text → fallback позиция ТОЛЬКО когда path 1 не даёт матча
  (приоритет: словарный > графемный, per spec §5)
- Crystal якоря НЕ участвуют в subsystem detection — только в position fallback

Реализация: отдельный `CrystalAnchorSet` или флаг `skip_subsystem: bool` на Anchor.
Либо: отдельный файл не в subsystems[], а в `AnchorSet::crystal: Vec<Anchor>`.

**Когда:** Foundation Фаза 1 C6 (OBS-прогон кристалла). После SEED-TD-01 — boot-инъекция.

## axiom-experience (Store Optimization)

### STORE-TD-01 — Custom MetaSubsystemId (0x1100+)

**Где:** `crates/axiom-experience/src/meta_store.rs`

После STORE-OPT-01 MetaStore будет `[Option<MetaActivation>; 7]` (индекс = id.0 - 0x1001).
Это покрывает только стандартные мета-режимы 0x1001–0x1007.

Комментарий в коде "Пользовательские мета-режимы: 0x1100+" — архитектурный задел,
не реализованный и не запланированный нигде кроме этого комментария.

Когда/если понадобятся custom ID: добавить `custom: HashMap<MetaSubsystemId, MetaActivation>`
рядом с `standard: [Option<MetaActivation>; 7]`. activate/get/iter объединить оба источника.

**Когда:** только если появится реальный use-case для пользовательских мета-режимов.

## Документация и синхронизация

### DOCS-TD-01 — Синхронизировать workspace-документацию после Foundation Фазы 1

**Где:** `DEVELOPMENT_GUIDE.md`, `docs/architecture/AXIOM_Technical_Diagram.svg`, `docs/BLUEPRINT.md`

После Foundation Фазы 1 (axiom-seed, crystal C0, SEED-TD-01, C6) не обновлены:
- `DEVELOPMENT_GUIDE.md §Структура репозитория` — axiom-seed не упомянут
- `AXIOM_Technical_Diagram.svg` — axiom-seed не добавлен, FrameComposition C5Plus → C5/C6Meta/C7Reserve
- `DEVELOPMENT_GUIDE.md §Быстрый старт` — счётчик тестов устарел

**Когда:** перед следующей публичной демонстрацией или PR.

---

## Архитектурный долг — Foundation

### FOUND-TD-01 — L0→C0 composition bonds (суб-графемный уровень)

**Где:** `crates/axiom-agent/src/perceptors/`, `seeds/crystal_c0.yaml`, `config/anchors/writing/primitives.yaml`

Пропущен уровень абстракции: L0 (штрихи: dot/vline/hline/dslash/bslash/hook/arc) → C0 графемы.
Буква "А" собирается из двух диагоналей и горизонтали — это composition bonds L0→C0.
Crystal spec §2.5 это признаёт: "Связь графема↔штрихи — через composition bonds, не через геометрию."

Когда/если понадобится: добавить в axiom-seed компилятор composition bonds L0→C0.
Источник L0 позиций: config/anchors/writing/primitives.yaml (prim_dot, prim_vline, ...).

**Когда:** Seed Injection V1.1 или отдельный этап перед C2 визуальным перцептором.

### FOUND-TD-02 — Seed Injection V1.0: биграммная co-activation (C1 слой)

**Где:** `crates/axiom-agent/src/perceptors/text.rs`, `crates/axiom-config/src/anchor.rs`

Foundation Фаза 2 (генератор): grow-семена C1 (слоги/биграммы) на слое C1.
Механизм: когда два C0-символа встречаются рядом в тексте → инъекция токена C1
на позиции centroid(C0_a, C0_b) + смещение на глубину слоя C1.
Composition bond C0_a → C1_ab ← C0_b.

Ждёт: реализации FileIngester (INGEST-TD-01) для получения реального текстового потока
для тестирования биграммной плотности.

**Когда:** после INGEST-01 (файловый ввод), как Фаза 2b.

---

## Ввод данных и форматы

### INGEST-TD-01 — FileIngester + AxiomDataset формат

**Где:** `crates/axiom-agent/src/` (новый модуль `ingester/`), `docs/spec/`

Подробное описание: `docs/spec/Ingestion/INGESTION_V1_0.md` (нужно написать).
Краткое: см. `docs/spec/Ingestion/INGESTION_CONCEPT.md`.

Три независимых компонента:
1. AxiomDataset формат (.axiom.yaml) — схема для массовой инъекции
2. .md ридер — парсинг Markdown → чанки → TextPerceptor
3. CLI интеграция — команда `:load file.md` в axiom-agent
.pdf/.docx — optional features, отдельный этап (INGEST-TD-02).

**Когда:** следующий активный этап после записи этого долга.

### FOUND-TD-03 — Composition Rules V1.0 (абстракции и слои через формулы)

**Где:** `crates/axiom-runtime/` (ContextRecognizer или новый OverDomain компонент), `config/`

Абстракции не детектируются лексически — вычисляются структурно по глубине Frame.
Идея (chrnv + Opus, 2026-06-13): декларативные правила укладки C(n)→C(n+1) в конфиге:
  «если Frame composed_of N элементов глубины ≥ C(k) из разных подсистем → C(k+1)»
Один механизм на: абстракции, composite subsystems (Calculus=Math+Time), C6-мету.

Согласуется с: FrameCompositionStore, composite suspects (CR V6), кристальные слои C0–C7.
Спека: «Composition Rules V1.0». Не проектировать до FileIngester + Seed Injection C1.

**Когда:** после INGEST-01 и FOUND-TD-02 (когда система реально строит C1+ структуры).
