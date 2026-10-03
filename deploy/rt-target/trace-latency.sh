#!/usr/bin/env bash
# Find what delays real-time threads on the real-time target PC (ADR-078, TASK-195 P6).
# Guide: .cowork/04_implementation/rt_target_pc_guide.md
#
#   sudo bash trace-latency.sh <out-dir> [duration per phase, default 10m] [stop threshold us, default 300]
#
# Phases 2 and 3 repeat measure-latency.sh with rtla timerlat (same 1 ms period,
# SCHED_FIFO 95, every CPU, same load, cpu_dma_latency left alone), so the
# numbers line up with the cyclictest runs and add the IRQ / thread split.
#   1. hwnoise, no load: stalls the kernel cannot see (firmware, SMI, hardware)
#   2. timerlat histogram, no load
#   3. timerlat histogram, load
#   4. timerlat auto analysis, load: stops at the first wakeup later than the
#      threshold and names its cause (at most one phase long)
set -euo pipefail

OUT=${1:?output directory}
DUR=${2:-10m}
THRESHOLD=${3:-300}
USER_NAME=${SUDO_USER:?run through sudo so the results belong to the invoking user}

mkdir -p "$OUT"
cd "$OUT"
{
  uname -rv
  cat /proc/cmdline
  cat /sys/devices/system/cpu/cpufreq/policy0/scaling_governor
  date -Is
} > system.txt

load_start() {
  mkdir -p /data/build/stress
  stress-ng --cpu 16 --vm 4 --vm-bytes 4G --hdd 2 --temp-path /data/build/stress \
    --sock 2 --timeout "$DUR" --quiet &
  STRESS=$!
}

load_stop() {
  kill "$STRESS" 2>/dev/null || true
  wait "$STRESS" 2>/dev/null || true
  rm -rf /data/build/stress
}

histogram() {
  rtla timerlat hist -P f:95 -d "$DUR" -E 2000 -b 1 --no-aa > "$1.hist" 2>&1 || true
  python3 - "$1.hist" <<'EOF' | tee "$1.summary"
import sys
cols, rows, stats = None, [], {}
for line in open(sys.argv[1]):
    f = line.split()
    if not f:
        continue
    if f[0] == 'Index':
        cols = f[1:]
    elif f[0].isdigit() and cols:
        rows.append([int(v) for v in f])
    elif f[0].endswith(':') and cols and f[0][:-1] in ('count', 'min', 'avg', 'max', 'over'):
        stats[f[0][:-1]] = f[1:]
if not cols:
    sys.exit('no histogram in ' + sys.argv[1])
def p999(c):
    counts = [r[c + 1] for r in rows]
    total = sum(counts) + int(stats['over'][c])
    seen = 0
    for us, n in zip((r[0] for r in rows), counts):
        seen += n
        if seen >= total * 0.999:
            return us
    return '>2000'
print(f"{'cpu':>4} {'thr p99.9':>9} {'thr max':>8} {'irq max':>8} {'overflow':>9}")
for c, name in enumerate(cols):
    if name.startswith('Thr-'):
        irq = cols.index('IRQ-' + name[4:])
        print(f"{int(name[4:]):>4} {p999(c):>9} {stats['max'][c]:>8} {stats['max'][irq]:>8} {stats['over'][c]:>9}")
EOF
}

echo "== [1/4] hardware noise, no load ($DUR)"
rtla hwnoise -d "$DUR" -q > hwnoise.txt 2>&1 || echo "hwnoise failed (see hwnoise.txt)"
cat hwnoise.txt

echo "== [2/4] timerlat histogram, no load ($DUR)"
histogram idle

echo "== [3/4] timerlat histogram, load ($DUR)"
load_start
histogram load
load_stop

echo "== [4/4] timerlat auto analysis, load, until a ${THRESHOLD} us wakeup (at most $DUR)"
load_start
rtla timerlat top -P f:95 -a "$THRESHOLD" -d "$DUR" -q > cause.txt 2>&1 || true
load_stop
cat cause.txt

touch done
chown -R "$USER_NAME:$USER_NAME" "$OUT"
