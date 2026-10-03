#!/usr/bin/env bash
# Real-time target PC: isolate the real-time cores through the kernel command line.
#
#   sudo bash setup-2-isolate.sh [physical cores, default 2]
#
# rt-cpus.py picks the cores from the topology; nothing here names a CPU number.
# The drive server pins its real-time threads to /sys/devices/system/cpu/isolated,
# so after the reboot it finds these cores on its own.
#   isolcpus=managed_irq,domain  no scheduler balancing and no managed IRQs there
#   nohz_full                    no periodic tick while one task runs
#   rcu_nocbs                    RCU callbacks run elsewhere
#   irqaffinity                  other IRQs default to the housekeeping CPUs
# Settings live in a drop-in so the distribution's /etc/default/grub stays untouched.
# See ADR-078.
set -euo pipefail

CORES=${1:-2}
HERE=$(cd "$(dirname "$0")" && pwd)
DROPIN=/etc/default/grub.d/90-probe-realtime.cfg

read -r ISOLATED HOUSEKEEPING < <(python3 "$HERE/rt-cpus.py" "$CORES")
ARGS="isolcpus=managed_irq,domain,$ISOLATED nohz_full=$ISOLATED rcu_nocbs=$ISOLATED irqaffinity=$HOUSEKEEPING"

echo "== isolated $ISOLATED · housekeeping $HOUSEKEEPING"
mkdir -p /etc/default/grub.d
cat > "$DROPIN" <<EOF
# Real-time core isolation for the Probe drive server (deploy/rt-target/setup-2-isolate.sh).
GRUB_CMDLINE_LINUX_DEFAULT="\$GRUB_CMDLINE_LINUX_DEFAULT $ARGS"
EOF
cat "$DROPIN"
update-grub

echo
echo "Done. Reboot, then check:"
echo "  cat /sys/devices/system/cpu/isolated /sys/devices/system/cpu/nohz_full /proc/irq/default_smp_affinity"
