// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2024-2026 Chernov Denys
//
// SeedLoader — загружает YAML-файл семян и конвертирует в Vec<UclCommand>.
//
// Семена — структурированные токены для предварительного заполнения SUTRA в порядке
// абстракции C0→C5+. Позиция каждого токена берётся из AnchorSet.
//
// Формат файла: seeds/<subsystem>_<level>.yaml
// Stable_id: 0x5000_0001+ (бит 30+28, не пересекается с text/vision/temporal/bigram).

use serde::Deserialize;
use axiom_config::AnchorSet;
use axiom_ucl::{OpCode, UclCommand};

const SUTRA_DOMAIN_ID: u16 = 100;

/// Один токен в seed-файле.
#[derive(Debug, Deserialize)]
pub struct SeedToken {
    /// Имя якоря из AnchorSet (например "writing_metaphor").
    pub anchor: String,
    /// Масса токена (1..255). Дефолт 100.
    #[serde(default = "default_mass")]
    pub mass: u8,
    /// Температура токена (1..255). Дефолт 180.
    #[serde(default = "default_temperature")]
    pub temperature: u8,
}

fn default_mass() -> u8 { 100 }
fn default_temperature() -> u8 { 180 }

/// YAML-файл семян.
#[derive(Debug, Deserialize)]
pub struct SeedFile {
    /// Целевая подсистема (для документации).
    pub subsystem: String,
    /// Уровень абстракции: C0, C1, ..., C5+ (для документации).
    pub level: String,
    #[serde(default)]
    pub description: String,
    pub tokens: Vec<SeedToken>,
}

/// Результат загрузки seed-файла.
pub struct SeedLoadResult {
    pub commands: Vec<UclCommand>,
    /// Якоря, для которых позиция не найдена в AnchorSet.
    pub missing_anchors: Vec<String>,
}

impl SeedFile {
    pub fn from_yaml(path: &std::path::Path) -> Result<Self, Box<dyn std::error::Error>> {
        let raw = std::fs::read_to_string(path)?;
        Ok(serde_yaml::from_str(&raw)?)
    }

    /// Конвертировать в UclCommand, используя позиции из AnchorSet.
    pub fn to_commands(&self, anchor_set: &AnchorSet) -> SeedLoadResult {
        let mut commands = Vec::new();
        let mut missing_anchors = Vec::new();

        for token in &self.tokens {
            if let Some(anchor) = anchor_set.get_by_id(&token.anchor) {
                let pos = [
                    anchor.position[0] as f32,
                    anchor.position[1] as f32,
                    anchor.position[2] as f32,
                ];
                let stable_id = seed_stable_id(&self.subsystem, &token.anchor);
                let cmd = build_seed_command(pos, token.mass, token.temperature, stable_id);
                commands.push(cmd);
            } else {
                missing_anchors.push(token.anchor.clone());
            }
        }

        SeedLoadResult { commands, missing_anchors }
    }
}

/// Загрузить seed-файл и вернуть UclCommands.
pub fn load_seed(
    path: &std::path::Path,
    anchor_set: &AnchorSet,
) -> Result<SeedLoadResult, Box<dyn std::error::Error>> {
    let seed = SeedFile::from_yaml(path)?;
    Ok(seed.to_commands(anchor_set))
}

/// Детерминированный stable_id для seed-токена.
/// Диапазон: 0x5000_0001+ (бит 30+28 установлен).
fn seed_stable_id(subsystem: &str, anchor: &str) -> u32 {
    let key = format!("{subsystem}:{anchor}");
    let h = fnv1a_hash(key.as_bytes());
    let id = (h & 0x0FFF_FFFF) as u32;
    (id | 0x5000_0000).max(0x5000_0001)
}

fn build_seed_command(pos: [f32; 3], mass: u8, temperature: u8, stable_id: u32) -> UclCommand {
    let mut cmd = UclCommand::new(OpCode::InjectToken, SUTRA_DOMAIN_ID as u32, 100, 0);
    // [0..2] target_domain_id
    cmd.payload[0..2].copy_from_slice(&(SUTRA_DOMAIN_ID as u16).to_le_bytes());
    // [2] token_type = 0
    cmd.payload[2] = 0;
    // [4..8] mass
    cmd.payload[4..8].copy_from_slice(&(mass as f32).to_le_bytes());
    // [8..20] position xyz
    cmd.payload[8..12].copy_from_slice(&pos[0].to_le_bytes());
    cmd.payload[12..16].copy_from_slice(&pos[1].to_le_bytes());
    cmd.payload[16..20].copy_from_slice(&pos[2].to_le_bytes());
    // [20..32] velocity = 0
    cmd.payload[20..32].fill(0);
    // [32..36] semantic_weight = 1.0
    cmd.payload[32..36].copy_from_slice(&1.0f32.to_le_bytes());
    // [36..40] temperature
    cmd.payload[36..40].copy_from_slice(&(temperature as f32).to_le_bytes());
    // [40..44] proposed_sutra_id
    cmd.payload[40..44].copy_from_slice(&stable_id.to_le_bytes());
    cmd
}

fn fnv1a_hash(data: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in data {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_seed_stable_id_deterministic() {
        let a = seed_stable_id("writing", "writing_metaphor");
        let b = seed_stable_id("writing", "writing_metaphor");
        assert_eq!(a, b);
    }

    #[test]
    fn test_seed_stable_id_range() {
        let id = seed_stable_id("math", "math_equation");
        assert!(id >= 0x5000_0001, "должен быть в диапазоне 0x5000_0001+");
        assert!(id <= 0x5FFF_FFFF, "не должен выходить за пределы диапазона");
    }

    #[test]
    fn test_seed_stable_id_unique() {
        let a = seed_stable_id("writing", "writing_metaphor");
        let b = seed_stable_id("writing", "writing_style");
        let c = seed_stable_id("mathematics", "math_equation");
        assert_ne!(a, b);
        assert_ne!(b, c);
    }

    #[test]
    fn test_seedfile_from_yaml() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.yaml");
        std::fs::write(&path, r#"
subsystem: writing
level: C1
tokens:
  - anchor: writing_metaphor
    mass: 100
    temperature: 180
  - anchor: writing_style
"#).unwrap();
        let seed = SeedFile::from_yaml(&path).unwrap();
        assert_eq!(seed.subsystem, "writing");
        assert_eq!(seed.level, "C1");
        assert_eq!(seed.tokens.len(), 2);
        assert_eq!(seed.tokens[0].mass, 100);
        assert_eq!(seed.tokens[1].mass, 100); // default
        assert_eq!(seed.tokens[1].temperature, 180); // default
    }

    #[test]
    fn test_build_seed_command_payload() {
        let pos = [1000.0f32, 2000.0f32, 3000.0f32];
        let cmd = build_seed_command(pos, 120, 200, 0x5000_0001);
        assert_eq!(cmd.opcode, OpCode::InjectToken as u16);
        let mass = f32::from_le_bytes(cmd.payload[4..8].try_into().unwrap());
        assert_eq!(mass, 120.0);
        let x = f32::from_le_bytes(cmd.payload[8..12].try_into().unwrap());
        assert_eq!(x, 1000.0);
    }
}
