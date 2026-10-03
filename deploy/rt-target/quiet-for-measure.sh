#!/usr/bin/env bash
# Real-time target PC: quiet the machine for a measurement run - desktop, background
# services and timers stopped, system-wide perf counters allowed, until the next reboot.
#
#   sudo bash quiet-for-measure.sh
#
# A robot runs headless, so a quiet target is closer to a robot than the desktop
# install it was set up from. Nothing is disabled or uninstalled: a reboot brings
# everything back. Kept: SSH, networking (Wi-Fi is the robot's link, so its secret
# must be stored system-wide), time sync, logging, udev, D-Bus, logind and oomd.
# The desktop switch also stops the power profile daemon; the energy/performance
# setting it last applied stays in place. See ADR-078.
set -euo pipefail

echo "== [1/4] desktop off (multi-user.target until the next reboot)"
systemctl isolate multi-user.target
# Per-user service managers (pipewire, evolution, gvfs ...) outlive the desktop
# while an SSH session is open; they start again on demand.
systemctl stop 'user@*.service' || true

echo "== [2/4] background services"
for unit in cups.socket cups.service cups-browsed.service avahi-daemon.socket avahi-daemon.service \
  bluetooth.service ModemManager.service fwupd.service snapd.socket snapd.service \
  unattended-upgrades.service colord.service switcheroo-control.service bolt.service \
  udisks2.service upower.service accounts-daemon.service rtkit-daemon.service \
  cron.service rsyslog.service; do
  if systemctl is-active --quiet "$unit"; then
    systemctl stop "$unit"
    echo "stopped $unit"
  fi
done

echo "== [3/4] timers"
systemctl stop '*.timer'

echo "== [4/4] perf counters for the measuring user (SMI count in measure-latency.sh)"
sysctl -w kernel.perf_event_paranoid=0

echo
echo "running services:"
systemctl list-units --type=service --state=running --no-legend --plain | awk '{print "  " $1}'
echo "active timers: $(systemctl list-units --type=timer --state=active --no-legend | wc -l)"
nmcli -t -f DEVICE,STATE device status | grep -v unmanaged || true
