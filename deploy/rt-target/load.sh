# What the measuring scripts share, sourced by measure-latency.sh, trace-latency.sh and
# certify.sh so every step measures alike.
#
# The load: CPU, memory and sockets with stress-ng, and disk writes at a steady 8 MB/s
# with fsync. stress-ng --hdd has no rate limit and wrote about 375 MB/s, wearing the
# SSD without changing what the measurement shows.
#
#   load_start <dir> <duration>  start the load, ending by itself after <duration>
#   load_stop                    stop it and remove <dir>; does nothing when stopped
#
# Every load process runs through LOAD_AS (empty: as the caller), so a script running
# as root writes nothing under the user's directories with root's rights.
#
#   phase_seconds <length>       a phase length in seconds, or failure
#   run_tool <command...>        run a measuring tool a signal stops at once
#   stop_tool [signal]           stop it, from the script's exit trap
#
# See ADR-078.

LOAD_AS=(${LOAD_AS[@]+"${LOAD_AS[@]}"})
LOAD_STRESS=
LOAD_WRITER=
LOAD_DIR=

load_start() {
  LOAD_DIR=$1
  "${LOAD_AS[@]}" mkdir -p "$LOAD_DIR"
  (cd "$LOAD_DIR" && exec "${LOAD_AS[@]}" stress-ng --cpu 16 --vm 4 --vm-bytes 4G --sock 2 \
    --timeout "$2" --quiet) &
  LOAD_STRESS=$!
  "${LOAD_AS[@]}" bash -c '
    while kill -0 "$1" 2> /dev/null; do
      dd if=/dev/zero of="$2/write" bs=1M count=8 conv=fsync status=none
      sleep 1
    done' load-writer "$LOAD_STRESS" "$LOAD_DIR" &
  LOAD_WRITER=$!
}

load_stop() {
  [[ -n $LOAD_STRESS ]] || return 0
  kill "$LOAD_STRESS" 2> /dev/null || true
  wait "$LOAD_STRESS" 2> /dev/null || true
  # The writer ends on its own once stress-ng is gone, within one write.
  wait "$LOAD_WRITER" 2> /dev/null || true
  "${LOAD_AS[@]}" rm -rf "$LOAD_DIR"
  LOAD_STRESS=
}

# A whole number of seconds, minutes or hours (600, 600s, 10m, 1h), from a second to a
# day, in seconds. The text is checked before any arithmetic: 1+1m is refused rather
# than counted as 61, and 08m is eight minutes rather than an octal error.
phase_seconds() {
  [[ $1 =~ ^([0-9]{1,6})([smh]?)$ ]] || return 1
  local n=$((10#${BASH_REMATCH[1]}))
  case ${BASH_REMATCH[2]} in
    m) n=$((n * 60)) ;;
    h) n=$((n * 3600)) ;;
  esac
  ((n >= 1 && n <= 86400)) || return 1
  echo "$n"
}

# A tool runs in the background and is waited for, because bash takes a trapped signal
# only once the foreground command ends: a stopped script would otherwise let the tool
# run out its phase, and a script that waits on another would go on to its next phase.
TOOL=
run_tool() {
  "$@" &
  TOOL=$!
  local status=0
  wait "$TOOL" || status=$?
  TOOL=
  return "$status"
}

# Sends the tool `signal` (TERM by default); one still running ten seconds later is
# sent TERM. rtla undoes its kernel tracing only on SIGINT: ended by TERM it leaves
# the tracer running.
stop_tool() {
  [[ -n $TOOL ]] || return 0
  kill -"${1:-TERM}" "$TOOL" 2> /dev/null || true
  for _ in {1..20}; do
    kill -0 "$TOOL" 2> /dev/null || break
    sleep 0.5
  done
  kill -TERM "$TOOL" 2> /dev/null || true
  wait "$TOOL" 2> /dev/null || true
  TOOL=
}
