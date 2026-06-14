# Axiom Roadmap

**Версия:** 82.0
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

**1797 тестов (all features), TEST-TD-01 (DEFERRED).**

---

## Следующие задачи

### STORE-OPT-01 — HashMap→массив для bounded-хранилищ (активная задача)

**Где:** `crates/axiom-experience/src/`

- `SubsystemId::index() -> usize` + `ALL_SUBSYSTEMS: [SubsystemId; 9]` в `types.rs` — фундамент для всего
- `FatigueStore`: `HashMap<SubsystemId, SubsystemFatigue>` → `[SubsystemFatigue; 9]`
- `InterpretationProfile.weights`: `HashMap<SubsystemId, u8>` → `[u8; 9]`
- `MetaStore`: `HashMap<MetaSubsystemId, MetaActivation>` → `[Option<MetaActivation>; 7]`
- Обновить `FatigueStore::apply_to_weights` сигнатуру под новый тип weights
- Custom MetaSubsystemId (0x1100+) → DEFERRED (STORE-TD-01)

### STORE-OPT-02 — per-sutra консолидация (после OPT-01)

Объединить AxialStore + SutraDepthStore + InterpretationProfileStore +
ModalityStore + shell_registry в один `HashMap<u32, SutraRecord>`.
Один lookup вместо пяти, лучшая cache locality.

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
