# AXIOM Workspace — команды проверки и сборки
# Использование: just <команда>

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

# Все бенчмарки
bench:
    cargo bench -p axiom-bench

# Билд всего workspace
build:
    cargo build --workspace

# Билд в release
build-release:
    cargo build --workspace --release

# Очистка
clean:
    cargo clean
