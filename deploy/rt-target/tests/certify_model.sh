#!/usr/bin/env bash
# Checks that certify.sh --quick, a robot's installation check, refuses an installed
# model that would run without real time, before it measures anything.
#
#   bash deploy/rt-target/tests/certify_model.sh
#
# Runs anywhere bash runs (Git for Windows Bash too); needs no root and no real-time
# kernel. Its output directory is an existing file, so a model that passes the check
# stops at creating that directory, the step right after it: nothing is measured, on
# a configured target either. Exits 0 when every check passes.
set -u

HERE=$(cd "$(dirname "$0")" && pwd)
CERTIFY="$HERE/../certify.sh"
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
failed=0
SERVE="$WORK/robot-serve"
printf '#!/bin/sh\nexit 0\n' > "$SERVE"
chmod +x "$SERVE"
OUT="$WORK/out"
: > "$OUT"

model() {
  printf '[robot]\nname = "test"\n%s' "$2" > "$WORK/$1.toml"
  echo "$WORK/$1.toml"
}

# certify.sh's stderr for one run, which always fails: refused, or stopped at $OUT.
run() {
  LC_ALL=C ROBOT_SERVE=$SERVE "$@" bash "$CERTIFY" "$OUT" --quick 2>&1 > /dev/null
}

check() {
  local name=$1 want=$2 out
  shift 2
  out=$(run "$@")
  if [[ $out == *"$want"* ]]; then
    echo "ok   $name"
  else
    echo "FAIL $name: wanted '$want', got: $out"
    failed=1
  fi
}

REFUSED='a field robot'"'"'s model sets mode = "required"'
# The step after the model check: creating the output directory, here a file.
PASSED='File exists'

check "no model named: refused" CERTIFY_MODEL env -u CERTIFY_MODEL
check "no [realtime] section: refused" "$REFUSED" env CERTIFY_MODEL="$(model none '')"
check "mode auto: refused" "$REFUSED" env CERTIFY_MODEL="$(model auto $'[realtime]\nmode = "auto"\n')"
check "mode off: refused" "$REFUSED" env CERTIFY_MODEL="$(model off $'[realtime]\nmode = "off"   # never\n')"
check "required in another section: refused" "$REFUSED" \
  env CERTIFY_MODEL="$(model other $'[realtime]\nsafety_priority = 80\n[other]\nmode = "required"\n')"
check "required commented out: refused" "$REFUSED" \
  env CERTIFY_MODEL="$(model commented $'[realtime]\n# mode = "required"\n')"
check "mode required: passed" "$PASSED" \
  env CERTIFY_MODEL="$(model required $'[realtime]\nmode = "required"\n')"
check "required, spaced and commented: passed" "$PASSED" \
  env CERTIFY_MODEL="$(model spaced $'[ realtime ]  # ADR-078\n  mode="required"  # field robot\n')"
check "required as a literal string: passed" "$PASSED" \
  env CERTIFY_MODEL="$(model literal $'[realtime]\nmode = \'required\'\n')"
check "required with CRLF line ends: passed" "$PASSED" \
  env CERTIFY_MODEL="$(model crlf $'[realtime]\r\nmode = "required"\r\n')"

exit $failed
