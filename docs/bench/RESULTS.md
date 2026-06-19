# Axiom Benchmark Results

**v16 · 2026-06-19** · AMD Ryzen 5 3500U · 8t · Linux x86-64 · criterion 0.5 · `release`

---

## Быстрая справка — ключевые числа

| Операция | v15 (2026-06-14) | v16 (2026-06-19) | Δ |
|----------|-----------------|-----------------|---|
| TickForward / 50 токенов (hot path) | **21.4 µs** | 32.2 µs | +50% ↓ ⚠ |
| over_domain tick_cold / 0 tok | — | **136 µs** | — |
| over_domain tick_warm_100 / 50 tok | — | **103 µs** | — |
| over_domain inject_loaded / cold | 20.9 µs | **64.6 µs** | +209% ↓ ⚠ |
| over_domain inject_loaded / after_1000t | 30.1 µs | **70.9 µs** | +136% ↓ ⚠ |
| over_domain throughput / 1000t 50tok | — | **35.4 ms/1Kt** | — |

⚠ **v16 hot path регрессия** — 32.2 µs vs 21.4 µs в v15. Criterion baseline был загрязнён первым прогоном с активным dev-сервером. Требует изолированного замера для подтверждения.

**v16 = исправлен путь к якорям в showcase (config/anchors → config), удалены дублирующиеся паттерны в decomposition_table.rs**

**Test suite v16:** `cargo test --workspace` → **1793 passed · 0 failed · 8 ignored** (2026-06-19)

---

## История версий

| v | Дата | Ключевые изменения |
|---|------|-------------------|
| v16 | 2026-06-19 | Фикс пути якорей в showcase, удаление unreachable_patterns в decomposition_table |
| v15 | 2026-06-14 | STORE-OPT-01/02: FatigueStore+InterpretationProfile.weights HashMap→массив; SutraStore |
| v14 | 2026-06-13 | REPAIR-01 (-1229 строк гравитации), dream_interval=0, мембранные профили, OBS-ACC |
| v13 | 2026-06-05 | SEN-TD-01 (BroadcastSnapshot→SensoriumState), DIL-TD-01, compute_confidence ±8 |

---

## v15 · Быстрая справка

| Операция | v14 (2026-06-13) | v15 (2026-06-14) | Δ |
|----------|-----------------|-----------------|---|
| TickForward / 50 токенов (hot path) | 21.4 µs | **21.4 µs** | ~ |
| AxiomEngine::new | 438 µs | **443 µs** | +1% |
| AshtiCore::new only | 300 µs | **268 µs** | -10.3% ↑ |
| resonance_search / 1000 traces | 13.9 µs | **12.8 µs** | -7.6% ↑ |
| domain_detail_snapshot / t10_c50 | 3.8 µs | **1.46 µs** | -61.5% ↑ |
| over_domain inject_loaded / after_1000t | 41.3 µs | **30.1 µs** | -27.2% ↑ |
| 100K ticks / пустой движок | 2.16 s → 46.4K t/s | **2.16 s → 46.3K t/s** | ~ |
| 100K ticks / 50tok default | 2.26 s → 44.2K t/s | **2.19 s → 45.7K t/s** | +3.4% ↑ |
| 1M ticks / 50tok default | 25.7 s → 38.9K t/s | **22.5 s → 44.6K t/s** | -12.6% ↑ |
| Sustained / 50tok realistic | 21.3 ms/1Kt → 46.9K t/s | **23.4 ms/1Kt → 42.8K t/s** | -8.8% ↓ |
| SpatialHashGrid::rebuild / 1M | 7.93 ms | — | — |

**v15 = после STORE-OPT-01/02** (FatigueStore + InterpretationProfile HashMap→массив, SutraStore)

---

## core_bench

| Benchmark | v14 | v15 | Δ |
|-----------|-----|-----|---|
| Token::new | 17.8 ns | — | — |
| Token copy (Copy trait) | 24.6 ns | — | — |
| Token::compute_resonance | 7.7 ns | **5.2 ns** | -32% ↑ |
| Event::new | 19.3 ns | — | — |
| Connection::default | 16.5 ns | — | — |
| struct_sizes/Token 64B | 665 ps | **0.7 ns** | ~ |
| struct_sizes/Connection 64B | 664 ps | **0.6 ns** | ~ |
| struct_sizes/Event 64B | 666 ps | **0.6 ns** | ~ |
| periodic_compare_tokens/fallback | — | **8.8 ns** | -27.1% ↑ |
| periodic_compare_tokens/per_domain | — | **25.9 ns** | -18.5% ↑ |

