# Axiom — Performance Overview

> **For those without context.** This is a snapshot of a cognitive engine written in Rust —
> observability runs, benchmarks, and organic text experiments. Hardware is a budget laptop.
> Updated 2026-06-14. Work in progress, documented honestly.

---

## What is Axiom?

A semantic processing engine. It takes text input, routes it through 8 specialized
semantic domains (ASHTI layer), consolidates in a synthesis layer (MAYA), and builds
experiential traces over time. Deterministic, no GPU, no external ML runtime at inference.

Written in Rust. Three people working on it: one human, two AI assistants (Claude Sonnet and Opus).

**Architecture at a glance:**

```
Text → TextPerceptor → SUTRA (input domain)
         ↓
    8 ASHTI domains  ←  semantic anchors (writing/math/music/logic/time/values/morality/abstractions)
         ↓
       MAYA          ←  consolidation + coherence scoring
         ↓
    EXPERIENCE       ←  resonance search, reflex hits, tension traces
         ↓
  Over-Domain Layer  ←  FrameWeaver, ContextRecognizer, AxialEvaluator, NeuralAdvisor, Arbiter
```

---

## Hardware

| | |
|---|---|
| CPU | AMD Ryzen 5 3500U (2019 mobile, 4c/8t) |
| RAM | 6 GiB |
| OS | Arch Linux, kernel 6.19.9 |
| Rust | 1.91.1 stable, `--release` |
| Bench tool | Criterion 0.5 |

---

## OBS Run — Synthetic Corpus (100% baseline)

**Corpus:** 19 entries, 8 subsystems, 200 000 ticks.

| Metric | Value |
|--------|-------|
| Subsystem detection | **100%** (7 600 / 7 600) |
| Experience traces | 8 (stable from tick ~10 000) |
| Dilemmas resolved | 8 |
| Reflex hits | 7 578 / 7 600 |
| Emergent depth O7 | 33 200 ★ |
| Avg coherence | 0.250 (expected — 8 diverse membrane profiles) |

The synthetic corpus is written to match the anchors exactly. 100% is the ceiling,
not the target.

---

## OBS Run — Real Text Corpus (first run, 2026-06-14)

**What changed:** we built a real corpus — 15 texts written as actual prose across
6 subsystems: writing (essays, narrative, rhetoric), mathematics (analysis, algebra,
combinatorics), logic (deduction, argumentation), time, values, morality. Plus two
organic texts (see below).

**Result: 96.5% per-text accuracy** on real prose that wasn't written to match anchors.

| Entry | Expected | Accuracy |
|-------|----------|---------|
| All writing texts (×3) | writing | ✓ 100% |
| All mathematics texts (×3) | mathematics | ✓ 100% |
| All logic texts (×2) | logic | ✓ 100% |
| All time texts (×2) | time | ✓ 100% |
| utilitarian, axiology | values | ✓ 100% |
| deontology, moral_dilemma | morality | ✓ 100% |
| haidt_foundations | morality | ~ 46% |
| Бхагавад-гита, Стихи 2025 | — | (no expected, see below) |

**haidt_foundations 46%:** Haidt's moral foundations framework straddles the values/morality
boundary by design — "справедливость" hits both `val_just` (values) and `m3_fair` (morality).
Structural ambiguity, not a bug.

**What failed first:** `deontology.txt` was placed in `values/` but its language ("долг",
"деонтология", "категорический императив") maps to morality anchors. Moved to `morality/`,
instant 100%. The corpus classification was wrong, not the engine.

---

## Organic Text Experiments (2026-06-14)

Two texts with no expected subsystem — tested as-is, no tuning.

### Стихи 2025 (poetry, 14 poems)

Original test (`docs/archive/Стихи 2025.md`), 200 rounds × 20 ticks, FileIngester + C1 bigrams.

| Metric | Value |
|--------|-------|
| Chunks | 146 |
| UCL commands/round | 5 689 (492 text + 5 197 C1 bigrams) |
| Experience traces (stable) | **887** |
| Match rate | **98.5%** |
| Tension | 0 throughout |

Subsystem detection (dry-run): writing=73, mathematics=39, time=17, music=3, logic=3.
mathematics=39 is not a typo — the poems contain structural mathematical thinking
("while(true)", geometric imagery, formal patterns).

*Note: previous run (before STORE-OPT-01/02) gave 971 traces. Dropped to 887 after
`FatigueStore` and `InterpretationProfile.weights` were converted from HashMap to fixed arrays.
Match rate unchanged at ≈98.5%. The weaker patterns get evicted slightly differently — quality preserved.*

### Бхагавад-гита (Russian translation, 2.7 MB)

First run. 10 rounds × 5 ticks (curtailed — 35× more commands than poetry).

| Metric | Value |
|--------|-------|
| Chunks | 1 326 |
| UCL commands/round | 199 522 (1 326 text + 191 795 C1 bigrams) |
| Experience traces (round 1) | **1 000** (buffer full immediately) |
| Match rate | **98.3%** |
| Tension | **193 121 ↔ 0** alternating every round |

