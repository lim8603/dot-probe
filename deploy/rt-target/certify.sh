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
# server under load only, 2m30s each unless a duration is given. It runs the model
# the robot is installed with, named in $CERTIFY_MODEL, and refuses one that does
# not set [realtime] mode = "required" before measuring anything.
#
# Runs as the normal user (the 'realtime' group from setup-1-root.sh), on a quiet
# target (quiet-for-measure.sh). cyclictest and the drive server never run together:
# cyclictest's priority 95 on every CPU would stand in front of the server's threads.
# The drive server is the binary in $ROBOT_SERVE (default
# /data/build/target/release/robot-serve), started on the model in $CERTIFY_MODEL
# (full runs default to the repository's virtual_safety_fields.toml, the virtual
# robot with the most device threads) with real time required, so a target where
# real time does not take hold fails to start instead of measuring ordinary threads.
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
# shellcheck source=load.sh
source "$HERE/load.sh"
SECONDS_PER_PHASE=$(phase_seconds "$DUR") || { echo "phase length $DUR: whole seconds, minutes or hours (150s, 10m)" >&2; exit 1; }
DUR=${SECONDS_PER_PHASE}s

# However the script ends, the step under way is stopped (each stops its own tool and
# load on a signal, so no later phase of it starts), and a drive server still running
# is stopped with its load.
ROBOT=
stop_all() {
  # A step's own cleanup takes up to about 45 s: its tool's three signals, the tracer
  # reset and the load's three signals.
  stop_tool TERM 60
  if [[ -n $ROBOT ]]; then
    kill -TERM "$ROBOT" 2> /dev/null || true
    for _ in {1..10}; do
      kill -0 "$ROBOT" 2> /dev/null || break
      sleep 1
    done
    kill -KILL "$ROBOT" 2> /dev/null || true
    wait "$ROBOT" 2> /dev/null || true
    ROBOT=
  fi
  load_stop
}
trap stop_all EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

ROBOT_SERVE=${ROBOT_SERVE:-/data/build/target/release/robot-serve}
if [[ -n $QUICK && -z ${CERTIFY_MODEL:-} ]]; then
  echo "--quick checks a robot's installation: set CERTIFY_MODEL to the model it runs" >&2
  exit 1
fi
CERTIFY_MODEL=${CERTIFY_MODEL:-$REPO/servers/robot/models/virtual_safety_fields.toml}
[[ -x $ROBOT_SERVE ]] || { echo "no drive server at $ROBOT_SERVE (set ROBOT_SERVE)" >&2; exit 1; }
[[ -f $CERTIFY_MODEL ]] || { echo "no model at $CERTIFY_MODEL" >&2; exit 1; }

