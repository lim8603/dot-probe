#!/usr/bin/env bash
# Real-time target PC: robot memory policy - no disk swap, a small compressed swap in RAM.
#
#   sudo bash setup-3-memory.sh
#
# Disk swap turns memory pressure into NVMe writes: on the CPU doing the write the
# timer interrupt was held off for 1.4 ms, and every robot wears its SSD. Running
# short of memory should show up as an alarm, not as a robot that slowly gets
# sluggish, so the only swap left is zram, sized to absorb a spike. Memory and
# pressure (PSI) reporting and OOM protection of the drive server and agent belong
# to the install packaging. Takes effect without a reboot. See ADR-078.
set -euo pipefail

echo "== [1/2] disk swap off"
while read -r name type _; do
  [[ $name == /dev/zram* ]] && continue
  [[ $type == file || $type == partition ]] || continue
  swapoff "$name"
  echo "swapoff $name"
done < <(swapon --show=NAME,TYPE --noheadings)
# Comment out every swap entry so it stays off after a reboot.
sed -i -E 's|^([^#].*\sswap\s.*)$|# disabled by setup-3-memory.sh: \1|' /etc/fstab
grep -n swap /etc/fstab || true
[[ -f /swap.img ]] && rm -f /swap.img && echo "removed /swap.img"

echo "== [2/2] zram swap: a quarter of RAM, at most 4 GiB"
apt-get install -y systemd-zram-generator
cat > /etc/systemd/zram-generator.conf <<'EOF'
# Robot memory policy (deploy/rt-target/setup-3-memory.sh).
[zram0]
zram-size = min(ram / 4, 4096)
compression-algorithm = zstd
EOF
systemctl daemon-reload
systemctl restart systemd-zram-setup@zram0.service

echo
swapon --show
cat /proc/sys/vm/swappiness
