#!/usr/bin/env bash
# Drill: the agent's systemd unit (deploy/agent/probe-agent.service) on a real systemd.
#
#   sudo bash deploy/drills/agent_unit.sh <agent-serve> <control_once> [oompolicy|killmode]
#
# Build both as an ordinary user first (Linux, features serve,insecure-plaintext):
#   cargo build -p probe-agent-server --features serve,insecure-plaintext \
#       --bin agent-serve --example control_once
#
# The unit file is used as shipped; a drop-in only points it at the built binary, a
# throwaway data directory, loopback ports and a 600 MB memory cap. The agent starts two
# programs in its own unit: "drive" (protected, holds 200 MB) and "hog" (grows until the
# kernel kills it). Checks:
#   A  the kernel kills the hog; the unit, the agent and the drive stay up (OOMPolicy)
#   B  restarting the unit replaces the agent and leaves the drive running (KillMode)
#   C  the agent and the drive run at -900, the hog at 0; systemd-oomd skips the unit
# A second argument drills a mutation of the unit: "oompolicy" (stop) must fail A and
# "killmode" (the default) must fail B; the drill exits 0 only when that check fails.
# Leaves nothing behind: the unit lives under /run and its processes are killed on exit.
set -euo pipefail

AGENT_BIN=$(realpath "$1")
CONTROL_BIN=$(realpath "$2")
MUTATE=${3:-}
HERE=$(cd "$(dirname "$0")" && pwd)
UNIT_SRC="$HERE/../agent/probe-agent.service"
UNIT=probe-agent-drill
UNIT_DIR=/run/systemd/system
CONTROL=http://127.0.0.1:27512
DATA=$(mktemp -d /tmp/probe-agent-drill.XXXXXX)
CGROUP=/sys/fs/cgroup/system.slice/$UNIT.service

[[ $(id -u) == 0 ]] || { echo "needs root"; exit 2; }
[[ -z $MUTATE || $MUTATE == oompolicy || $MUTATE == killmode ]] || { echo "unknown mutation $MUTATE"; exit 2; }

cleanup() {
  if [[ -f $CGROUP/cgroup.procs ]]; then
    xargs -r kill -9 < "$CGROUP/cgroup.procs" 2>/dev/null || true
  fi
  systemctl stop "$UNIT" 2>/dev/null || true
  rm -rf "$UNIT_DIR/$UNIT.service" "$UNIT_DIR/$UNIT.service.d"
  systemctl daemon-reload
  systemctl reset-failed "$UNIT" 2>/dev/null || true
  rm -rf "$DATA"
}
trap cleanup EXIT

# The hog appends 10 MB every 50 ms, so it reaches the cap about two seconds in, after its
# score is read; the drive holds 200 MB it has written to, so the pages are really there.
cat > "$DATA/managed.json" <<'EOF'
[
  {"package_name": "drive", "version": "0.1.0", "executable": "/usr/bin/python3",
   "args": ["-c", "import time; b = b'\\x01' * (200 << 20); time.sleep(100000)"],
   "memory_protected": true, "restart": "off", "stop_grace_secs": 1},
  {"package_name": "hog", "version": "0.1.0", "executable": "/usr/bin/python3",
   "args": ["-c", "import time; a = []; [(a.append(b'\\x01' * (10 << 20)), time.sleep(0.05)) for _ in iter(int, 1)]"],
   "restart": "off", "stop_grace_secs": 1}
]
EOF

cp "$UNIT_SRC" "$UNIT_DIR/$UNIT.service"
case $MUTATE in
  oompolicy) sed -i 's/^OOMPolicy=continue$/OOMPolicy=stop/' "$UNIT_DIR/$UNIT.service" ;;
  killmode) sed -i '/^KillMode=process$/d' "$UNIT_DIR/$UNIT.service" ;;
