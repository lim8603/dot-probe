#!/usr/bin/env bash
# Real-time target PC: let the measuring user run the kernel tracers without a
# password, so certify.sh runs its tracing step unattended.
#
#   sudo bash setup-5-measure-sudo.sh
#
# What may run as root is a root-owned copy of trace-latency.sh and its helpers in
# /usr/local/lib/probe-rt, never the repository's files: those belong to the user,
# who could otherwise edit them into anything and run it as root. The sudoers rule
# names that one path, with any arguments; the tracer writes as root only in a
# directory it makes for itself and hands the results over as the user. Run this
# again whenever trace-latency.sh, summarize-timerlat.py or load.sh changes;
# certify.sh uses the copy only while it matches the repository and says so in the
# record otherwise. See ADR-078.
set -euo pipefail

USER_NAME=${SUDO_USER:?run through sudo, as the user who measures}
HERE=$(cd "$(dirname "$0")" && pwd)
LIB=/usr/local/lib/probe-rt
RULE=/etc/sudoers.d/probe-rt-measure

echo "== [1/2] root-owned copy in $LIB"
install -d -o root -g root -m 0755 "$LIB"
install -o root -g root -m 0755 "$HERE/trace-latency.sh" "$LIB/trace-latency.sh"
install -o root -g root -m 0644 "$HERE/summarize-timerlat.py" "$LIB/summarize-timerlat.py"
install -o root -g root -m 0644 "$HERE/load.sh" "$LIB/load.sh"
ls -l "$LIB"

echo "== [2/2] sudoers rule $RULE"
TMP=$(mktemp)
trap 'rm -f "$TMP"' EXIT
cat > "$TMP" <<EOF
# The measuring user runs the kernel tracers without a password
# (deploy/rt-target/setup-5-measure-sudo.sh).
$USER_NAME ALL=(root) NOPASSWD: $LIB/trace-latency.sh
EOF
visudo -cf "$TMP"
install -o root -g root -m 0440 "$TMP" "$RULE"
cat "$RULE"

echo
echo "Done. Check as $USER_NAME: sudo -n -l $LIB/trace-latency.sh"