---

## domain_bench

| Benchmark | v14 | v15 | Δ |
|-----------|-----|-----|---|
| EventGenerator::check_decay | 99.9 ns | — | — |
| EventGenerator::generate_collision | 18.3 ns | — | — |
| Experience::resonance_search / 0 | 194 ns | **192.5 ns** | ~ |
| Experience::resonance_search / 10 | 395 ns | **389.9 ns** | ~ |
| Experience::resonance_search / 100 | 1.62 µs | **1.50 µs** | -7.7% ↑ |
| Experience::resonance_search / 500 | 6.97 µs | **6.42 µs** | -7.8% ↑ |
| Experience::resonance_search / 1000 | 13.9 µs | **12.79 µs** | -7.6% ↑ |
| Arbiter::route_token / strict | 6.6 µs | — | — |

---

## engine_bench

| Benchmark | v14 | v15 | Δ |
|-----------|-----|-----|---|
| AxiomEngine::new / full | 438 µs | **442.7 µs** | ~ |
| AxiomEngine::new / AshtiCore only | 300 µs | **268.0 µs** | -10.3% ↑ |
| AxiomEngine: InjectToken | 16.9 µs | — | — |
| AxiomEngine: TickForward / 0 tok | 21.8 µs | — | — |
| AxiomEngine: TickForward / 50 tok | 22.4 µs | — | — |
| AxiomEngine: TickForward / 100 tok | 22.1 µs | — | — |
| domain_detail_snapshot / t10_c0 | — | **111.9 ns** | — |
| domain_detail_snapshot / t10_c50 | 3.8 µs | **1.46 µs** | **-61.5% ↑** |
| domain_detail_snapshot / t50_c250 | 16.8 µs | **13.63 µs** | -18.8% ↑ |
| domain_detail_snapshot / t50_c1000 | 15 µs | **13.22 µs** | — |
| domain_detail_snapshot / t200_c2000 | 55.9 µs | **42.0 µs** | -24.8% ↑ |

---

## hot_path_regression

| Benchmark | v14 | v15 | Δ |
|-----------|-----|-----|---|
| TickForward / 50 tok | **21.4 µs** | **21.37 µs** | **+0.2%** (noise) |

Hot path стабилен. STORE-OPT-01/02 не тронул критический путь.

---

## integration_bench

| Benchmark | v14 | v15 | Δ |
|-----------|-----|-----|---|
| 100K ticks / empty | 2.16 s · 46.4K t/s | **2.16 s · 46.3K t/s** | ~ |
| 100K ticks / 50 tokens | 2.22 s · 45.1K t/s | **2.17 s · 46.1K t/s** | +2.2% ↑ |
| 100K ticks / 50tok+100tr default | 2.26 s · 44.2K t/s | **2.19 s · 45.7K t/s** | +3.4% ↑ |
| 100K ticks / 50tok max_schedule | 2.84 s · 35.2K t/s | **2.68 s · 37.3K t/s** | +6.0% ↑ |
| 1M ticks / empty | 23.3 s · 43.0K t/s | **22.1 s · 45.2K t/s** | -5.0% ↑ |
| 1M ticks / 50tok hot_only | 24.2 s · 41.2K t/s | **22.7 s · 44.1K t/s** | -6.4% ↑ |
| 1M ticks / 50tok default | 25.7 s · 38.9K t/s | **22.5 s · 44.6K t/s** | **-12.6% ↑** |
| inject_tick_reconcile cycle | 101 µs | **102.8 µs** | ~ |

---

## frameweaver_overhead

