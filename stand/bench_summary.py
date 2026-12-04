#!/usr/bin/env python3
"""Сводка бенча человеческим языком: читает лог bench.sh, пишет .md рядом.

    python3 stand/bench_summary.py stand/reports/bench/<лог>.log
"""
import math, os, re, sys

# Изменение меньше порога считаем шумом: на ноутбуке с фоном ±10% — погода.
NOISE_PCT = 15.0

UNITS = {"ps": 1e-12, "ns": 1e-9, "µs": 1e-6, "us": 1e-6, "ms": 1e-3, "s": 1.0}

def secs(v, u): return float(v) * UNITS[u]

def human_time(s):
    for u, k in (("с", 1), ("мс", 1e-3), ("мкс", 1e-6), ("нс", 1e-9)):
        if s >= k: return f"{s / k:.3g} {u}"
    return f"{s / 1e-9:.3g} нс"

def human_rate(s):
    r = 1 / s
    for u, k in (("млрд", 1e9), ("млн", 1e6), ("тыс.", 1e3)):
        if r >= k: return f"{r / k:.3g} {u}/с"
    return f"{r:.3g}/с"

def parse(path):
    lines = open(path, encoding="utf-8", errors="replace").read().splitlines()
    head = [l[2:] for l in lines if l.startswith("# ")]
    res, name = [], None
    pat = re.compile(r"time:\s+\[([\d.]+) (\S+) ([\d.]+) (\S+) ([\d.]+) (\S+)\]")
    chg = re.compile(r"change:\s+\[([-+\d.]+)% ([-+\d.]+)% ([-+\d.]+)%\]\s+\(p = ([\d.]+)")
    changes = {}
    for l in lines:
        c = chg.search(l)
        if c and res:
            changes[len(res) - 1] = (float(c[2]), float(c[4]))
            continue
        m = pat.search(l)
        if m:
            before = l[:m.start()].strip()
            if before: name = before
            lo, med, hi = secs(m[1], m[2]), secs(m[3], m[4]), secs(m[5], m[6])
            if name: res.append((name, lo, med, hi))
            name = None
        elif l.strip() and not l.startswith(("#", " ", "Found", "Gnuplot", "Benchmarking", "Running", "Finished", "Compiling", "Лог:", "change:", "No change", "Performance", "Change within")):
            name = l.strip()
    return head, res, changes

def groups(res):
    """Замеры вида 'группа/.../N' — для проверки роста."""
    g = {}
    for name, lo, med, hi in res:
        m = re.match(r"(.*)/(\d+)$", name)
        if m: g.setdefault(m[1], []).append((int(m[2]), med))
    return {k: sorted(v) for k, v in g.items() if len(v) >= 3}

def verdict(points):
    (n0, t0), (n1, t1) = points[0], points[-1]
    if n0 == 0: (n0, t0) = points[1]
    k_n, k_t = n1 / n0, t1 / t0
    if k_t < 1.3: return "ровно — не зависит от размера (или упирается в лимит)"
    e = math.log(k_t) / math.log(k_n)  # показатель роста: 1 — линейно
    if 0.8 <= e <= 1.2:
        # полка в конце: рост остановился на последних точках
        tail = [t for _, t in points[-3:]]
        if max(tail) / min(tail) < 1.15 and points[-1][0] / points[-3][0] >= 4:
            return "⚠ росло линейно, потом полка — возможен тихий лимит"
        return "линейно"
    if e < 0.8:
        tail = [t for _, t in points[-3:]]
        if max(tail) / min(tail) < 1.15:
            return "⚠ росло, потом полка — возможен тихий лимит"
        return f"медленнее линейного (≈ n^{e:.2f})"
    return f"⚠ быстрее линейного (≈ n^{e:.2f})"

def change_note(change, lo, med, hi):
    """Что значит изменение с прошлого прогона, человеческими словами."""
    if change is None:
        return "— (первый прогон)"
    pct, p = change
    if (hi - lo) / med > 0.30:
        return f"{pct:+.0f}% · не верить: замер пляшет"
    if p > 0.05:
        return f"{pct:+.0f}% · без изменений"
    if abs(pct) < NOISE_PCT:
        return f"{pct:+.0f}% · шум"
    return f"{pct:+.0f}% · похоже на правду: " + ("медленнее" if pct > 0 else "быстрее")

def main(path):
    head, res, changes = parse(path)
    out = [f"# Сводка бенча", ""]
    out += [f"- {h}" for h in head if not h.startswith("  ") and not h.endswith(":")]
    bg = [h.strip() for h in head if h.startswith("  ")]
    if bg: out.append("- фон: " + ", ".join(bg))
    out += ["", "## Замеры", "", "| замер | время (медиана) | в секунду | разброс | с прошлого раза |", "|---|---|---|---|---|"]
    real = []
    for i, (name, lo, med, hi) in enumerate(res):
        spread = (hi - lo) / med * 100
        mark = " ⚠" if spread > 30 else ""
        note = change_note(changes.get(i), lo, med, hi)
        if "похоже на правду" in note:
            real.append(f"{name}: {note}")
        out.append(f"| {name} | {human_time(med)} | {human_rate(med)} | ±{spread / 2:.0f}%{mark} | {note} |")
    if changes:
        out += ["", "**Итог сравнения с прошлым прогоном:** " + ("; ".join(real) if real else f"настоящих изменений нет (всё в пределах шума ±{NOISE_PCT:.0f}% или замер пляшет).")]
    g = groups(res)
    if g:
        out += ["", "## Как растёт с размером", "", "| группа | от → до | время от → до | вывод |", "|---|---|---|---|"]
        for k, pts in g.items():
            out.append(f"| {k} | {pts[0][0]} → {pts[-1][0]} | {human_time(pts[0][1])} → {human_time(pts[-1][1])} | {verdict(pts)} |")
    out += ["", f"Разброс больше ±15% (⚠) — цифре верить с осторожностью: обычно мешает фон. Изменение меньше {NOISE_PCT:.0f}% считается шумом; «без изменений» — Criterion сам не уверен (p > 0.05).", ""]
    dst = os.path.splitext(path)[0] + ".md"
    open(dst, "w", encoding="utf-8").write("\n".join(out))
    print(f"Сводка: {dst}")

if __name__ == "__main__":
    main(sys.argv[1])
