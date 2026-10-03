#!/usr/bin/env bash
# Find what delays real-time threads on the real-time target PC (ADR-078, TASK-195 P6).
# Guide: .cowork/04_implementation/rt_target_pc_guide.md
#
#   sudo bash trace-latency.sh <out-dir> [stop threshold us, default 300] [max duration, default 30m]
#
# 1. rtla hwnoise, no load: stalls the kernel cannot see (firmware, SMI, hardware).
# 2. rtla timerlat under the measure-latency.sh load with auto analysis: tracing
#    stops at the first wakeup later than the threshold and names its cause.
set -euo pipefail

OUT=${1:?output directory}
THRESHOLD=${2:-300}
DUR=${3:-30m}
USER_NAME=${SUDO_USER:?run through sudo so the results belong to the invoking user}

mkdir -p "$OUT"
cd "$OUT"

echo "== [1/2] hardware noise, 5m, no load"
rtla hwnoise -d 5m -q > hwnoise.txt 2>&1 || echo "hwnoise failed (see hwnoise.txt)"
cat hwnoise.txt

echo "== [2/2] timerlat under load until a ${THRESHOLD} us wakeup (at most $DUR)"
mkdir -p /data/build/stress
stress-ng --cpu 16 --vm 4 --vm-bytes 4G --hdd 2 --temp-path /data/build/stress \
  --sock 2 --timeout "$DUR" --quiet &
STRESS=$!
rtla timerlat top -P f:95 -a "$THRESHOLD" -d "$DUR" -q > timerlat.txt 2>&1 || true
kill "$STRESS" 2>/dev/null || true
wait "$STRESS" 2>/dev/null || true
rm -rf /data/build/stress
cat timerlat.txt

touch done
chown -R "$USER_NAME:$USER_NAME" "$OUT"
