#!/usr/bin/env bash
# Find what delays real-time threads on the real-time target PC.
#
#   sudo bash trace-latency.sh <out-dir> [duration per phase, default 10m] [stop threshold us, default 300] [phases, default 1,2,3,4]
#
# Phases 2 and 3 repeat measure-latency.sh with rtla timerlat (same 1 ms period,
# SCHED_FIFO 95, every CPU, same load, cpu_dma_latency left alone), so the
# numbers line up with the cyclictest runs and add the IRQ / thread split.
#   1. hwnoise, no load: stalls the kernel cannot see (firmware, SMI, hardware)
#   2. timerlat histogram, no load
#   3. timerlat histogram, load
#   4. timerlat auto analysis, load: stops at the first wakeup later than the
#      threshold and names its cause (at most one phase long)
# See ADR-078.
set -euo pipefail

OUT=${1:?output directory}
DUR=${2:-10m}
THRESHOLD=${3:-300}
PHASES=${4:-1,2,3,4}
HERE=$(cd "$(dirname "$0")" && pwd)
USER_NAME=${SUDO_USER:?run through sudo so the results belong to the invoking user}

mkdir -p "$OUT"
cd "$OUT"
{
  echo "phases $PHASES"
  uname -rv
  cat /proc/cmdline
  echo "isolated: $(cat /sys/devices/system/cpu/isolated)"
  swapon --show --noheadings
  cat /sys/devices/system/cpu/cpufreq/policy0/scaling_governor
  date -Is
} >> system.txt

# The same load as measure-latency.sh: disk writes at a steady 8 MB/s with fsync, as
# stress-ng --hdd has no rate limit and wears the SSD without changing the result.
load_start() {
  mkdir -p /data/build/stress
  stress-ng --cpu 16 --vm 4 --vm-bytes 4G --sock 2 --timeout "$DUR" --quiet &
  STRESS=$!
  (
    while kill -0 "$STRESS" 2> /dev/null; do
      dd if=/dev/zero of=/data/build/stress/write bs=1M count=8 conv=fsync status=none
      sleep 1
    done
  ) &
  WRITER=$!
}

load_stop() {
  kill "$STRESS" 2>/dev/null || true
  wait "$STRESS" 2>/dev/null || true
  wait "$WRITER" 2>/dev/null || true
  rm -rf /data/build/stress
}

histogram() {
  rtla timerlat hist -P f:95 -d "$DUR" -E 2000 -b 1 --no-aa > "$1.hist" 2>&1 || true
  python3 "$HERE/summarize-timerlat.py" "$1.hist" > "$1.summary" 2>&1 || true
  cat "$1.summary"
}

if [[ $PHASES == *1* ]]; then
  echo "== [1/4] hardware noise, no load ($DUR)"
  rtla hwnoise -d "$DUR" -q > hwnoise.txt 2>&1 || echo "hwnoise failed (see hwnoise.txt)"
  cat hwnoise.txt
fi

if [[ $PHASES == *2* ]]; then
  echo "== [2/4] timerlat histogram, no load ($DUR)"
  histogram idle
fi

if [[ $PHASES == *3* ]]; then
  echo "== [3/4] timerlat histogram, load ($DUR)"
  load_start
  histogram load
  load_stop
fi

if [[ $PHASES == *4* ]]; then
  echo "== [4/4] timerlat auto analysis, load, until a ${THRESHOLD} us wakeup (at most $DUR)"
  load_start
  rtla timerlat top -P f:95 -a "$THRESHOLD" -d "$DUR" -q > cause.txt 2>&1 || true
  load_stop
  cat cause.txt
fi

touch done
chown -R "$USER_NAME:$USER_NAME" "$OUT"
