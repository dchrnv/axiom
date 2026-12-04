# AXIOM Quick Start

Axiom — библиотека (Rust workspace), без UI и без агентского слоя.

## Требования

- Linux (Arch рекомендуется)
- Rust 1.75+

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

## Сборка и тесты

```bash
git clone https://github.com/dchrnv/axiom.git
cd axiom

cargo test --workspace   # 1545 тестов, 0 failures (2026-12-04)
cargo build --release
```

## Команды just

```bash
just check          # тесты + clippy
just test <crate>   # тесты одного крейта
just bench          # бенчмарки (axiom-bench)
just build-release
```

## Дальше

- Структура и принципы — [DEVELOPMENT_GUIDE.md](DEVELOPMENT_GUIDE.md)
- Состояние ремонта — [STATUS.md](STATUS.md), [docs/specs/repair-journal.md](docs/specs/repair-journal.md)
- Старая документация (эталон) — `docs/archive/`
