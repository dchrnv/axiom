// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2024-2026 Chernov Denys
//
// Тест-страж паспортов модулей (AXMONE, сквозное правило).
// Шаблон: docs/templates/PASSPORT.md.
//
// Взялись за модуль — вписываем его сюда. Страж проверяет:
//   1. паспорт есть;
//   2. в нём есть обязательные поля и разделы;
//   3. каждый тест из таблицы «Обещания» существует в коде модуля.

use std::fs;
use std::path::{Path, PathBuf};

/// (паспорт, папка с кодом модуля) — пути от корня репозитория.
const MODULES: &[(&str, &str)] = &[
    (
        "crates/axiom-runtime/src/sutra_registry/PASSPORT.md",
        "crates/axiom-runtime/src/sutra_registry",
    ),
    ("stand/PASSPORT.md", "stand/src"),
    (
        "crates/axiom-runtime/src/receiving/PASSPORT.md",
        "crates/axiom-runtime/src/receiving",
    ),
    ("crates/axiom-port/PASSPORT.md", "crates/axiom-port/src"),
];

const REQUIRED: &[&str] = &[
    "**Версия:**",
    "**Статус:**",
    "## Кто он",
    "## Что принимает",
    "## Что отдаёт",
    "## Чего не делает",
    "## Обещания",
];

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("корень репозитория")
        .to_path_buf()
}

fn rust_sources(dir: &Path, out: &mut String) {
    for entry in fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display())) {
        let path = entry.unwrap().path();
        if path.is_dir() {
            rust_sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push_str(&fs::read_to_string(&path).unwrap());
            out.push('\n');
        }
    }
}

/// Имена тестов из таблицы «Обещания»: последняя часть пути в `обратных кавычках`
/// во втором столбце.
fn promised_tests(passport: &str) -> Vec<String> {
    let section = passport
        .split("## Обещания")
        .nth(1)
        .unwrap_or("")
        .split("\n## ")
        .next()
        .unwrap_or("");
    section
        .lines()
        .filter(|l| l.starts_with('|'))
        .filter_map(|l| l.trim_end_matches('|').rsplit('|').next())
        .filter_map(|cell| {
            let cell = cell.trim();
            let inner = cell.strip_prefix('`')?.strip_suffix('`')?;
            Some(inner.rsplit("::").next()?.to_string())
        })
        .collect()
}

#[test]
fn every_listed_module_has_a_valid_passport() {
    let root = repo_root();
    let mut problems = Vec::new();

    for &(passport_path, src_dir) in MODULES {
        let Ok(passport) = fs::read_to_string(root.join(passport_path)) else {
            problems.push(format!("{passport_path}: паспорта нет"));
            continue;
        };
        for field in REQUIRED {
            if !passport.contains(field) {
                problems.push(format!("{passport_path}: нет «{field}»"));
            }
        }
        let tests = promised_tests(&passport);
        if tests.is_empty() {
            problems.push(format!("{passport_path}: в «Обещаниях» нет ни одного теста"));
        }
        let mut code = String::new();
        rust_sources(&root.join(src_dir), &mut code);
        for t in tests {
            if !code.contains(&format!("fn {t}(")) {
                problems.push(format!("{passport_path}: обещан тест `{t}`, а в {src_dir} его нет"));
            }
        }
    }

    assert!(problems.is_empty(), "\n{}\n", problems.join("\n"));
}

#[test]
fn promised_tests_parser_reads_the_table() {
    let p = "## Обещания\n| обещание | тест |\n|---|---|\n| раз | `a::tests::one` |\n| два | `two` |\n\n## Открыто\n| x | `not_this` |\n";
    assert_eq!(promised_tests(p), vec!["one".to_string(), "two".to_string()]);
}
