// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2024-2026 Chernov Denys
//
// AXMONE: бюджет памяти приёмной (docs/specs/spec-receiving.md §7,
// docs/specs/spec-sutra-capacity.md §6). Приёмная знает пределы железа, чтобы
// не стать причиной зависания всей модели.

/// Бюджет памяти: сколько памяти системы ядру можно занять с момента старта.
/// Давление — какая доля бюджета уже съедена (кем угодно: ядром или соседями).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemoryBudget {
    /// Доступная память системы при старте, байт.
    pub start_available: u64,
    /// Бюджет, байт.
    pub budget: u64,
}

/// Минимальный запас в режиме `auto` — 2 ГиБ (не больше половины доступного).
pub const AUTO_MIN_RESERVE: u64 = 2 * 1024 * 1024 * 1024;

impl MemoryBudget {
    /// `auto`: доступное при старте минус запас — четверть доступного, не меньше
    /// 2 ГиБ, но не больше половины доступного (на малом устройстве запас в 2 ГиБ
    /// съел бы весь бюджет). [предложение]
    pub fn auto(available: u64) -> Self {
        let reserve = (available / 4).max(AUTO_MIN_RESERVE).min(available / 2);
        Self { start_available: available, budget: available - reserve }
    }

    /// Бюджет числом.
    pub fn fixed(start_available: u64, budget: u64) -> Self {
        Self { start_available, budget }
    }

    /// Давление в процентах: сколько бюджета съедено с момента старта. 100 и
    /// выше — бюджет исчерпан. Пустой бюджет — сразу 100.
    pub fn pressure_pct(&self, available_now: u64) -> u32 {
        if self.budget == 0 {
            return 100;
        }
        let eaten = self.start_available.saturating_sub(available_now) as u128;
        (eaten * 100 / self.budget as u128).min(u32::MAX as u128) as u32
    }
}

/// Доступная память системы (`MemAvailable` из `/proc/meminfo`), байт.
/// `None` — не Linux или строки нет: давление памяти тогда не считается.
pub fn read_mem_available() -> Option<u64> {
    let text = std::fs::read_to_string("/proc/meminfo").ok()?;
    parse_mem_available(&text)
}

fn parse_mem_available(meminfo: &str) -> Option<u64> {
    let line = meminfo.lines().find(|l| l.starts_with("MemAvailable:"))?;
    let kib: u64 = line.split_whitespace().nth(1)?.parse().ok()?;
    Some(kib * 1024)
}

#[cfg(test)]
mod tests {
    use super::*;

    const GIB: u64 = 1024 * 1024 * 1024;

    #[test]
    fn auto_keeps_a_quarter_but_at_least_two_gib_and_at_most_half() {
        assert_eq!(MemoryBudget::auto(16 * GIB).budget, 12 * GIB, "четверть");
        assert_eq!(MemoryBudget::auto(4 * GIB).budget, 2 * GIB, "не меньше 2 ГиБ");
        assert_eq!(MemoryBudget::auto(GIB).budget, GIB / 2, "не больше половины");
    }

    #[test]
    fn pressure_is_the_eaten_share_of_the_budget() {
        let b = MemoryBudget::fixed(10 * GIB, 4 * GIB);
        assert_eq!(b.pressure_pct(10 * GIB), 0);
        assert_eq!(b.pressure_pct(12 * GIB), 0, "память освободилась — давления нет");
        assert_eq!(b.pressure_pct(8 * GIB), 50);
        assert_eq!(b.pressure_pct(6 * GIB), 100);
        assert_eq!(b.pressure_pct(5 * GIB), 125);
        assert_eq!(MemoryBudget::fixed(GIB, 0).pressure_pct(GIB), 100, "пустой бюджет");
    }

    #[test]
    fn mem_available_is_read_from_meminfo() {
        let text = "MemTotal:       16000000 kB\nMemFree:  100 kB\nMemAvailable:    8000000 kB\n";
        assert_eq!(parse_mem_available(text), Some(8_000_000 * 1024));
        assert_eq!(parse_mem_available("MemTotal: 1 kB\n"), None);
    }
}
