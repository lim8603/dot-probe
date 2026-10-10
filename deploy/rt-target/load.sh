# The measurement load, sourced by measure-latency.sh, trace-latency.sh and certify.sh
# so every step measures under the same one: CPU, memory and sockets with stress-ng,
# and disk writes at a steady 8 MB/s with fsync. stress-ng --hdd has no rate limit and
# wrote about 375 MB/s, wearing the SSD without changing what the measurement shows.
#
#   load_start <dir> <duration>  start the load, ending by itself after <duration>
#   load_stop                    stop it and remove <dir>; does nothing when stopped
#
# Every load process runs through LOAD_AS (empty: as the caller), so a script running
# as root writes nothing under the user's directories with root's rights.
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

# A duration as stress-ng and sleep take it (N, Ns, Nm, Nh), in whole seconds.
load_seconds() {
  case $1 in
    *s) echo "${1%s}" ;;
    *m) echo $((${1%m} * 60)) ;;
    *h) echo $((${1%h} * 3600)) ;;
    *) echo "$1" ;;
  esac
}