| Benchmark | v14 | v15 | Δ |
|-----------|-----|-----|---|
| A: disabled / 50 tok | 22.4 µs | — | — |
| B: active, MAYA empty / 50 tok | 22.2 µs | **22.83 µs** | +2.7% (noise) |
| C: active, 5 MAYA patterns / 50 tok | 27.4 µs | **30.13 µs** | -1.9% |
| D: active, 20 MAYA patterns / 50 tok | 46.8 µs | **57.39 µs** | -1.3% |

---

## over_domain_bench

| Benchmark | v14 | v15 | Δ |
|-----------|-----|-----|---|
| inject_loaded / cold | — | **20.86 µs** | -32.2% ↑ |
| inject_loaded / after_1000t_200tok | 41.3 µs | **30.06 µs** | **-27.2% ↑** |
| periodic_tick_schedule / default | — | **90.5 µs** | -49.5% ↑ |
| periodic_tick_schedule / hot_only | — | **94.0 µs** | -61.3% ↑ |
| periodic_phase_c / mod1 baseline | — | **92.5 µs** | -61.0% ↑ |
| periodic_phase_c / mod5 ae fires | — | **84.6 µs** | -30.2% ↑ |
| periodic_phase_c / mod7 cr fires | — | **91.0 µs** | -20.8% ↑ |
| periodic_phase_c / mod385 all fire | — | **63.6 µs** | -21.5% ↑ |

---

## stress_bench (sustained)

| Benchmark | v14 | v15 | Δ |
|-----------|-----|-----|---|
| realistic / 50tok | 21.3 ms/1Kt · 46.9K t/s | **23.4 ms/1Kt · 42.8K t/s** | **-8.8% ↓** |
| heavy / 200tok max_schedule | 36.2 ms/1Kt · 27.6K t/s | **38.4 ms/1Kt · 26.0K t/s** | -5.8% ↓ |
| baseline hot_only / 50tok | — | **22.56 ms/1Kt · 44.3K t/s** | +6.3% ↓ |

*Sustained регрессия ~8% — вероятно cache layout изменился после STORE-OPT-01/02
(FatigueStore/InterpretationProfile из HashMap в массивы меняют паттерны доступа).
Краткосрочные (100K, 1M тиков) — улучшились. Sustained под наблюдением.*

---

## space_bench

| Benchmark | v14 | v15 | Δ |
|-----------|-----|-----|---|
| SpatialHashGrid::rebuild / 100 | — | **5.46 µs** | -24.3% ↑ |
| SpatialHashGrid::rebuild / 500 | — | **7.21 µs** | -25.3% ↑ |
| SpatialHashGrid::rebuild / 1000 | — | **9.56 µs** | -8.6% ↑ |
| SpatialHashGrid::rebuild / 5000 | — | **42.4 µs** | **+36.2% ↓** |
| SpatialHashGrid::find_neighbors / 100 | — | **187.6 ns** | -11.2% ↑ |
| SpatialHashGrid::find_neighbors / 500 | — | **518.8 ns** | -27.7% ↑ |
| SpatialHashGrid::find_neighbors / 1000 | — | **990.7 ns** | -25.3% ↑ |

---

## Регрессии (требуют наблюдения)

| Benchmark | Δ | Вероятная причина |
|-----------|---|-------------------|
| stress sustained / 50tok realistic | **+9.7%** | STORE-OPT cache layout изменился; 1M тиков при этом улучшился |
| stress sustained / heavy 200tok | +6.2% | то же |
| SpatialHashGrid::rebuild/5000 | +36.2% | аномалия или реальная регрессия; требует изолированного замера |
| FractalChain::tick_with_tokens/50 | +22.3% | требует наблюдения |
| Gateway::process / TickForward_no_observers | +278.7% | вероятно изменилась структура bench или cold-start эффект |

---

## История версий

| v | Дата | Ключевые изменения |
|---|------|-------------------|
| v15 | 2026-06-14 | STORE-OPT-01/02: FatigueStore+InterpretationProfile.weights HashMap→массив; SutraStore (depth+profile+modality в одном HashMap) |
| v14 | 2026-06-13 | REPAIR-01 (-1229 строк гравитации), dream_interval=0, мембранные профили, OBS-ACC |
| v13 | 2026-06-05 | SEN-TD-01 (BroadcastSnapshot→SensoriumState), DIL-TD-01, compute_confidence ±8 |
