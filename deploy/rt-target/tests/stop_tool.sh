#!/usr/bin/env bash
# Checks that a measuring script stopped while its tool ignores INT and TERM still
# finishes its cleanup, within the time stop_tool allows.
#
#   bash deploy/rt-target/tests/stop_tool.sh
#
# Runs anywhere bash runs (Git for Windows Bash too); needs no root and no rtla. Exits
# 0 when every check passes. Leaves nothing behind: it kills what it started.
set -u

HERE=$(cd "$(dirname "$0")" && pwd)
LOAD="$HERE/../load.sh"
WORK=$(mktemp -d)
failed=0
started=()

# Kills what the checks started, the tools that wrote their pid included, so a failed
# check leaves no stubborn tool holding the caller's output open.
finish() {
  local pid
  for pid in ${started[@]+"${started[@]}"} $(cat "$WORK"/child* 2> /dev/null); do
    kill -KILL "$pid" 2> /dev/null || true
  done
  rm -rf "$WORK"
}
trap finish EXIT

check() {
  if eval "$2"; then
    echo "ok   $1"
  else
    echo "FAIL $1"
    failed=1
  fi
}

# A tool that ignores both signals stop_tool sends before KILL.
cat > "$WORK/stubborn.sh" << 'EOF'
trap '' INT TERM
echo $$ > "$1"
while :; do sleep 0.2; done
EOF

# 1. end_process ends a child that ignores TERM, by KILL, in about twice its allowance.
(
  source "$LOAD"
  bash "$WORK/stubborn.sh" "$WORK/child1" &
  child=$!
  for _ in {1..50}; do [[ -s $WORK/child1 ]] && break; sleep 0.1; done
  begun=$SECONDS
  end_process "$child" TERM 1
  echo $((SECONDS - begun)) > "$WORK/took1"
  kill -0 "$child" 2> /dev/null && echo alive > "$WORK/alive1"
  true
)
check "end_process returns within 5 s" '[[ $(cat "$WORK/took1" 2> /dev/null) -le 5 ]]'
check "end_process leaves the child ended" '[[ ! -e $WORK/alive1 ]]'

# 2. A script stopped by TERM while its tool ignores INT and TERM runs its whole exit
#    trap, as trace-latency.sh's hand_over: stop the tool with INT, then clean up.
cat > "$WORK/measure.sh" << EOF
source "$LOAD"
cleanup() {
  echo started > "$WORK/cleanup"
  stop_tool INT 1
  echo finished >> "$WORK/cleanup"
}
trap cleanup EXIT
trap 'exit 143' TERM
echo ready > "$WORK/ready"
run_tool bash "$WORK/stubborn.sh" "$WORK/child2"
EOF
bash "$WORK/measure.sh" &
script=$!
started+=("$script")
for _ in {1..50}; do [[ -s $WORK/child2 ]] && break; sleep 0.1; done
kill -TERM "$script"
status=
for _ in {1..100}; do
  if ! kill -0 "$script" 2> /dev/null; then
    wait "$script"
    status=$?
    break
  fi
  sleep 0.1
done
check "the stopped script ends within 10 s" '[[ -n $status ]]'
check "the stopped script exits 143" '[[ $status == 143 ]]'
check "its cleanup runs to the end" '[[ $(tail -n 1 "$WORK/cleanup" 2> /dev/null) == finished ]]'
check "its tool is ended" '! kill -0 "$(cat "$WORK/child2")" 2> /dev/null'

exit "$failed"