# The [realtime] mode a model sets; what cannot be read counts as the default, auto.
realtime_mode() {
  awk '
    /^[[:space:]]*\[/ { section = ($0 ~ /^[[:space:]]*\[[[:space:]]*realtime[[:space:]]*\][[:space:]]*(#.*)?$/) }
    section && /^[[:space:]]*mode[[:space:]]*=/ {
      sub(/#.*/, ""); sub(/^[^=]*=/, ""); gsub(/[[:space:]"\047]/, ""); print; exit
    }' "$1"
}
# A field robot's model sets mode = "required", so a robot booted without real time
# refuses to start. An installation left on auto would drive on an ordinary kernel
# with only a warning, so the installation check does not pass it. See ADR-078.
if [[ -n $QUICK ]]; then
  mode=$(realtime_mode "$CERTIFY_MODEL")
  if [[ $mode != required ]]; then
    echo "the installed model $CERTIFY_MODEL sets [realtime] mode = \"${mode:-auto}\"; a field robot's model sets mode = \"required\"" >&2
    exit 1
  fi
fi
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
  run_tool bash "$HERE/measure-latency.sh" "$OUT/cyclictest" "$DUR" load
else
  run_tool bash "$HERE/measure-latency.sh" "$OUT/cyclictest" "$DUR" idle,load
fi

# 2. The kernel's tracers, through the root-owned copy setup-5-measure-sudo.sh
#    installs, while it matches the repository; otherwise the record says why not.
TRACE=/usr/local/lib/probe-rt/trace-latency.sh
if [[ -z $QUICK ]]; then
  skipped=
  if [[ ! -x $TRACE ]]; then
    skipped="no $TRACE (setup-5-measure-sudo.sh)"
  elif ! cmp -s "$TRACE" "$HERE/trace-latency.sh" \
    || ! cmp -s "$(dirname "$TRACE")/summarize-timerlat.py" "$HERE/summarize-timerlat.py" \
    || ! cmp -s "$(dirname "$TRACE")/load.sh" "$HERE/load.sh"; then
    skipped="$TRACE differs from the repository (run setup-5-measure-sudo.sh again)"
  elif ! sudo -n -l "$TRACE" > /dev/null 2>&1; then
    skipped="sudo asks for a password for $TRACE (setup-5-measure-sudo.sh)"
  fi
  if [[ -z $skipped ]]; then
    run_tool sudo -n "$TRACE" "$OUT/trace" "$DUR"
  else
    echo "trace: skipped ($skipped)" > "$OUT/trace-skipped.txt"
  fi
fi

# 3. The drive server's own threads.
# The installed model already requires real time (checked above) and runs where it
# is installed, so paths it names relative to itself still resolve; the record keeps
# a copy. The platform's model is a virtual one, made to require real time here.
if [[ -n $QUICK ]]; then
  MODEL=$CERTIFY_MODEL
  cp "$CERTIFY_MODEL" "$OUT/model.toml"
else
  MODEL=$OUT/model.toml
  cp "$CERTIFY_MODEL" "$MODEL"
  if grep -q '^\[realtime\]' "$MODEL"; then
    echo "the model sets [realtime] itself; certify.sh requires real time" >&2
    exit 1
  fi
  printf '\n[realtime]\nmode = "required"\n' >> "$MODEL"
fi

# Busy and total jiffies of each CPU, one line per CPU: "cpuN busy total".
cpu_times() {
  awk '$1 ~ /^cpu[0-9]+$/ {busy = $2 + $3 + $4 + $7 + $8 + $9; print $1, busy, busy + $5 + $6}' /proc/stat
}

# Runs the drive server for the phase length, with the load if $2 says so, and
# keeps its tick report, its log, and each CPU's and its own CPU time over the run.
serve() {
  local name=$1 load=$2 dir="$OUT/$1" port
  mkdir -p "$dir"
  port=$(python3 -c 'import socket; s = socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1])')
  if [[ $load == load ]]; then
    # Long enough for start-up and the run, so a script that dies leaves it briefly.
    load_start /data/build/stress "$((SECONDS_PER_PHASE + 40))s"
  fi
  PROBE_TICK_REPORT="$dir/ticks.json" ROBOT_PEER_ADDR="127.0.0.1:$port" \
    "$ROBOT_SERVE" "$MODEL" > "$dir/robot-serve.log" 2>&1 &
  ROBOT=$!
  # The CPU times start once devices have connected and real time has taken hold;
  # the tick report counts from the first tick, start-up included, so its maxima
  # are no kinder than the steady state's.
  run_tool sleep 10
  kill -0 "$ROBOT" 2> /dev/null || { echo "$name: robot-serve exited, see $dir/robot-serve.log" >&2; exit 1; }
  cpu_times > "$dir/cpu.before"
  awk '{print $14 + $15}' "/proc/$ROBOT/stat" > "$dir/robot.before"
  run_tool sleep "$DUR"
  cpu_times > "$dir/cpu.after"
  awk '{print $14 + $15}' "/proc/$ROBOT/stat" > "$dir/robot.after"
  kill -TERM "$ROBOT"
  wait "$ROBOT" || { echo "$name: robot-serve did not stop cleanly, see $dir/robot-serve.log" >&2; exit 1; }
  ROBOT=
  load_stop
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
