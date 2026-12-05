// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2024-2026 Chernov Denys
//
// Бюджет памяти ядра и доли Сутры (docs/specs/spec-sutra-capacity.md §6–7).
// Файл `config/memory.yaml`; без файла — бюджет выключен, ёмкость Сутры — из
// `DomainConfig::factory_sutra`.

use std::path::Path;

/// Как задан бюджет.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BudgetSetting {
    /// Бюджета нет: давление памяти не считается, ёмкость Сутры фабричная.
    #[default]
    Off,
    /// Доступная память при старте минус запас (`MemoryBudget::auto`).
    Auto,
    /// Бюджет числом, байт.
    Bytes(u64),
}

/// Бюджет памяти и доли Сутры.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemoryConfig {
    /// Бюджет: auto, off или число.
    pub budget: BudgetSetting,
    /// Доля бюджета под токены Сутры, %.
    pub sutra_tokens_pct: u8,
    /// Доля бюджета под связи Сутры, %.
    pub sutra_links_pct: u8,
}

impl Default for MemoryConfig {
    fn default() -> Self {
        Self { budget: BudgetSetting::Off, sutra_tokens_pct: 20, sutra_links_pct: 40 }
    }
}

#[derive(serde::Deserialize)]
struct Raw {
    budget: Option<serde_yaml::Value>,
    sutra_tokens_pct: Option<u8>,
    sutra_links_pct: Option<u8>,
}

impl MemoryConfig {
    /// `config_dir/memory.yaml`; файла нет — значения по умолчанию (бюджет выключен).
    pub fn load(config_dir: &Path) -> Result<Self, String> {
        let path = config_dir.join("memory.yaml");
        match std::fs::read_to_string(&path) {
            Ok(text) => Self::parse(&text).map_err(|e| format!("{}: {e}", path.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(format!("{}: {e}", path.display())),
        }
    }

    /// Разбор текста: `budget: auto | off | <МБ>`, доли в процентах.
    pub fn parse(text: &str) -> Result<Self, String> {
        let raw: Raw = serde_yaml::from_str(text).map_err(|e| e.to_string())?;
        let d = Self::default();
        let budget = match raw.budget {
            None => d.budget,
            Some(serde_yaml::Value::String(s)) => match s.trim() {
                "auto" => BudgetSetting::Auto,
                "off" => BudgetSetting::Off,
                other => return Err(format!("budget: «{other}» — ждётся auto, off или число МБ")),
            },
            Some(serde_yaml::Value::Bool(false)) => BudgetSetting::Off,
            Some(serde_yaml::Value::Number(n)) => {
                let mb = n.as_u64().ok_or("budget: число МБ — целое неотрицательное")?;
                BudgetSetting::Bytes(mb * 1024 * 1024)
            }
            Some(_) => return Err("budget: ждётся auto, off или число МБ".into()),
        };
        let cfg = Self {
            budget,
            sutra_tokens_pct: raw.sutra_tokens_pct.unwrap_or(d.sutra_tokens_pct),
            sutra_links_pct: raw.sutra_links_pct.unwrap_or(d.sutra_links_pct),
        };
        if cfg.sutra_tokens_pct as u32 + cfg.sutra_links_pct as u32 > 100 {
            return Err("доли Сутры в сумме больше 100 %".into());
        }
        Ok(cfg)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_config_reads_auto_off_and_megabytes() {
        let c = MemoryConfig::parse("budget: auto\nsutra_tokens_pct: 20\nsutra_links_pct: 40\n").unwrap();
        assert_eq!(c, MemoryConfig { budget: BudgetSetting::Auto, sutra_tokens_pct: 20, sutra_links_pct: 40 });
        assert_eq!(MemoryConfig::parse("budget: off").unwrap().budget, BudgetSetting::Off);
        assert_eq!(MemoryConfig::parse("budget: 512").unwrap().budget, BudgetSetting::Bytes(512 << 20));
        assert_eq!(MemoryConfig::parse("{}").unwrap(), MemoryConfig::default());
        assert!(MemoryConfig::parse("budget: much").is_err());
        assert!(MemoryConfig::parse("sutra_tokens_pct: 70\nsutra_links_pct: 40").is_err());
    }

    #[test]
    fn missing_file_means_no_budget() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(MemoryConfig::load(dir.path()).unwrap(), MemoryConfig::default());
    }

    #[test]
    fn shipped_memory_yaml_is_valid() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../config");
        let c = MemoryConfig::load(&dir).unwrap();
        assert_eq!(c.budget, BudgetSetting::Auto);
    }
}