esac
mkdir -p "$UNIT_DIR/$UNIT.service.d"
cat > "$UNIT_DIR/$UNIT.service.d/drill.conf" <<EOF
[Service]
ExecStart=
ExecStart=$AGENT_BIN
EnvironmentFile=
Environment=PROBE_AGENT_DATA_DIR=$DATA
Environment=PROBE_AGENT_CONTROL_ADDR=127.0.0.1:27512
Environment=PROBE_AGENT_DISCOVERY_PORT=27511
Environment=PROBE_AGENT_REPORT_URL=http://127.0.0.1:9
StateDirectory=
WorkingDirectory=$DATA
MemoryMax=600M
MemorySwapMax=0
EOF
systemctl daemon-reload
grep -E '^(KillMode|OOMPolicy|OOMScoreAdjust|ManagedOOMPreference)=' "$UNIT_DIR/$UNIT.service" | sed 's/^/unit: /'

main_pid() { systemctl show -p MainPID --value "$UNIT"; }
pid_of() { python3 -c "import json,sys; print(json.load(open(sys.argv[1]))[sys.argv[2]])" "$DATA/running-pids.json" "$1"; }
alive() { [[ -n $1 && $1 != 0 ]] && kill -0 "$1" 2>/dev/null; }
adj() { cat "/proc/$1/oom_score_adj"; }
oom_kills() { awk '$1 == "oom_kill" {print $2}' "$CGROUP/memory.events"; }

control() {
  for _ in $(seq 1 50); do
    "$CONTROL_BIN" "$CONTROL" "$@" >/dev/null 2>&1 && return 0
    sleep 0.2
  done
  echo "the agent did not take '$*'"; return 1
}

failed=""
fail() { echo "FAIL $1: $2"; failed="$failed $1"; }

systemctl start "$UNIT"
control start drive
sleep 2
AGENT=$(main_pid)
DRIVE=$(pid_of drive)
echo "agent $AGENT · drive $DRIVE"

# C first, while every process is fresh.
[[ $(adj "$AGENT") == -900 ]] || fail C "agent score $(adj "$AGENT")"
[[ $(adj "$DRIVE") == -900 ]] || fail C "drive score $(adj "$DRIVE")"
[[ $(systemctl show -p ManagedOOMPreference --value "$UNIT") == omit ]] || fail C "systemd-oomd may pick the unit"

# A: the hog runs into the cap.
control start hog
sleep 0.5
HOG=$(pid_of hog)
[[ $(adj "$HOG") == 0 ]] || fail C "hog score $(adj "$HOG")"
for _ in $(seq 1 60); do
  [[ $(oom_kills) -ge 1 ]] && break
  sleep 0.5
done
sleep 2
echo "A: oom_kill $(oom_kills) · unit $(systemctl is-active "$UNIT" || true) · hog $(alive "$HOG" && echo alive || echo gone)"
[[ $(oom_kills) -ge 1 ]] || fail A "the cap was never reached"
alive "$HOG" && fail A "the hog outlived the cap"
[[ $(systemctl is-active "$UNIT" || true) == active ]] || fail A "the unit stopped"
[[ $(main_pid) == "$AGENT" ]] || fail A "the agent did not survive"
alive "$DRIVE" || fail A "the drive was killed"

# B: an agent restart, as an update or a crash makes one.
if [[ -z $failed ]]; then
  systemctl restart "$UNIT"
  sleep 2
  echo "B: agent $(main_pid) · drive $(alive "$DRIVE" && echo alive || echo gone)"
  [[ $(main_pid) != "$AGENT" && $(main_pid) != 0 ]] || fail B "no new agent"
  alive "$DRIVE" || fail B "the drive died with the agent"
fi

case $MUTATE in
  "") [[ -z $failed ]] && { echo "PASS"; exit 0; } ;;
  oompolicy) [[ $failed == *A* ]] && { echo "PASS: the mutation fails A"; exit 0; } ;;
  killmode) [[ $failed == *B* ]] && { echo "PASS: the mutation fails B"; exit 0; } ;;
esac
echo "DRILL FAILED:$failed (mutation: ${MUTATE:-none})"
exit 1
