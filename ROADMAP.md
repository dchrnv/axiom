# Axiom Roadmap

**Версия:** 83.0
**Дата:** 2026-06-14

---

## Текущее состояние

```
axiom-core → axiom-arbiter → axiom-domain → axiom-runtime
                                                    ↑
axiom-config → axiom-genome → axiom-frontier    axiom-persist
axiom-space → axiom-shell → axiom-heartbeat         ↑
axiom-ucl → axiom-upo                          axiom-agent (axiom-cli)
axiom-corpus  axiom-neural  axiom-seed              ↑
                                               axiom-broadcasting
```

**1807 тестов (all features), TEST-TD-01 (DEFERRED).**

---

## Следующие задачи

### CORPUS-TD-01 — Реальный текстовый корпус

**Цель:** 50–200 реальных текстов на подсистему для OBS-прогонов и накопления training_data.jsonl.

**Фаза 1 — Формат и загрузчик (axiom-corpus)**

- `CorpusDir`: новый тип в axiom-corpus — директория + `corpus.yaml` дескриптор
  ```yaml
  name: writing_real
  subsystem: writing          # ожидаемая подсистема
  inject_every: 30
  texts_dir: texts/           # .txt файлы рядом с corpus.yaml
  ```
- `RealCorpusLoader::load(path) → Vec<CorpusEntry>` — читает все .txt из texts_dir
- Регистрация в axiom-corpus рядом с существующими `corpus_showcase.yaml` и др.
- `ObsRunner` подхватывает новый тип без изменений (если `CorpusEntry` тот же)

**Фаза 2 — Тексты**

Минимальный стартовый набор (по 5–10 текстов на подсистему):
- `writing/` — эссе, рецензии, стиль, нарратив
- `mathematics/` — статьи с формулами, задачи, доказательства
- `logic/` — философские тексты, аргументация, дедукция
- `time/` — хроники, расписания, темпоральные нарративы
- `values/` — этические дискуссии, ценностные суждения
- `morality/` — моральные дилеммы, Хайдт, нормативные тексты

**Фаза 3 — OBS-прогон и верификация**

- `config/obs/corpus_real.yaml` — прогон по всем реальным текстам
- Цель: выявить реальную точность TextPerceptor (100% на синтетике ≠ дикий текст)
- Начало накопления training_data.jsonl (нужно ≥10K примеров для NEURAL-TD-01)

---

### INJECT-TD-01 — Seed Library + Injection Tool

**Цель:** структурированные «семена» C0→C5+ для предварительного заполнения SUTRA.

**Фаза 1 — Seed Library (YAML)**

Формат `seeds/<subsystem>_<level>.yaml`:
```yaml
subsystem: writing
level: C1
tokens:
  - anchor: writing_metaphor   # якорь из primitives.yaml
    mass: 100
    temperature: 180
    inject_order: 1
```
Стартовые файлы: `writing_c1.yaml`, `mathematics_c0.yaml`, `logic_c1.yaml`.

**Фаза 2 — SeedLoader в axiom-seed**

- `SeedFile` — десериализация YAML
- `SeedLoader::load(path) → Vec<UclCommand>` — конвертация в InjectToken команды
- Позиция берётся из `AnchorSet.crystal_position(anchor_name)`

**Фаза 3 — CLI команда `:inject-seed`**

- `axiom-agent`: `:inject-seed seeds/writing_c1.yaml [--dry]`
- Реализация через существующий `handle_meta_mutate`

**Фаза 4 — OBS интеграция**

- `corpus.yaml`: поле `seed_file: seeds/writing_c1.yaml` — инжектируется перед прогоном
- `ObsRunner`: если `seed_file` указан → load + inject перед основным циклом

---

## Не в активном плане

---

## Не в активном плане

- **FOUND-TD-02** — Seed Injection C1 полная (Seed Compiler подключение). См. DEFERRED.
- **FOUND-TD-03** — Composition Rules V1.0 (абстракции через декларативные формулы). После C1 устоялся.
- **OBS-MON-01/02** — Мониторинг трасс и activity dynamics. См. DEFERRED.md.
- **COMP-01** — Vital Signs окно (Companion). См. DEFERRED.md.
- **V7-D: SubsystemExport/Import** — обмен подсистемами между инстансами.
- **V8** — Axiogenesis through Dilemmas. После 6+ месяцев реальной работы.
- **Neural Integration Этап 2** — AudioPerceptor, Speech Commands, Vision. После обучения модели.
- **Neural Integration Этап 3** — ультразвук, расширенный STT. После этапа 2.

---

## Принципы

- **STATUS.md** — только факты, завершённые этапы
- **ROADMAP.md** — только планы, удалять выполненное
- **DEFERRED.md** — технический долг и отложенные задачи
- **Правила разработки:** [DEVELOPMENT_GUIDE.md](DEVELOPMENT_GUIDE.md)
