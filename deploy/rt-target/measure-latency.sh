#!/usr/bin/env bash
# Scheduling latency on the real-time target PC with cyclictest, idle and under load.
#
#   bash measure-latency.sh <out-dir> [duration per run, default 10m] [phases: idle,load (default) | idle | load]
#
# Runs as the normal user (needs the 'realtime' group from setup-1-root.sh).
# Every CPU gets a SCHED_FIFO 95 thread with a 1 ms period. --laptop keeps
# cyclictest from pinning /dev/cpu_dma_latency to 0, so deep C-states stay in play
# and the numbers show the machine as configured. The load runs with default
# affinity, which leaves isolated CPUs alone; the summary marks those CPUs.
# See ADR-078.
set -euo pipefail

OUT=${1:?output directory}
DUR=${2:-10m}
PHASES=${3:-idle,load}
mkdir -p "$OUT"

{
  uname -rv
  cat /proc/cmdline
  echo "isolated: $(cat /sys/devices/system/cpu/isolated)"
  cat /sys/devices/system/cpu/cpufreq/policy0/scaling_governor
  swapon --show --noheadings
  date -Is
} > "$OUT/system.txt"

latency() {
  cyclictest --mlockall --smp --priority=95 --interval=1000 \
    --histogram=2000 --histfile="$OUT/$1.hist" --duration="$DUR" --quiet --laptop \
    > "$OUT/$1.txt" 2>&1
}

summarize() {
  python3 - "$OUT/$1.hist" "$(cat /sys/devices/system/cpu/isolated)" <<'EOF'
import sys
rows, maxes, over = [], None, None
for line in open(sys.argv[1]):
    if line.startswith('# Max Latencies:'):
        maxes = [int(v) for v in line.split(':')[1].split()]
    elif line.startswith('# Histogram Overflows:'):
        over = [int(v) for v in line.split(':')[1].split()]
    elif line[:1].isdigit():
        rows.append([int(v) for v in line.split()])
isolated = set()
for part in filter(None, sys.argv[2].split(',')):
    lo, _, hi = part.partition('-')
    isolated.update(range(int(lo), int(hi or lo) + 1))
def p999(counts, overflow):
    total = sum(counts) + overflow
    need, seen = total * 0.999, 0
    for us, n in enumerate(counts):
        seen += n
        if seen >= need:
            return us
    return '>2000'
print(f"{'cpu':>4} {'iso':>3} {'p99.9 us':>9} {'max us':>7} {'overflow':>9}")
for c in range(len(rows[0]) - 1):
    mark = 'rt' if c in isolated else ''
    print(f"{c:>4} {mark:>3} {p999([r[c+1] for r in rows], over[c]):>9} {maxes[c]:>7} {over[c]:>9}")
EOF
}

if [[ $PHASES == *idle* ]]; then
  echo "== idle ($DUR)"
  latency idle
  summarize idle | tee "$OUT/idle.summary" || true
fi

if [[ $PHASES == *load* ]]; then
  echo "== load ($DUR): cpu, memory, disk, sockets on the non-isolated CPUs"
  mkdir -p /data/build/stress
  stress-ng --cpu 16 --vm 4 --vm-bytes 4G --hdd 2 --temp-path /data/build/stress \
    --sock 2 --timeout "$DUR" --quiet &
  STRESS=$!
  latency load
  wait "$STRESS" || true
  rm -rf /data/build/stress
  summarize load | tee "$OUT/load.summary" || true
fi

touch "$OUT/done"
