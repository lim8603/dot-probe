#!/usr/bin/env bash
# Drill: the agent starts its programs on its own, as recorded (ADR-048), under the shipped
# systemd unit (deploy/agent/probe-agent.service).
#
#   sudo bash deploy/drills/agent_autostart.sh <agent-serve>
#
# Build as an ordinary user first (Linux, features serve,insecure-plaintext):
#   cargo build -p probe-agent-server --features serve,insecure-plaintext --bin agent-serve
#
# The ledger holds three programs: "first" (order 10, 2 s delay), "second" (order 20, starts
# again after an agent restart) and "manual" (nothing recorded). Scenes:
#   1  a host boot starts first, then second; manual stays down
#   2  an agent restart while both run starts nothing new
#   3  an agent restart after both died starts second only
#   4  a host boot (the recorded boot identity changed) starts both again
# Leaves nothing behind: the unit lives under /run and its processes are killed on exit.
set -euo pipefail

AGENT_BIN=$(realpath "$1")
HERE=$(cd "$(dirname "$0")" && pwd)
UNIT=probe-agent-autostart-drill
UNIT_DIR=/run/systemd/system
DATA=$(mktemp -d /tmp/probe-agent-autostart.XXXXXX)
CGROUP=/sys/fs/cgroup/system.slice/$UNIT.service

[[ $(id -u) == 0 ]] || { echo "needs root"; exit 2; }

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

# `sleep` with a distinct length per program, so each is found by its own command line too.
cat > "$DATA/managed.json" <<'EOF'
[
  {"package_name": "first", "version": "0.1.0", "executable": "/usr/bin/sleep",
   "args": ["100001"], "restart": "off",
   "autostart": {"enabled": true, "start_delay_secs": 2, "start_order": 10}},
  {"package_name": "second", "version": "0.1.0", "executable": "/usr/bin/sleep",
   "args": ["100002"], "restart": "off",
   "autostart": {"enabled": true, "start_order": 20, "after_agent_restart": true}},
  {"package_name": "manual", "version": "0.1.0", "executable": "/usr/bin/sleep",
   "args": ["100003"], "restart": "off"}
]
EOF

cp "$HERE/../agent/probe-agent.service" "$UNIT_DIR/$UNIT.service"
mkdir -p "$UNIT_DIR/$UNIT.service.d"
cat > "$UNIT_DIR/$UNIT.service.d/drill.conf" <<EOF
[Service]
ExecStart=
ExecStart=$AGENT_BIN
EnvironmentFile=
Environment=PROBE_AGENT_DATA_DIR=$DATA
Environment=PROBE_AGENT_CONTROL_ADDR=127.0.0.1:27522
Environment=PROBE_AGENT_DISCOVERY_PORT=27521
Environment=PROBE_AGENT_REPORT_URL=http://127.0.0.1:9
StateDirectory=
WorkingDirectory=$DATA
EOF
systemctl daemon-reload

pid_of() { pgrep -f "^/usr/bin/sleep $1\$" || true; }
age() { ps -o etimes= -p "$1" | tr -d ' '; }
failed=""
fail() { echo "FAIL $1: $2"; failed="$failed $1"; }

# 1: a host boot — no boot identity recorded yet.
systemctl start "$UNIT"
sleep 5
AGENT=$(systemctl show -p MainPID --value "$UNIT")
FIRST=$(pid_of 100001); SECOND=$(pid_of 100002); MANUAL=$(pid_of 100003)
echo "1: agent $AGENT · first ${FIRST:-none} · second ${SECOND:-none} · manual ${MANUAL:-none}"
[[ -n $FIRST && -n $SECOND ]] || fail 1 "not both started"
[[ -z $MANUAL ]] || fail 1 "manual started though nothing is recorded"
if [[ -n $FIRST && -n $SECOND ]]; then
  # first waited its 2 s after the agent came up; second came after first.
  (( $(age "$AGENT") - $(age "$FIRST") >= 1 )) || fail 1 "first did not wait its delay"
  (( $(age "$FIRST") >= $(age "$SECOND") )) || fail 1 "second started before first"
fi
ls "$DATA"/*.boot-id >/dev/null 2>&1 || fail 1 "no boot identity recorded"

# 2: an agent restart while both run.
systemctl restart "$UNIT"
sleep 4
echo "2: first $(pid_of 100001) · second $(pid_of 100002)"
[[ $(pid_of 100001) == "$FIRST" && $(pid_of 100002) == "$SECOND" ]] || fail 2 "a running program was started again"

# 3: both die, then the agent restarts.
kill -9 "$FIRST" "$SECOND"
sleep 1
systemctl restart "$UNIT"
sleep 4
echo "3: first $(pid_of 100001 | head -1) · second $(pid_of 100002 | head -1)"
[[ -z $(pid_of 100001) ]] || fail 3 "first started after an agent restart without asking for it"
[[ -n $(pid_of 100002) ]] || fail 3 "second was not started after the agent restart"

# 4: a host boot — the recorded boot identity no longer matches.
pkill -9 -f '^/usr/bin/sleep 10000[123]$' || true
for f in "$DATA"/*.boot-id; do echo "00000000-0000-0000-0000-000000000000" > "$f"; done
systemctl restart "$UNIT"
sleep 5
echo "4: first $(pid_of 100001) · second $(pid_of 100002)"
[[ -n $(pid_of 100001) && -n $(pid_of 100002) ]] || fail 4 "a host boot did not start both"
[[ -z $(pid_of 100003) ]] || fail 4 "manual started"

if [[ -z $failed ]]; then echo "PASS"; exit 0; fi
echo "DRILL FAILED:$failed"
exit 1
