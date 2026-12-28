#!/usr/bin/env bash
# Real-time target PC, phase 4 root setup: Docker for the data tier the test suites use.
#
#   sudo bash setup-4-docker.sh
#
# Installs Docker Engine and the compose plugin from the Ubuntu archive, keeps Docker's
# data on /data/db, and lets the invoking user run docker without sudo (from the next
# login). Containers run on the housekeeping CPUs only: the isolated ones are out of the
# scheduler's balancing (isolcpus=domain). Stop the data tier before a latency
# measurement: its databases are load the measurement does not expect.
set -euo pipefail

USER_NAME=${SUDO_USER:?run through sudo so the docker group is given to the invoking user}
DATA_ROOT=/data/db/docker

findmnt /data/db >/dev/null || { echo "/data/db is not mounted (setup-1-root.sh)" >&2; exit 1; }

echo "== [1/3] packages"
apt-get update -q
apt-get install -y -q docker.io docker-compose-v2

echo "== [2/3] data root -> $DATA_ROOT"
mkdir -p "$DATA_ROOT" /etc/docker
if [[ -f /etc/docker/daemon.json ]] && ! grep -q "\"$DATA_ROOT\"" /etc/docker/daemon.json; then
  echo "/etc/docker/daemon.json exists with another setting; left as it is:" >&2
  cat /etc/docker/daemon.json >&2
else
  cat > /etc/docker/daemon.json <<JSON
{
  "data-root": "$DATA_ROOT",
  "log-driver": "local",
  "log-opts": { "max-size": "10m", "max-file": "3" }
}
JSON
fi
systemctl enable --now docker
systemctl restart docker

echo "== [3/3] docker group for $USER_NAME"
usermod -aG docker "$USER_NAME"

docker info --format 'docker {{.ServerVersion}} · data root {{.DockerRootDir}}'
docker compose version
echo "done. $USER_NAME runs docker without sudo from the next login."