The tension oscillation is the most interesting result. Every round the Gita creates
~193K dilemmas (≈146 per chunk), DREAM resolves all of them in 5 ticks, next round
creates them again. The poetry produces zero tension. This is the DilemmaDetector
reading cognitive conflict that is structurally embedded in the text:
dharma vs duty, action vs inaction, time vs eternity.

**Practical note:** 191K C1 bigrams/round makes multi-round runs impractical.
For regular use, the Gita needs to be run without C1 bigrams or with a much lower
injection rate. Still figuring out the right approach.

---

## Neural Integration — ReactivationDepth Model

**Status: infrastructure complete, model untrained.**

A 1D-CNN depth advisor is built and integrated. It reads ActivityTrace ring buffers,
runs FFT over subsystem activation patterns, and predicts which octants need reactivation.

```
Architecture: Conv1D(9→32, k=3) → Conv1D(32→64, k=5) → GAP → Linear(64→32)
              → Linear(32→8) [depth weights] + Linear(32→1)+Sigmoid [confidence]
Input:        9 subsystems × 171 FFT features = 1 539 float32
Parameters:   ~13K
Inference:    pure Rust (rustfft + ndarray), zero alloc, 1ms timeout
```

**Current mode: Rule-based** (fallback). The neural path exists but has no trained weights.

**What's needed to activate Neural mode:**
1. ≥10K training examples in `obs_out/training_data.jsonl`
   (written every 200 ticks during OBS runs — accumulating now)
2. Python/torch distillation script: teacher (rule-based) → student weights
3. Export to `models/reactivation_depth.bin` (bincode format, load_from_bin() ready)
4. Wire in ConfidenceCalibrator (implemented, not connected — NEURAL-TD-03)

**What the training data looks like:**
```json
{"tick": 200, "features": [0.12, -0.34, ...1539 floats...],
 "reactivation_weights": [0.8, 0.1, 0.0, 0.9, 0.2, 0.0, 0.1, 0.0],
 "teacher_confidence": 0.72, "meta": {"dominant_subsystem": 1, ...}}
```

The rule-based teacher outputs which octants are "shallow" and need reactivation.
The neural student learns to predict this from FFT activity patterns.

We don't know yet if this will work better than the rule-based advisor.
We'll find out when we have enough data to train.

---

## Store Architecture (STORE-OPT-01/02, 2026-06-14)

Two data structure refactors landed this session:

**STORE-OPT-01:** `FatigueStore` and `InterpretationProfile.weights` converted from
`HashMap<SubsystemId, _>` to fixed arrays `[_; 9]`. Bounded structures don't need
hash lookups — O(1) index via `SubsystemId::index()`.

**STORE-OPT-02:** `SutraDepthStore + InterpretationProfileStore + ModalityStore`
merged into a single `SutraStore` with `HashMap<u32, SutraRecord>`. Three lookups
by sutra_id became one.

**What's planned next (DEFERRED):**

- **STORE-OPT-03:** SoA inside FatigueStore — `[SubsystemFatigue{load,debt};9]` → two
  separate `[f32;9]` arrays. `apply_to_weights` then reads only 36 bytes instead of 72.

- **STORE-OPT-04:** SoA column layout for SutraStore weights — instead of
  `HashMap<u32, SutraRecord{weights:[u8;9]}>`, keep per-subsystem columns `Vec<u8>`.
  `dominant_primary()` becomes a SIMD scan. Worth doing before the store grows to
  thousands of entries, not after.

---

## Benchmarks

`cargo bench -p axiom-bench`, Criterion 0.5, median values, v14 (2026-06-13).

### Hot path

| Operation | Time | vs baseline |
|-----------|------|------------|
| TickForward / 50 tokens | **21.4 µs** | -11.7% |
| InjectToken | **16.9 µs** | -63% |
| AxiomEngine::new | **438 µs** | -59% |
| resonance_search / 1K traces | **13.9 µs** | -72% |
| Token::new | **17.8 ns** | -75% |

### Integration throughput (100 000 ticks)

| Config | Throughput |
|--------|-----------|
| Empty engine | **46 400 tick/s** |
| 50 tokens | **45 100 tick/s** |
| 50 tok + 100 traces | **44 200 tick/s** |
| 50 tok, all subsystems scheduled | **35 200 tick/s** |

### Sustained stress

```
realistic_engine_50tok: 46 900 tick/s  (+57% vs baseline)
```

---

## Test suite

```
cargo test --workspace --all-features
→ 1 816 tests, 0 failed  (2026-06-14)
```

---

## What we don't know yet

- Real TextPerceptor accuracy on diverse wild text (beyond the 15 texts we have)
- Whether the neural depth advisor will outperform rule-based once trained
- How the system behaves with thousands of Frame-anchors (SoA work is prep for this)
- The Gita tension phenomenon: is 193K dilemmas/round a feature or something to manage

---

*Reproducible: `cargo bench -p axiom-bench` · `cargo run --release -p axiom-observe`*
*OBS Real: `./target/release/axiom-observe config/obs/corpus_real.yaml obs_out config/anchors`*
