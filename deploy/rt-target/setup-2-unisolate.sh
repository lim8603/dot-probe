#!/usr/bin/env bash
# Real-time target PC: undo setup-2-isolate.sh - every CPU back in ordinary use.
#
#   sudo bash setup-2-unisolate.sh
#
# Removes the drop-in setup-2-isolate.sh wrote and regenerates the boot menu; the
# reboot after it brings the kernel up with no isolated CPU, no tickless CPU and
# interrupts free to go anywhere. The distribution's /etc/default/grub was never
# touched, so nothing else needs restoring. setup-2-isolate.sh puts it back. The
# drive server then runs its real-time threads unpinned (mode "auto"), and a model
# that requires real time still starts on a PREEMPT_RT kernel. See ADR-078.
set -euo pipefail

DROPIN=/etc/default/grub.d/90-probe-realtime.cfg

if [[ -f $DROPIN ]]; then
  echo "== removing $DROPIN:"
  cat "$DROPIN"
  rm -f "$DROPIN"
  update-grub
  echo
  echo "Done. Reboot, then check that nothing is isolated:"
else
  echo "== $DROPIN is not there: nothing to undo"
  echo "Check what the running kernel was booted with:"
fi
echo "  cat /sys/devices/system/cpu/isolated /sys/devices/system/cpu/nohz_full /proc/irq/default_smp_affinity"
