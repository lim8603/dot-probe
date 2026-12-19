#!/usr/bin/env bash
# Checks that certify.sh --quick, a robot's installation check, refuses an installed
# model that would run without real time, before it measures anything.
#
#   bash deploy/rt-target/tests/certify_model.sh
#
# Runs anywhere bash runs (Git for Windows Bash too); needs no root and no real-time
# kernel. A model that passes the check goes on to the target checks, which fail on a
# machine that is not a configured target; only the model check's verdict is judged.
# Exits 0 when every check passes.
set -u

HERE=$(cd "$(dirname "$0")" && pwd)
CERTIFY="$HERE/../certify.sh"
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
failed=0
SERVE="$WORK/robot-serve"
printf '#!/bin/sh\nexit 0\n' > "$SERVE"
chmod +x "$SERVE"

model() {
  printf '[robot]\nname = "test"\n%s' "$2" > "$WORK/$1.toml"
  echo "$WORK/$1.toml"
}

# certify.sh's stderr for one run; the run itself is expected to fail.
run() {
  ROBOT_SERVE=$SERVE "$@" bash "$CERTIFY" "$WORK/out" --quick 2>&1 > /dev/null
}

expect_refused() {
  local name=$1 out
  shift
  out=$(run "$@")
  if [[ $out == *'mode = "required"'* ]]; then
    echo "ok   $name: refused"
  else
    echo "FAIL $name: not refused by the model check: $out"
    failed=1
  fi
}

expect_passed() {
  local name=$1 out
  shift
  out=$(run "$@")
  if [[ $out == *'mode = "required"'* || $out == *CERTIFY_MODEL* ]]; then
    echo "FAIL $name: refused by the model check: $out"
    failed=1
  else
    echo "ok   $name: past the model check"
  fi
}

out=$(run env -u CERTIFY_MODEL)
if [[ $out == *CERTIFY_MODEL* ]]; then
  echo "ok   no model named: refused"
else
  echo "FAIL no model named: not refused: $out"
  failed=1
fi

expect_refused "no [realtime] section" env CERTIFY_MODEL="$(model none '')"
expect_refused "mode auto" env CERTIFY_MODEL="$(model auto $'[realtime]\nmode = "auto"\n')"
expect_refused "mode off" env CERTIFY_MODEL="$(model off $'[realtime]\nmode = "off"   # never\n')"
expect_refused "required in another section" \
  env CERTIFY_MODEL="$(model other $'[realtime]\nsafety_priority = 80\n[other]\nmode = "required"\n')"
expect_refused "required commented out" \
  env CERTIFY_MODEL="$(model commented $'[realtime]\n# mode = "required"\n')"
expect_passed "mode required" env CERTIFY_MODEL="$(model required $'[realtime]\nmode = "required"\n')"
expect_passed "mode required, spaced and commented" \
  env CERTIFY_MODEL="$(model spaced $'[realtime]  # ADR-078\n  mode="required"  # field robot\n')"

exit $failed
