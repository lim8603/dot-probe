#!/usr/bin/env bash
# Scheduling latency on the real-time target PC with cyclictest, idle and under load.
#
#   bash measure-latency.sh <out-dir> [duration per run, default 10m] [phases: idle,load (default) | idle | load]
#
# Runs as the normal user (needs the 'realtime' group from setup-1-root.sh).
# Every online CPU gets a SCHED_FIFO 95 thread, all with a 1 ms period. Once CPUs
# are isolated, processes start with only the housekeeping CPUs allowed, so
# cyclictest is widened to all online CPUs with taskset. --laptop keeps cyclictest
# from pinning /dev/cpu_dma_latency to 0, so deep C-states stay in play and the
# numbers show the machine as configured. The load runs with default affinity,
# which leaves isolated CPUs alone; the summary marks those CPUs.
# See ADR-078.
set -euo pipefail

OUT=${1:?output directory}
DUR=${2:-10m}
PHASES=${3:-idle,load}
ONLINE=$(cat /sys/devices/system/cpu/online)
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
  # --distance=0: without it each thread's period is 0.5 ms longer than the last.
  taskset -c "$ONLINE" cyclictest --mlockall --smp --priority=95 --interval=1000 --distance=0 \
    --histogram=2000 --histfile="$OUT/$1.hist" --duration="$DUR" --quiet --laptop \
    > "$OUT/$1.txt" 2>&1
}

summarize() {
  python3 - "$OUT/$1.hist" "$(cat /sys/devices/system/cpu/isolated)" "$ONLINE" <<'EOF'
import sys
rows, maxes, over = [], None, None
for line in open(sys.argv[1]):
    if line.startswith('# Max Latencies:'):
        maxes = [int(v) for v in line.split(':')[1].split()]
    elif line.startswith('# Histogram Overflows:'):
        over = [int(v) for v in line.split(':')[1].split()]
    elif line[:1].isdigit():
        rows.append([int(v) for v in line.split()])
def cpu_list(text):
    cpus = []
    for part in filter(None, text.strip().split(',')):
        lo, _, hi = part.partition('-')
        cpus.extend(range(int(lo), int(hi or lo) + 1))
    return cpus
isolated = set(cpu_list(sys.argv[2]))
# Histogram column N is the N-th CPU cyclictest was allowed to run on.
cpus = cpu_list(sys.argv[3])
if len(cpus) != len(rows[0]) - 1:
    sys.exit(f"histogram has {len(rows[0]) - 1} CPU columns, expected {len(cpus)} ({sys.argv[3]})")
def p999(counts, overflow):
    total = sum(counts) + overflow
    need, seen = total * 0.999, 0
    for us, n in enumerate(counts):
        seen += n
        if seen >= need:
            return us
    return '>2000'
print(f"{'cpu':>4} {'iso':>3} {'samples':>8} {'p99.9 us':>9} {'max us':>7} {'overflow':>9}")
for c, cpu in enumerate(cpus):
    counts = [r[c+1] for r in rows]
    mark = 'rt' if cpu in isolated else ''
    print(f"{cpu:>4} {mark:>3} {sum(counts) + over[c]:>8} {p999(counts, over[c]):>9} {maxes[c]:>7} {over[c]:>9}")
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
