#!/usr/bin/env bash
# Real-time target PC, phase 1 root setup (ADR-078, TASK-195 P5).
# Guide: .cowork/04_implementation/rt_target_pc_guide.md
#
#   sudo bash setup-1-root.sh <build-partition> <db-partition>
#   e.g. sudo bash setup-1-root.sh /dev/nvme0n1p1 /dev/nvme2n1p1
#
# Both partitions must already hold ext4. Existing files are kept and listed.
# The kernel command line is left alone: the untuned baseline is measured first.
set -euo pipefail

BUILD_DEV=${1:?build partition (cargo target), e.g. /dev/nvme0n1p1}
DB_DEV=${2:?db partition (SQLite / InfluxDB), e.g. /dev/nvme2n1p1}
USER_NAME=${SUDO_USER:?run through sudo so the owner is the invoking user}

uuid_of() {
  local uuid
  uuid=$(blkid -s UUID -o value "$1")
  [[ -n $uuid && $(blkid -s TYPE -o value "$1") == ext4 ]] || { echo "$1 is not an ext4 partition" >&2; exit 1; }
  echo "$uuid"
}

mount_data() {
  local dev=$1 dir=$2 uuid
  uuid=$(uuid_of "$dev")
  mkdir -p "$dir"
  grep -q "$uuid" /etc/fstab || echo "UUID=$uuid $dir ext4 defaults,noatime,nofail 0 2" >> /etc/fstab
}

echo "== [1/4] data disks -> /data/build, /data/db"
mount_data "$BUILD_DEV" /data/build
mount_data "$DB_DEV" /data/db
systemctl daemon-reload
mount -a
chown "$USER_NAME:$USER_NAME" /data/build /data/db
df -h /data/build /data/db
echo "-- existing entries:"; ls -A /data/build /data/db

echo "== [2/4] PREEMPT_RT kernel + tools"
apt-get update
apt-get install -y \
  linux-image-realtime linux-headers-realtime linux-tools-realtime linux-tools-common \
  rt-tests stress-ng trace-cmd \
  build-essential pkg-config protobuf-compiler git curl gdb lldb

echo "== [3/4] realtime limits for group 'realtime'"
getent group realtime >/dev/null || groupadd --system realtime
usermod -aG realtime "$USER_NAME"
cat > /etc/security/limits.d/99-realtime.conf <<'EOF'
# Probe drive server: SCHED_FIFO and mlockall (ADR-078).
@realtime   -   rtprio    95
@realtime   -   memlock   unlimited
EOF

echo "== [4/4] boot entries"
grep -E "menuentry '" /boot/grub/grub.cfg | sed -E "s/^\s*(menuentry '[^']*').*/\1/" | head -8
echo
echo "Done. Reboot to start the realtime kernel:  sudo reboot"
