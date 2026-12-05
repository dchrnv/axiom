# Axiom Roadmap

**Версия:** 85.0
**Дата:** 2026-12-06

---

## Текущее состояние

Идёт ремонт (AXMONE). Сделано: КТ0, КТ1, ёмкость Сутры, приёмная, сон, порт, стенд (прогоны A–D). Подробности — [STATUS.md](STATUS.md), план — [docs/specs/plan-axmone.md](docs/specs/plan-axmone.md).

```
axiom-core → axiom-arbiter → axiom-domain → axiom-runtime → axiom-port → stand
                                                    ↑
axiom-config → axiom-genome → axiom-frontier    axiom-persist
axiom-space → axiom-shell → axiom-heartbeat
axiom-ucl → axiom-upo
axiom-neural  axiom-seed  axiom-bench
```

**1657 тестов (2026-12-06).**

---

## Следующие задачи

- **КТ2 — домены и октаэдр.** Роли доменов, оси октаэдра, сверка физики доменов с архивом (трение расходится в 8 из 10 доменов, гравитации и остывания в коде нет) — `docs/specs/plan-axmone.md`, КТ2.
- **Прогон E стенда** — модель + axmg + Аксиом.
- **Прогон D, продолжение:** Сутра как фильтр кусков для окна; слияние соседних окон.

## Открыто

- Как Аксиому помнить разовые факты: сон переносит в Сутру повторяющееся, факт в корпусе встречается один раз.
- Рост реестра; отказ на неизвестную часть; промоция кадров ткача.
- Очередь приёмной, проверка диска, сохранение раз в N событий — `docs/specs/spec-receiving.md` §6–7.
- Время и события, шов с axmg, фокус внимания — `docs/specs/plan-axmone.md`.

## Не в активном плане

Задачи, отложенные до ремонта (FOUND-TD-*, OBS-MON-*, COMP-01, V7-D, V8, Neural Integration этапы 2–3), — в [DEFERRED.md](DEFERRED.md). Пересматриваются после ремонта: часть описывает удалённые слои.

---

## Принципы

- **STATUS.md** — только факты, завершённые этапы
- **ROADMAP.md** — только планы, удалять выполненное
- **DEFERRED.md** — технический долг и отложенные задачи
- **Правила разработки:** [DEVELOPMENT_GUIDE.md](DEVELOPMENT_GUIDE.md)
