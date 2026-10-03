#!/usr/bin/env bash
# Real-time target PC: catch whole-machine stalls with a timestamp and line them up
# with SMIs and the CPU temperature.
#
#   bash watch-stalls.sh <out-dir> [duration, default 30m] [load|idle, default load] [threshold us, default 300]
#
# cyclictest's histogram shows that every CPU stalled, not when. Here a busy loop on
# the last isolated CPU (nothing else runs there) notes every gap in its clock reads
# above the threshold with the wall time; SMIs are counted each second on the first
# housekeeping CPU (every CPU receives an SMI, so one CPU is enough and the isolated
# ones get no extra interrupts); the CPU temperature is read every 10 s from
# k10temp/coretemp, never through ACPI, whose methods may themselves enter firmware.
# The load is measure-latency.sh's. Needs perf_event_paranoid <= 0
# (quiet-for-measure.sh). See ADR-078.
set -euo pipefail

OUT=${1:?output directory}
DUR=${2:-30m}
MODE=${3:-load}
THRESHOLD=${4:-300}
mkdir -p "$OUT"

ISOLATED=$(cat /sys/devices/system/cpu/isolated)
ONLINE=$(cat /sys/devices/system/cpu/online)
[[ -n $ISOLATED ]] || { echo "no isolated CPU to watch from (setup-2-isolate.sh)"; exit 1; }
read -r WATCH_CPU FIRST_CPU SECONDS_TOTAL < <(python3 -c '
import sys
def cpus(text):
    out = []
    for part in filter(None, text.strip().split(",")):
        lo, _, hi = part.partition("-")
        out.extend(range(int(lo), int(hi or lo) + 1))
    return out
isolated, online, dur = cpus(sys.argv[1]), cpus(sys.argv[2]), sys.argv[3]
unit = {"s": 1, "m": 60, "h": 3600}
seconds = int(float(dur[:-1]) * unit[dur[-1]]) if dur[-1] in unit else int(dur)
print(max(isolated), min(set(online) - set(isolated)), seconds)
' "$ISOLATED" "$ONLINE" "$DUR")

SMI_EVENT=
for event in ls_smi_rx msr/smi/; do
  if perf stat -a -e "$event" -x, -- true > /dev/null 2>&1; then SMI_EVENT=$event; break; fi
done
[[ -n $SMI_EVENT ]] || { echo "perf cannot count SMIs system-wide (quiet-for-measure.sh)"; exit 1; }
TEMP=
for hw in /sys/class/hwmon/hwmon*; do
  case $(cat "$hw/name") in k10temp|coretemp) TEMP=$hw/temp1_input; break ;; esac
done

{
  uname -rv
  echo "isolated: $ISOLATED  watch cpu: $WATCH_CPU  smi counted on cpu: $FIRST_CPU ($SMI_EVENT)"
  echo "mode: $MODE  duration: $DUR  threshold: $THRESHOLD us  temperature: ${TEMP:-none}"
  swapon --show --noheadings
  date -Is
} > "$OUT/system.txt"

if [[ $MODE == load ]]; then
  mkdir -p /data/build/stress
  stress-ng --cpu 16 --vm 4 --vm-bytes 4G --hdd 2 --temp-path /data/build/stress \
    --sock 2 --timeout "$SECONDS_TOTAL" --quiet &
  STRESS=$!
fi

date +%s.%N > "$OUT/smi.start"
perf stat -C "$FIRST_CPU" -e "$SMI_EVENT" -I 1000 -x, -o "$OUT/smi.csv" -- sleep "$SECONDS_TOTAL" &
PERF=$!

if [[ -n $TEMP ]]; then
  (
    end=$(( $(date +%s) + SECONDS_TOTAL ))
    while (( $(date +%s) < end )); do echo "$(date +%s) $(cat "$TEMP")"; sleep 10; done
  ) > "$OUT/temp.txt" &
fi

python3 - "$WATCH_CPU" "$THRESHOLD" "$SECONDS_TOTAL" "$OUT/stalls.txt" <<'EOF'
import ctypes, os, sys, time
cpu, threshold_us, seconds, out = int(sys.argv[1]), int(sys.argv[2]), int(sys.argv[3]), sys.argv[4]
os.sched_setaffinity(0, {cpu})
ctypes.CDLL(None).mlockall(3)  # MCL_CURRENT | MCL_FUTURE: no page faults inside the loop
mono, wall = time.monotonic_ns, time.time_ns
threshold = threshold_us * 1000
events = []
prev = mono()
end = prev + seconds * 1_000_000_000
while prev < end:
    now = mono()
    if now - prev > threshold:
        events.append((wall(), (now - prev) // 1000))
    prev = now
with open(out, 'w') as f:
    for at, gap_us in events:
        f.write(f"{at / 1e9:.6f} {gap_us}\n")
EOF

wait "$PERF" || true
if [[ $MODE == load ]]; then
  wait "$STRESS" || true
  rm -rf /data/build/stress
fi
wait

python3 - "$OUT" <<'EOF' | tee "$OUT/summary.txt"
import os, sys, time
out = sys.argv[1]
start = float(open(f"{out}/smi.start").read())
smi = []  # (wall time at the end of each one-second interval, SMIs in it)
for line in open(f"{out}/smi.csv"):
    parts = line.strip().split(',')
    if len(parts) > 1 and parts[0][:1].isdigit() and parts[1].isdigit():
        smi.append((start + float(parts[0]), int(parts[1])))
stalls = [tuple(map(float, l.split())) for l in open(f"{out}/stalls.txt") if l.strip()]
temps = []
if os.path.exists(f"{out}/temp.txt"):
    temps = [tuple(map(int, l.split())) for l in open(f"{out}/temp.txt") if l.strip()]

def clock(t):
    return time.strftime('%H:%M:%S', time.localtime(t))

def temp_at(t):
    near = [c for s, c in temps if abs(s - t) <= 10]
    return f"{near[0] / 1000:.0f} C" if near else "-"

def in_second(t, at):
    # The interval ending at t, with slack for the gap between perf's start and smi.start.
    return t - 1.5 <= at <= t + 0.5

smi_seconds = [(t, n) for t, n in smi if n]
print(f"stalls over threshold: {len(stalls)}  seconds with smi: {len(smi_seconds)}  smi total: {sum(n for _, n in smi)}")
if temps:
    print(f"temperature: {min(c for _, c in temps) / 1000:.0f}-{max(c for _, c in temps) / 1000:.0f} C")
for at, gap in stalls:
    hit = sum(n for t, n in smi if in_second(t, at))
    print(f"stall {clock(at)}  {gap:6.0f} us  smi in that second: {hit}  temperature {temp_at(at)}")
for t, n in smi_seconds:
    near = [g for at, g in stalls if in_second(t, at)]
    print(f"smi   {clock(t)}  x{n}  stall in that second: {f'{max(near):.0f} us' if near else '-'}  temperature {temp_at(t)}")
EOF
touch "$OUT/done"
