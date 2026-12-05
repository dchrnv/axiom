// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2024-2026 Chernov Denys
//
// AXMONE КТ1: ключи источников для реестра Сутры и единственная FNV-1a на
// `axiom-runtime`.
//
// Номер `sutra_id` выдаёт только реестр Сутры уровня (`sutra_registry`) по паре
// (вид источника, ключ). Здесь — как каждый источник строит свой ключ. Старые
// формулы «ключ → номер» (шаг 1) удалены на шаге 5, когда ловушка внизу
// позеленела. См. docs/specs/spec-kt1-identity.md.

/// FNV-1a, 64 бита — единственная копия на `axiom-runtime` (КТ1, шаг 4).
///
/// Два шага подмешивания:
/// - `bytes` — классический FNV-1a, по байту;
/// - `word` — число целиком за один шаг (так исторически хешируются наборы
///   номеров и поля токена). На 64 битах совпадений это не даёт; беда старой
///   формулы концов связей была в обрезке до 28 бит, а не в способе.
#[derive(Clone, Copy)]
pub(crate) struct Fnv1a(u64);

impl Fnv1a {
    const OFFSET: u64 = 0xcbf29ce484222325;
    const PRIME: u64 = 0x100000001b3;

    pub(crate) fn new() -> Self {
        Fnv1a(Self::OFFSET)
    }

    pub(crate) fn bytes(mut self, bytes: &[u8]) -> Self {
        for &b in bytes {
            self = self.word(b as u64);
        }
        self
    }

    pub(crate) fn word(self, w: u64) -> Self {
        Fnv1a((self.0 ^ w).wrapping_mul(Self::PRIME))
    }

    pub(crate) fn finish(self) -> u64 {
        self.0
    }
}

/// FNV-1a по байтам — ключ источника для реестра Сутры.
pub(crate) fn fnv1a64(bytes: &[u8]) -> u64 {
    Fnv1a::new().bytes(bytes).finish()
}

/// Ключ якоря из конфига для реестра Сутры: хеш устойчивого имени `<scope>:<name>`.
/// scope — `layer:<n>` / `domain:<n>` / `subsystem`; name — `id` якоря, а если он пуст — `word`.
/// Номер больше не зависит от порядка загрузки (раньше слоевые и доменные якоря
/// получали номер события).
pub(crate) fn anchor_key(scope: &str, anchor: &axiom_config::Anchor) -> u64 {
    let name = if anchor.id.is_empty() { &anchor.word } else { &anchor.id };
    fnv1a64(format!("{scope}:{name}").as_bytes())
}

/// Ключ активной дилеммы для реестра Сутры: lineage_hash и вид сигнала (A/B/C) вместе.
/// Три сигнала считают lineage_hash разными функциями — вид сигнала в ключе не даёт
/// им совпасть случайно.
pub(crate) fn dilemma_key(lineage_hash: u64, signal: u8) -> u64 {
    let mut bytes = [0u8; 9];
    bytes[..8].copy_from_slice(&lineage_hash.to_le_bytes());
    bytes[8] = signal;
    fnv1a64(&bytes)
}

/// Ключ точки роли для реестра (вид RolePoint, КТ1 шаг 3в): домен и три
/// координаты упакованы в 64 бита без хеша, поэтому разные точки всегда
/// дают разные ключи.
pub(crate) fn role_point_key(domain_id: u16, pos: [i16; 3]) -> u64 {
    (domain_id as u64) << 48
        | (pos[0] as u16 as u64) << 32
        | (pos[1] as u16 as u64) << 16
        | (pos[2] as u16 as u64)
}

/// Ключ копии кадра при развёртке в другой домен (`UnfoldFrame`, вид `Frame`):
/// lineage_hash кадра, смешанный с номером домена — у копии в каждом домене свой номер.
pub(crate) fn unfold_copy_key(lineage_hash: u64, target_domain: u16) -> u64 {
    lineage_hash ^ (target_domain as u64).wrapping_mul(0x9e3779b97f4a7c15)
}

#[cfg(test)]
mod fnv_tests {
    use super::{fnv1a64, Fnv1a};

    /// Эталонные значения FNV-1a 64 (из описания алгоритма).
    #[test]
    fn fnv1a64_matches_reference_vectors() {
        assert_eq!(fnv1a64(b""), 0xcbf29ce484222325);
        assert_eq!(fnv1a64(b"a"), 0xaf63dc4c8601ec8c);
        assert_eq!(fnv1a64(b"foobar"), 0x85944171f73967e8);
        // по байтам и по шагам — одно и то же
        assert_eq!(Fnv1a::new().bytes(b"foo").bytes(b"bar").finish(), fnv1a64(b"foobar"));
    }
}

#[cfg(test)]
mod role_point_key_tests {
    use super::role_point_key;

