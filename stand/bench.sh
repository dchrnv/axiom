#!/usr/bin/env bash
# Бенчи Аксиома с записью лога в файл — чтобы не копировать вывод руками.
#
#   ./stand/bench.sh                 все бенчи
#   ./stand/bench.sh stress_bench    один бенч (имя файла из crates/axiom-bench/benches без .rs)
#   ./stand/bench.sh engine_bench --warm-up-time 1 --measurement-time 2   быстрее, грубее
#
# Лог: stand/reports/bench/<дата-время>-<бенч>.log (в консоль вывод идёт как обычно)
# и рядом сводка человеческим языком: тот же путь, .md.
set -o pipefail
cd "$(dirname "$0")/.." || exit 1

name="${1:-all}"; shift || true
stamp="$(date +%Y-%m-%d-%H-%M)"
log="stand/reports/bench/${stamp}-${name}.log"
mkdir -p stand/reports/bench

{
  echo "# бенч: ${name}   дата: $(date '+%Y-%m-%d %H:%M %Z')"
  echo "# процессор: $(grep -m1 'model name' /proc/cpuinfo | cut -d: -f2- | xargs)"
  echo "# ядер: $(nproc)   память: $(free -h | awk '/^Mem:/{print $2}')"
  echo "# фон (самые тяжёлые процессы по CPU):"
  ps -eo pcpu,comm --sort=-pcpu | sed -n '2,6p' | sed 's/^/#   /'
  echo
} > "$log"

if [ "$name" = "all" ]; then
  cargo bench -p axiom-bench -- "$@" 2>&1 | grep -v -E '^(warning|\s+(-->|\||=|[0-9]+ \|)|[0-9]+ \||\.\.\.)' | tee -a "$log"
else
  cargo bench -p axiom-bench --bench "$name" -- "$@" 2>&1 | grep -v -E '^(warning|\s+(-->|\||=|[0-9]+ \|)|[0-9]+ \||\.\.\.)' | tee -a "$log"
fi

echo
echo "Лог: $log"
python3 stand/bench_summary.py "$log" || echo "(сводку собрать не удалось — нужен python3)"
