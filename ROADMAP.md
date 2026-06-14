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

Нет активного плана. STORE-OPT-01/02 завершены (2026-06-14).

Варианты на выбор:
- **CORPUS-TD-01** — реальный текстовый корпус (разблокирует нейронку + OBS-MON)
- **NEURAL-TD-02** — маленький (~1 час): мисматч формата training(3024) vs INPUT_SIZE(1539)
- **INJECT-TD-01** — seed library + injection tool (после CORPUS-TD-01)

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
