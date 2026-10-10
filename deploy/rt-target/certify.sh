#!/usr/bin/env bash
# One run of the platform measurements, for a platform profile or a robot's
# installation check, ending in a judged record.
#
#   bash certify.sh <out-dir> [duration per phase, default 10m] [--quick]
#
# Full (a new platform, a BIOS or kernel version): cyclictest idle and under load
# (measure-latency.sh), the kernel's own tracers when sudo needs no password
# (trace-latency.sh), then the drive server itself: its real-time threads' timing
# under the same load, and the CPU the housekeeping CPUs spend on it at rest.
# --quick (a robot's installation, about five minutes): cyclictest and the drive
# server under load only, 2m30s each unless a duration is given.
#
# Runs as the normal user (the 'realtime' group from setup-1-root.sh), on a quiet
# target (quiet-for-measure.sh). cyclictest and the drive server never run together:
# cyclictest's priority 95 on every CPU would stand in front of the server's threads.
# The drive server is the binary in $ROBOT_SERVE (default
# /data/build/target/release/robot-serve), started on the model in $CERTIFY_MODEL
# (default: the repository's virtual_safety_fields.toml, the virtual robot with the
# most device threads) with real time required, so a target where real time does
# not take hold fails to start instead of measuring ordinary threads.
# certify-report.py then writes profile.md into <out-dir>. See ADR-078.
set -euo pipefail

OUT=${1:?output directory}
shift
QUICK=
DUR=
for arg in "$@"; do
  case $arg in
    --quick) QUICK=1 ;;
    *) DUR=$arg ;;
  esac
done
if [[ -z $DUR ]]; then
  DUR=$([[ -n $QUICK ]] && echo 150s || echo 10m)
fi

HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
REPO=$(cd "$HERE/../.." && pwd)
ROBOT_SERVE=${ROBOT_SERVE:-/data/build/target/release/robot-serve}
CERTIFY_MODEL=${CERTIFY_MODEL:-$REPO/servers/robot/models/virtual_safety_fields.toml}
[[ -x $ROBOT_SERVE ]] || { echo "no drive server at $ROBOT_SERVE (set ROBOT_SERVE)" >&2; exit 1; }
[[ -f $CERTIFY_MODEL ]] || { echo "no model at $CERTIFY_MODEL" >&2; exit 1; }
mkdir -p "$OUT"
ONLINE=$(cat /sys/devices/system/cpu/online)
ISOLATED=$(cat /sys/devices/system/cpu/isolated)
[[ -n $ISOLATED ]] || { echo "no isolated CPU (setup-2-isolate.sh)" >&2; exit 1; }
# Containers (a gate's data tier, say) load the housekeeping CPUs the record judges.
if command -v docker > /dev/null && [[ -n $(docker ps -q 2> /dev/null) ]] && [[ -z ${CERTIFY_ALLOW_CONTAINERS:-} ]]; then
  echo "containers are running; stop them first (docker ps), or set CERTIFY_ALLOW_CONTAINERS=1" >&2
  exit 1
fi

# What the platform is: CPU model, board, BIOS and kernel (ADR-078 Amendment 1, A1).
dmi() { cat "/sys/class/dmi/id/$1" 2> /dev/null || echo unknown; }
{
  echo "mode: $([[ -n $QUICK ]] && echo installation check || echo platform certification)"
  echo "phase length: $DUR"
  # /proc/cpuinfo rather than lscpu, whose labels follow the locale.
  echo "cpu: $(sed -n 's/^model name[[:space:]]*: *//p' /proc/cpuinfo | head -1)"
  echo "board: $(dmi board_vendor) $(dmi board_name)"
  echo "bios: $(dmi bios_vendor) $(dmi bios_version) ($(dmi bios_date))"
  echo "kernel: $(uname -r)"
  echo "drive server: $ROBOT_SERVE ($(stat -c %y "$ROBOT_SERVE" | cut -d. -f1))"
  echo "model: $CERTIFY_MODEL"
  echo "containers: $(docker ps --format '{{.Names}}' 2> /dev/null | paste -sd ' ' - || true)"
  date -Is
} > "$OUT/platform.txt"

# 1. cyclictest: the platform's wake-up latency on every CPU.
if [[ -n $QUICK ]]; then
  bash "$HERE/measure-latency.sh" "$OUT/cyclictest" "$DUR" load
