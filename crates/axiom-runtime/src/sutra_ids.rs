// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2024-2026 Chernov Denys
//
// AXMONE КТ1, шаг 1: все места, где рождается sutra_id, собраны в одном файле.
//
// Формулы перенесены ДОСЛОВНО из прежних мест (engine.rs, subsystem_gravity.rs,
// orchestrator.rs, weavers/frame.rs, context_recognizer/dilemma/detector.rs,
// context_recognizer/dilemma_store.rs). Поведение не изменено.
//
// На следующих шагах КТ1 эти функции переключатся на реестр Сутры,
// и тест-ловушка внизу станет зелёным. См. docs/specs/spec-kt1-identity.md.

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

/// [КТ1 шаг 3: больше не вызывается движком — номер якоря выдаёт реестр; формула
/// оставлена для ловушки до шага 5.]
/// Якорь из конфига (subsystem anchor). Было: engine.rs `fnv1a_anchor_id`
/// и копия в subsystem_gravity.rs.
///
/// Диапазон: 0x8000_0001..=0xFFFF_FFFF (старший бит установлен).
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn anchor_id(id: &str) -> u32 {
    let h = fnv1a64(id.as_bytes());
    let low = (h & 0x7FFF_FFFF) as u32;
    0x8000_0000 | if low == 0 { 1 } else { low }
}

/// Кадр, найденный ткачом (FrameWeaver). Было: `FrameWeaver::proposed_id_from_hash`.
/// Нижние 32 бита lineage_hash, не 0.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn frame_anchor_id(hash: u64) -> u32 {
    let low = (hash & 0xFFFF_FFFF) as u32;
    if low == 0 {
        1
    } else {
        low
    }
}

/// Активная дилемма, сигнал A (ValueConflict). Было: detector.rs, префикс 0x4000_0000.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn dilemma_signal_a_id(lineage_hash: u64) -> u32 {
    ((lineage_hash >> 32) as u32) | 0x4000_0000
}

/// Активная дилемма, сигнал B (стресс). Было: detector.rs, префикс 0x5000_0000.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn dilemma_signal_b_id(lineage_hash: u64) -> u32 {
    ((lineage_hash >> 32) as u32) | 0x5000_0000
}

/// Активная дилемма, сигнал C (corpus callosum). Было: detector.rs, префикс 0x6000_0000.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn dilemma_signal_c_id(lineage_hash: u64) -> u32 {
    ((lineage_hash >> 32) as u32) | 0x6000_0000
}

/// Разрешённая дилемма, кристаллизация в EXPERIENCE. Было: dilemma_store.rs,
/// префикс 0x8000_0000.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn resolved_dilemma_id(lineage_hash: u64) -> u32 {
    ((lineage_hash >> 32) as u32) | 0x8000_0000
}

/// След напряжения после разрешения дилеммы (TensionTrace). Было: engine.rs.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn tension_trace_id(created_at: u64) -> u32 {
    (created_at as u32).wrapping_add(0xD000_0001).max(1)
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

/// Конец связи роли ASHTI в MAYA (orchestrator). Было: orchestrator.rs
/// `domain_position_hash`. Старая формула, оставлена для ловушки до шага 5.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn role_link_target_id(domain_id: u16, pos: [i16; 3]) -> u32 {
    let h = pos
        .iter()
        .fold(Fnv1a::new().word(domain_id as u64), |h, &v| h.word(v as u16 as u64))
        .finish();
    let id = (h & 0x0FFF_FFFF) as u32;
    if id == 0 { 1 } else { id }
}

// Ещё два источника были в engine.rs: счётчик движка sutra_id = event_id для слоевых
// и доменных якорей и для токенов без предложенного номера, и номер, присланный
// снаружи в InjectToken.reserved[0..4]. КТ1 шаг 3: якоря и внешние токены получают
// номер у реестра (виды Anchor / External), чтение reserved[0..4] закрыто.
// Ловушка пока проверяет старые формулы и счётчик («event»); переписывается на шаге 5.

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

#[cfg(test)]
mod kt1_trap {
    use super::*;
    use std::collections::HashMap;

    /// Детерминированный «хэш» для синтетических ключей (splitmix64).
    fn mix(mut x: u64) -> u64 {
        x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
        x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        x ^ (x >> 31)
    }

    /// Все источники номеров, каждый на своих ключах.
    /// Ключ — то, что источник считает «тем же самым»: тот же ключ обязан давать
    /// тот же номер, разные ключи — разные номера.
    fn issue(source: &str, i: u64) -> u32 {
        // Соль на источник: разные источники хэшируют разные вещи.
        let salt = source.bytes().fold(0u64, |a, b| a.wrapping_mul(31).wrapping_add(b as u64));
        let h = mix(i ^ mix(salt));
        match source {
            "anchor" => anchor_id(&format!("anchor-{i}")),
            "frame" => frame_anchor_id(h),
            "dilemma_a" => dilemma_signal_a_id(h),
            "dilemma_b" => dilemma_signal_b_id(h),
            "dilemma_c" => dilemma_signal_c_id(h),
            "resolved" => resolved_dilemma_id(h),
            "tension" => tension_trace_id(i + 1),
            "role_link" => role_link_target_id(
                101 + (i % 8) as u16,
                [(i % 2000) as i16, ((i / 2000) % 2000) as i16, (i / 4_000_000) as i16],
            ),
            "event" => (i + 1) as u32,
            _ => unreachable!(),
        }
    }

    const SOURCES: [&str; 9] = [
        "anchor", "frame", "dilemma_a", "dilemma_b", "dilemma_c", "resolved", "tension",
        "role_link", "event",
    ];

    /// Тот же ключ → тот же номер. Это свойство уже есть и должно сохраниться.
    #[test]
    fn same_key_same_id() {
        for s in SOURCES {
            for i in 0..1000 {
                assert_eq!(issue(s, i), issue(s, i), "{s}: номер для ключа {i} не стабилен");
            }
        }
    }

    /// ЛОВУШКА КТ1. Разные (источник, ключ) никогда не получают один номер.
    ///
    /// Сейчас КРАСНЫЙ: источники делят одно 32-битное пространство без
    /// разграничения. Включается (снимается ignore) в конце КТ1, когда номера
    /// выдаёт реестр Сутры.
    ///
    /// Запуск вручную: cargo test -p axiom-runtime kt1_trap -- --ignored
    #[test]
    #[ignore = "КТ1: красный, пока номера не выдаёт реестр Сутры"]
    fn distinct_keys_never_share_id() {
        const N: u64 = 100_000;
        let mut owner: HashMap<u32, (&str, u64)> = HashMap::new();
        let mut clashes: HashMap<(&str, &str), (u64, u32)> = HashMap::new();
        for s in SOURCES {
            for i in 0..N {
                let id = issue(s, i);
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
    }
}
