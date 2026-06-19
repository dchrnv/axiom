# AXIOM Workspace — команды проверки и сборки
# Использование: just <команда>

# Запуск (production: axiom-node раздаёт dist/ на :8080)
run:
    ./run.sh

# Запуск в dev-режиме (axiom-node :8080 + npm run dev :5173)
dev:
    ./run.sh --dev

# Сборка + запуск (принудительная пересборка axiom-node и axiom-web)
run-build:
    ./run.sh --build

# Полная проверка workspace
check:
    cargo test --workspace
    cargo clippy --workspace -- -D warnings

# Тест конкретного crate
test crate:
    cargo test -p {{crate}}

# Все тесты
test-all:
    cargo test --workspace

# Clippy для всего workspace
clippy:
    cargo clippy --workspace -- -D warnings

# Проверка size assertions
size-check:
    cargo test --workspace -- size_assertion

# Showcase: OBS 1M тиков + бенчи → showcase/SHOWCASE.md
showcase:
    ./scripts/showcase.sh

# Только бенчмарки (без OBS)
showcase-bench:
    ./scripts/showcase.sh --bench-only

# Только OBS (без бенчей)
showcase-obs:
    ./scripts/showcase.sh --obs-only

# OBS на синтетическом corpus (быстрая проверка точности подсистем)
obs-synthetic:
    AXIOM_CORPUS=config/obs/corpus_showcase.yaml ./scripts/showcase.sh --obs-only

# Диагностический прогон на смешанном corpus (corpus_mixed.yaml)
obs-mixed:
    AXIOM_CORPUS=config/obs/corpus_mixed.yaml ./scripts/showcase.sh --obs-only

# Все бенчмарки
bench:
    cargo bench -p axiom-bench

# Визуализация графа зависимостей
deps-graph:
    ./tools/visualize_deps.sh

# Проверка циклических зависимостей
deps-check:
    ./tools/check_deps.sh

# Билд всего workspace
build:
    cargo build --workspace

# Билд в release
build-release:
    cargo build --workspace --release

# Очистка
clean:
    cargo clean
