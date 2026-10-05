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
# Each run also counts SMIs (firmware stops every CPU at once, out of the kernel's
# sight) when perf may count system-wide - quiet-for-measure.sh allows it until the
# next reboot - and pages written to swap.
# See ADR-078.
set -euo pipefail

OUT=${1:?output directory}
DUR=${2:-10m}
PHASES=${3:-idle,load}
ONLINE=$(cat /sys/devices/system/cpu/online)
mkdir -p "$OUT"

# AMD names the SMI counter ls_smi_rx, Intel msr/smi/.
SMI_EVENT=
for event in ls_smi_rx msr/smi/; do
  if perf stat -a -e "$event" -x, -- true > /dev/null 2>&1; then
    SMI_EVENT=$event
    break
  fi
done

# The firmware TPM can bring SMIs on some boards, so every record says whether one was
# present and whether the kernel's random-number source reads it.
tpm_line() {
  local tpms rng
  tpms=$(ls /sys/class/tpm 2> /dev/null | tr '
' ' ')
  rng=$(cat /sys/class/misc/hw_random/rng_current 2> /dev/null || echo none)
  if [[ -n $tpms ]]; then
    echo "tpm: on (${tpms% }, hwrng $rng)"
  else
    echo "tpm: off (no device, hwrng $rng)"
  fi
}

{
  uname -rv
  cat /proc/cmdline
  echo "isolated: $(cat /sys/devices/system/cpu/isolated)"
  cat /sys/devices/system/cpu/cpufreq/policy0/scaling_governor
  swapon --show --noheadings
  echo "smi event: ${SMI_EVENT:-none (perf may not count system-wide)}"
  tpm_line
  date -Is
} > "$OUT/system.txt"

latency() {
  local smi=
  if [[ -n $SMI_EVENT ]]; then
    # Counting mode, read once at the end: no interrupts on the measured CPUs.
    perf stat -a -A -e "$SMI_EVENT" -x, -o "$OUT/$1.smi" -- sleep "$DUR" &
    smi=$!
  fi
  awk '$1 == "pswpout" {print $2}' /proc/vmstat > "$OUT/$1.pswpout"
  taskset -c "$ONLINE" cyclictest --mlockall --smp --priority=95 --interval=1000 \
    --histogram=2000 --histfile="$OUT/$1.hist" --duration="$DUR" --quiet --laptop \
    > "$OUT/$1.txt" 2>&1
  awk '$1 == "pswpout" {print $2}' /proc/vmstat >> "$OUT/$1.pswpout"
  if [[ -n $smi ]]; then wait "$smi" || true; fi
}

# Lines under the latency table: SMIs each CPU received and pages written to swap.
counters() {
  if [[ -f $OUT/$1.smi ]]; then
    awk -F, '$1 ~ /^CPU/ {n = $2 + 0; if (min == "" || n < min) min = n; if (max == "" || n > max) max = n}
      END {print "smi per cpu: " (min == "" ? "?" : min "-" max)}' "$OUT/$1.smi"
  else
    echo "smi per cpu: not counted"
  fi
  awk 'NR == 1 {a = $1} NR == 2 {print "swap pages written: " $1 - a}' "$OUT/$1.pswpout"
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
  { summarize idle; counters idle; } | tee "$OUT/idle.summary" || true
fi

if [[ $PHASES == *load* ]]; then
  echo "== load ($DUR): cpu, memory, disk, sockets on the non-isolated CPUs"
  mkdir -p /data/build/stress
  stress-ng --cpu 16 --vm 4 --vm-bytes 4G --sock 2 --timeout "$DUR" --quiet &
  STRESS=$!
  # Disk writes at a steady 8 MB/s with fsync: stress-ng --hdd has no rate limit and
  # wrote about 375 MB/s, wearing the SSD without changing what the measurement shows.
  (
    while kill -0 "$STRESS" 2> /dev/null; do
      dd if=/dev/zero of=/data/build/stress/write bs=1M count=8 conv=fsync status=none
      sleep 1
    done
  ) &
  WRITER=$!
  latency load
  wait "$STRESS" || true
  wait "$WRITER" || true
  rm -rf /data/build/stress
  { summarize load; counters load; } | tee "$OUT/load.summary" || true
fi

touch "$OUT/done"