else
  bash "$HERE/measure-latency.sh" "$OUT/cyclictest" "$DUR" idle,load
fi

# 2. The kernel's tracers, through the root-owned copy setup-5-measure-sudo.sh
#    installs, while it matches the repository; otherwise the record says why not.
TRACE=/usr/local/lib/probe-rt/trace-latency.sh
if [[ -z $QUICK ]]; then
  skipped=
  if [[ ! -x $TRACE ]]; then
    skipped="no $TRACE (setup-5-measure-sudo.sh)"
  elif ! cmp -s "$TRACE" "$HERE/trace-latency.sh" \
    || ! cmp -s "$(dirname "$TRACE")/summarize-timerlat.py" "$HERE/summarize-timerlat.py"; then
    skipped="$TRACE differs from the repository (run setup-5-measure-sudo.sh again)"
  elif ! sudo -n -l "$TRACE" > /dev/null 2>&1; then
    skipped="sudo asks for a password for $TRACE (setup-5-measure-sudo.sh)"
  fi
  if [[ -z $skipped ]]; then
    sudo -n "$TRACE" "$OUT/trace" "$DUR"
  else
    echo "trace: skipped ($skipped)" > "$OUT/trace-skipped.txt"
  fi
fi

# 3. The drive server's own threads.
MODEL=$OUT/model.toml
cp "$CERTIFY_MODEL" "$MODEL"
if grep -q '^\[realtime\]' "$MODEL"; then
  echo "the model sets [realtime] itself; certify.sh requires real time" >&2
  exit 1
fi
printf '\n[realtime]\nmode = "required"\n' >> "$MODEL"

# Busy and total jiffies of each CPU, one line per CPU: "cpuN busy total".
cpu_times() {
  awk '$1 ~ /^cpu[0-9]+$/ {busy = $2 + $3 + $4 + $7 + $8 + $9; print $1, busy, busy + $5 + $6}' /proc/stat
}

# Runs the drive server for the phase length, with the load if $2 says so, and
# keeps its tick report, its log, and each CPU's and its own CPU time over the run.
serve() {
  local name=$1 load=$2 dir="$OUT/$1" port stress=
  mkdir -p "$dir"
  port=$(python3 -c 'import socket; s = socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1])')
  if [[ $load == load ]]; then
    mkdir -p /data/build/stress
    stress-ng --cpu 16 --vm 4 --vm-bytes 4G --sock 2 --quiet &
    stress=$!
  fi
  PROBE_TICK_REPORT="$dir/ticks.json" ROBOT_PEER_ADDR="127.0.0.1:$port" \
    "$ROBOT_SERVE" "$MODEL" > "$dir/robot-serve.log" 2>&1 &
  local robot=$!
  # The CPU times start once devices have connected and real time has taken hold;
  # the tick report counts from the first tick, start-up included, so its maxima
  # are no kinder than the steady state's.
  sleep 10
  kill -0 "$robot" 2> /dev/null || { echo "$name: robot-serve exited, see $dir/robot-serve.log" >&2; exit 1; }
  cpu_times > "$dir/cpu.before"
  awk '{print $14 + $15}' "/proc/$robot/stat" > "$dir/robot.before"
  sleep "$DUR"
  cpu_times > "$dir/cpu.after"
  awk '{print $14 + $15}' "/proc/$robot/stat" > "$dir/robot.after"
  kill -TERM "$robot"
  wait "$robot" || { echo "$name: robot-serve did not stop cleanly, see $dir/robot-serve.log" >&2; exit 1; }
  if [[ -n $stress ]]; then
    kill "$stress" 2> /dev/null || true
    wait "$stress" 2> /dev/null || true
    rm -rf /data/build/stress
  fi
  {
    echo "isolated: $ISOLATED"
    echo "online: $ONLINE"
    echo "clock ticks: $(getconf CLK_TCK)"
    echo "length: $DUR"
  } > "$dir/run.txt"
}

if [[ -z $QUICK ]]; then
  echo "== drive server at rest ($DUR)"
  serve robot-idle idle
fi
echo "== drive server under load ($DUR)"
serve robot-load load

python3 "$HERE/certify-report.py" "$OUT" | tee "$OUT/profile.md"
touch "$OUT/done"
