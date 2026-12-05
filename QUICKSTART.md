# AXIOM Quick Start

Axiom — библиотека (Rust workspace), без UI и без агентского слоя. Внешний код говорит с ядром через порт (`crates/axiom-port`).

## Требования

- Linux
- Rust 1.75+

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

## Сборка и тесты

```bash
git clone https://github.com/dchrnv/axiom.git
cd axiom

cargo test --workspace   # 1657 тестов, 3 отложены (2026-12-06)
cargo build --release
```

Тест `axiom-neural` `test_infer_time_reasonable` — замер времени; на медленной машине в release может не уложиться в порог.

## Команды just

```bash
just check          # тесты + clippy
just test <crate>   # тесты одного крейта
just bench          # бенчмарки (axiom-bench)
just build-release
```

## Стенд

Стенд прогоняет корпуса через порт и пишет отчёт текстом в `stand/reports/`. Корпуса в репозитории не хранятся — путь к файлу передаётся в команде.

```bash
cargo run --release -p axiom-stand -- a <файлы…>                  # Аксиом на сырых корпусах
cargo run --release -p axiom-stand -- b <файлы…>                  # axmg → Аксиом
cargo run --release -p axiom-stand -- c                           # локальная модель (LM Studio)
cargo run --release -p axiom-stand -- d stand/questions/zaitsev.yaml <файлы…>   # модель + подсказка из памяти
```

Настройки — `stand/stand.yaml`, бюджет памяти — `config/memory.yaml`. Все команды и ключи — [stand/PASSPORT.md](stand/PASSPORT.md).

## Дальше

- Состояние ремонта — [STATUS.md](STATUS.md), [docs/specs/plan-axmone.md](docs/specs/plan-axmone.md), [docs/specs/repair-journal.md](docs/specs/repair-journal.md)
- Порт — [crates/axiom-port/PASSPORT.md](crates/axiom-port/PASSPORT.md)
- Правила разработки — [DEVELOPMENT_GUIDE.md](DEVELOPMENT_GUIDE.md) (версия 2026-06, до ремонта)
- Старая документация (эталон) — `docs/archive/`
