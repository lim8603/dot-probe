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

# Root writes only in a directory of its own; whatever touches <out-dir> or the load's
# directory runs as the invoking user, so no argument makes root write, or hand over,
# anything the user could not already. sudoers lets that user run this script with
# any arguments (setup-5-measure-sudo.sh).
AS_USER=(setpriv --reuid="$USER_NAME" --regid="$(id -g "$USER_NAME")" --init-groups --)
LOAD_AS=("${AS_USER[@]}")
# shellcheck source=load.sh
source "$HERE/load.sh"
SECONDS_PER_PHASE=$(phase_seconds "$DUR") || { echo "phase length $DUR: whole seconds, minutes or hours (150s, 10m)" >&2; exit 1; }
DUR=${SECONDS_PER_PHASE}s
WORK=$(mktemp -d)

# Undoes kernel tracing an rtla run left behind: an osnoise or timerlat instance left
# on keeps a kernel thread busy on every CPU, and hwnoise's osnoise options (interrupts
# off) stay for the next run. rtla undoes its own when it ends normally or on SIGINT;
# this covers one that was killed. Run at the start and at the end.
tracing_reset() {
  local t=/sys/kernel/tracing d
  for d in "$t"/instances/*; do
    [[ -d $d ]] || continue
    case $(cat "$d/current_tracer" 2> /dev/null) in
      osnoise | timerlat)
        echo 0 > "$d/tracing_on" 2> /dev/null || true
        echo nop > "$d/current_tracer" 2> /dev/null || true
        rmdir "$d" 2> /dev/null || echo "trace: could not remove $d" >&2
        ;;
    esac
  done
  if [[ -w $t/osnoise/options ]]; then
    echo DEFAULTS > "$t/osnoise/options" 2> /dev/null || true
  fi
}
tracing_reset

# Hands what was written over to <out-dir>, as the user: system.txt is appended to,
# as runs with other phases share one directory.
hand_over() {
  local status=$? handed=1
  stop_tool INT
  tracing_reset
  load_stop
  cd /
  "${AS_USER[@]}" sh -c 'cat >> "$1/system.txt"' sh "$OUT" < "$WORK/system.txt" || handed=
  rm -f "$WORK/system.txt"
  tar -C "$WORK" -cf - . | "${AS_USER[@]}" tar -C "$OUT" --no-overwrite-dir -xf - || handed=
  rm -rf "$WORK"
  if [[ -z $handed ]]; then
    echo "trace: results not handed over to $OUT" >&2
    exit $((status ? status : 1))
  fi
}
trap hand_over EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
"${AS_USER[@]}" mkdir -p "$OUT"
OUT=$("${AS_USER[@]}" realpath "$OUT")

cd "$WORK"
{
  echo "phases $PHASES"
  uname -rv
  cat /proc/cmdline
  echo "isolated: $(cat /sys/devices/system/cpu/isolated)"
  swapon --show --noheadings
  cat /sys/devices/system/cpu/cpufreq/policy0/scaling_governor
  date -Is
} > system.txt

histogram() {
  run_tool rtla timerlat hist -P f:95 -d "$DUR" -E 2000 -b 1 --no-aa > "$1.hist" 2>&1 || true
  python3 "$HERE/summarize-timerlat.py" "$1.hist" > "$1.summary" 2>&1 || true
  cat "$1.summary"
}

if [[ $PHASES == *1* ]]; then
  echo "== [1/4] hardware noise, no load ($DUR)"
  run_tool rtla hwnoise -d "$DUR" -q > hwnoise.txt 2>&1 || echo "hwnoise failed (see hwnoise.txt)"
  cat hwnoise.txt
fi

if [[ $PHASES == *2* ]]; then
  echo "== [2/4] timerlat histogram, no load ($DUR)"
  histogram idle
fi

if [[ $PHASES == *3* ]]; then
  echo "== [3/4] timerlat histogram, load ($DUR)"
  load_start /data/build/stress "$DUR"
  histogram load
  load_stop
fi

if [[ $PHASES == *4* ]]; then
  echo "== [4/4] timerlat auto analysis, load, until a ${THRESHOLD} us wakeup (at most $DUR)"
  load_start /data/build/stress "$DUR"
  run_tool rtla timerlat top -P f:95 -a "$THRESHOLD" -d "$DUR" -q > cause.txt 2>&1 || true
  load_stop
  cat cause.txt
fi

touch done