    #[test]
    fn role_point_key_is_lossless() {
        let k = role_point_key(105, [-1, 0, 32767]);
        assert_eq!(k >> 48, 105);
        assert_eq!((k >> 32) as u16 as i16, -1);
        assert_eq!((k >> 16) as u16 as i16, 0);
        assert_eq!(k as u16 as i16, 32767);
        // соседние точки и соседние домены не сливаются
        assert_ne!(role_point_key(105, [1, 0, 0]), role_point_key(105, [0, 1, 0]));
        assert_ne!(role_point_key(105, [0, 0, 0]), role_point_key(106, [0, 0, 0]));
        assert_ne!(role_point_key(105, [-1, 0, 0]), role_point_key(105, [0, -1, 0]));
    }
}

/// ЛОВУШКА КТ1 — проверяет настоящую выдачу: все источники уровня берут номер у
/// одного реестра Сутры через те же функции ключей, что и движок. Красной была на
/// шагах 1–4 (источники делили одно 32-битное пространство без разграничения),
/// позеленела на шаге 5.
#[cfg(test)]
mod kt1_trap {
    use super::*;
    use crate::sutra_registry::{SharedSutraRegistry, SourceKind};
    use std::collections::HashMap;

    /// Детерминированный «хэш» для синтетических ключей (splitmix64).
    fn mix(mut x: u64) -> u64 {
        x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
        x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        x ^ (x >> 31)
    }

    fn subsystem_anchor(i: u64) -> axiom_config::Anchor {
        axiom_config::Anchor {
            id: format!("anchor-{i}"),
            word: String::new(),
            aliases: Vec::new(),
            tags: Vec::new(),
            position: [0; 3],
            shell: [0; 8],
            description: String::new(),
            layer: Default::default(),
        }
    }

    /// Все источники номеров уровня, каждый на своих ключах, — через реестр.
    /// Ключ — то, что источник считает «тем же самым»: тот же ключ обязан давать
    /// тот же номер, разные ключи — разные номера.
    fn issue(reg: &SharedSutraRegistry, source: &str, i: u64) -> u32 {
        // Соль на источник: разные источники хэшируют разные вещи.
        let salt = source.bytes().fold(0u64, |a, b| a.wrapping_mul(31).wrapping_add(b as u64));
        let h = mix(i ^ mix(salt));
        let (kind, key) = match source {
            "anchor" => (SourceKind::Anchor, anchor_key("subsystem", &subsystem_anchor(i))),
            "frame" => (SourceKind::Frame, h),
            "unfold" => (SourceKind::Frame, unfold_copy_key(h, 101 + (i % 8) as u16)),
            "dilemma_a" => (SourceKind::Dilemma, dilemma_key(h, b'A')),
            "dilemma_b" => (SourceKind::Dilemma, dilemma_key(h, b'B')),
            "dilemma_c" => (SourceKind::Dilemma, dilemma_key(h, b'C')),
            "resolved" => (SourceKind::Frame, h),
            "tension" => (SourceKind::Tension, i + 1),
            "role_link" => (
                SourceKind::RolePoint,
                role_point_key(
                    101 + (i % 8) as u16,
                    [(i % 2000) as i16, ((i / 2000) % 2000) as i16, (i / 4_000_000) as i16],
                ),
            ),
            "event" => (SourceKind::External, i + 1),
            _ => unreachable!(),
        };
        reg.register(kind, key)
    }

    const SOURCES: [&str; 10] = [
        "anchor", "frame", "unfold", "dilemma_a", "dilemma_b", "dilemma_c", "resolved",
        "tension", "role_link", "event",
    ];

    /// Тот же ключ → тот же номер.
    #[test]
    fn same_key_same_id() {
        let reg = SharedSutraRegistry::new();
        for s in SOURCES {
            for i in 0..1000 {
                assert_eq!(issue(&reg, s, i), issue(&reg, s, i), "{s}: номер для ключа {i} не стабилен");
            }
        }
    }

    /// ЛОВУШКА КТ1. Разные (источник, ключ) никогда не получают один номер.
    #[test]
    fn distinct_keys_never_share_id() {
        const N: u64 = 100_000;
        let reg = SharedSutraRegistry::new();
        let mut owner: HashMap<u32, (&str, u64)> = HashMap::new();
        let mut clashes: HashMap<(&str, &str), (u64, u32)> = HashMap::new();
        for s in SOURCES {
            for i in 0..N {
                let id = issue(&reg, s, i);
                assert_ne!(id, 0, "{s}: номер 0 зарезервирован под «нет номера»");
                match owner.get(&id) {
                    Some(&(s0, i0)) if (s0, i0) != (s, i) => {
                        clashes.entry((s0, s)).or_insert((0, id)).0 += 1;
                    }
                    Some(_) => {}
                    None => {
                        owner.insert(id, (s, i));
                    }
                }
            }
        }
        if !clashes.is_empty() {
            let mut report: Vec<String> = clashes
                .iter()
                .map(|((a, b), (n, id))| format!("  {a} × {b}: {n} совпадений, напр. {id:#010x}"))
                .collect();
            report.sort();
            panic!(
                "одинаковые sutra_id у разных сущностей ({N} ключей на источник):\n{}",
                report.join("\n")
            );
        }
        // номера плотные: ровно столько, сколько разных сущностей
        assert_eq!(reg.len(), owner.len());
    }
}
