#!/usr/bin/env bash
# Real-time target PC: catch whole-machine stalls with a timestamp and line them up
# with SMIs, the CPU temperature and clock.
#
#   bash watch-stalls.sh <out-dir> [duration, default 30m] [load | load+disk | idle, default load]
#                        [threshold us, default 300] [cyclictest: yes | no, default yes]
#
# cyclictest's histogram shows that every CPU stalled, not when. Here a busy loop on
# the last isolated CPU (nothing else runs there) notes every gap in its clock reads
# above the threshold with the monotonic time; SMIs are counted each second on the first
# housekeeping CPU (every CPU receives an SMI, so one CPU is enough and the isolated
# ones get no extra interrupts); every 10 s the CPU temperature is read from
# k10temp/coretemp (never through ACPI, whose methods may themselves enter firmware)
# and the clock of that housekeeping CPU. cyclictest runs as in measure-latency.sh on
# every other CPU. The load is measure-latency.sh's without the disk writer, which
# wrote about 375 MB/s to the build disk; load+disk adds it back. Stalls, SMI seconds
# and temperature samples share CLOCK_MONOTONIC (perf -I counts from it too), so a
# wall clock step during the run cannot pull them apart; the wall clock read next to
# the monotonic one in smi.start is used only to print times. Needs
# perf_event_paranoid <= 0 (quiet-for-measure.sh). See ADR-078.
set -euo pipefail

OUT=${1:?output directory}
DUR=${2:-30m}
MODE=${3:-load}
THRESHOLD=${4:-300}
CYCLICTEST=${5:-yes}
mkdir -p "$OUT"

ISOLATED=$(cat /sys/devices/system/cpu/isolated)
ONLINE=$(cat /sys/devices/system/cpu/online)
[[ -n $ISOLATED ]] || { echo "no isolated CPU to watch from (setup-2-isolate.sh)"; exit 1; }
read -r WATCH_CPU FIRST_CPU OTHER_CPUS SECONDS_TOTAL < <(python3 -c '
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
watch = max(isolated)
print(watch, min(set(online) - set(isolated)), ",".join(str(c) for c in online if c != watch), seconds)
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
FREQ=/sys/devices/system/cpu/cpu$FIRST_CPU/cpufreq/scaling_cur_freq

# The firmware TPM can bring SMIs on some boards, so every record says whether one was
# present and whether the kernel's random-number source reads it.
tpm_line() {
  local tpms rng
  tpms=$(ls /sys/class/tpm 2> /dev/null | tr '
' ' ')
  rng=$(cat /sys/class/misc/hw_random/rng_current 2> /dev/null || echo none)
  if [[ -n $tpms ]]; then
    echo "tpm: on (${tpms% }, hwrng $rng)"
  else
    echo "tpm: off (no device, hwrng $rng)"
  fi
}

{
  uname -rv
  echo "isolated: $ISOLATED  watch cpu: $WATCH_CPU  smi and clock on cpu: $FIRST_CPU ($SMI_EVENT)"
  echo "mode: $MODE  duration: $DUR  threshold: $THRESHOLD us  cyclictest: $CYCLICTEST on $OTHER_CPUS"
  echo "temperature: ${TEMP:-none}"
  tpm_line
  swapon --show --noheadings
  date -Is
} > "$OUT/system.txt"

if [[ $MODE == load* ]]; then
  disk=()
  if [[ $MODE == load+disk ]]; then
    mkdir -p /data/build/stress
    disk=(--hdd 2 --temp-path /data/build/stress)
  fi
  stress-ng --cpu 16 --vm 4 --vm-bytes 4G "${disk[@]}" --sock 2 --timeout "$SECONDS_TOTAL" --quiet &
  STRESS=$!
fi

python3 -c 'import time; print(time.monotonic(), time.time())' > "$OUT/smi.start"
perf stat -C "$FIRST_CPU" -e "$SMI_EVENT" -I 1000 -x, -o "$OUT/smi.csv" -- sleep "$SECONDS_TOTAL" &
PERF=$!

python3 - "$TEMP" "$FREQ" "$SECONDS_TOTAL" > "$OUT/temp.txt" <<'EOF' &
import sys, time
temp, freq, seconds = sys.argv[1], sys.argv[2], int(sys.argv[3])
def read(path):
    try:
        with open(path) as f:
            return int(f.read())
    except (OSError, ValueError):
        return 0
end = time.monotonic() + seconds
while (now := time.monotonic()) < end:
    print(f"{now:.3f} {read(temp)} {read(freq)}", flush=True)
    time.sleep(10)
EOF

if [[ $CYCLICTEST == yes ]]; then
  taskset -c "$OTHER_CPUS" cyclictest --mlockall --smp --priority=95 --interval=1000 \
    --histogram=2000 --histfile="$OUT/cyclictest.hist" --duration="$SECONDS_TOTAL" --quiet --laptop \
    > "$OUT/cyclictest.txt" 2>&1 &
  CYCLIC=$!
fi

# Puts the stall records on disk once a second from the housekeeping CPU: a power loss
# loses at most the last second, and the watch loop never waits on the disk, which
# would leave it blind to the next stall of an SMI burst.
: > "$OUT/stalls.txt"
taskset -c "$FIRST_CPU" bash -c 'while sleep 1; do sync -d "$1"; done' _ "$OUT/stalls.txt" &
SYNCER=$!

python3 - "$WATCH_CPU" "$THRESHOLD" "$SECONDS_TOTAL" "$OUT/stalls.txt" <<'EOF'
import ctypes, os, sys, time
cpu, threshold_us, seconds, out = int(sys.argv[1]), int(sys.argv[2]), int(sys.argv[3]), sys.argv[4]
os.sched_setaffinity(0, {cpu})
ctypes.CDLL(None).mlockall(3)  # MCL_CURRENT | MCL_FUTURE: no page faults inside the loop
mono = time.monotonic_ns
threshold = threshold_us * 1000
# Each stall is handed to the kernel as it happens (the syncer puts it on disk within a
# second). The write is timed out of the loop: the clock restarts after it.
with open(out, 'a') as f:
    prev = mono()
    end = prev + seconds * 1_000_000_000
    while prev < end:
        now = mono()
        if now - prev > threshold:
            f.write(f"{now / 1e9:.6f} {(now - prev) // 1000}\n")
            f.flush()
            now = mono()
        prev = now
EOF
kill "$SYNCER" 2> /dev/null || true
wait "$SYNCER" 2> /dev/null || true
sync -d "$OUT/stalls.txt"

wait "$PERF" || true
if [[ $CYCLICTEST == yes ]]; then wait "$CYCLIC" || true; fi
if [[ $MODE == load* ]]; then
  wait "$STRESS" || true
  rm -rf /data/build/stress
fi
wait

python3 - "$OUT" "$OTHER_CPUS" <<'EOF' | tee "$OUT/summary.txt"
import os, sys, time
out, other_cpus = sys.argv[1], [int(c) for c in sys.argv[2].split(',')]
# Every time below is CLOCK_MONOTONIC seconds; only clock() turns one into a wall time.
start, wall_at_start = map(float, open(f"{out}/smi.start").read().split())
smi = []  # (time at the end of each one-second interval, SMIs in it)
for line in open(f"{out}/smi.csv"):
    parts = line.strip().split(',')
    if len(parts) > 1 and parts[0][:1].isdigit() and parts[1].isdigit():
        smi.append((start + float(parts[0]), int(parts[1])))
stalls = [tuple(map(float, l.split())) for l in open(f"{out}/stalls.txt") if l.strip()]
samples = []
for l in open(f"{out}/temp.txt"):
    if l.strip():
        t, c, f = l.split()
        samples.append((float(t), int(c), int(f)))

def clock(t):
    return time.strftime('%H:%M:%S', time.localtime(wall_at_start + t - start))

def state_at(t):
    near = [(c, f) for s, c, f in samples if abs(s - t) <= 10]
    return f"{near[0][0] / 1000:.0f} C {near[0][1] / 1e6:.2f} GHz" if near else "-"

def in_second(t, at):
    # The interval ending at t, with slack for the gap between perf's start and smi.start.
    return t - 1.5 <= at <= t + 0.5

smi_seconds = [(t, n) for t, n in smi if n]
print(f"stalls over threshold: {len(stalls)}  seconds with smi: {len(smi_seconds)}  smi total: {sum(n for _, n in smi)}")
if samples:
    temps = [c for _, c, _ in samples if c]
    freqs = [f for _, _, f in samples if f]
    if temps:
        print(f"temperature: {min(temps) / 1000:.0f}-{max(temps) / 1000:.0f} C")
    if freqs:
        print(f"clock (cpu of the smi counter): {min(freqs) / 1e6:.2f}-{max(freqs) / 1e6:.2f} GHz")
if os.path.exists(f"{out}/cyclictest.hist"):
    rows, maxes, overflows = [], [], []
    for line in open(f"{out}/cyclictest.hist"):
        if line.startswith('# Max Latencies:'):
            maxes = [int(v) for v in line.split(':')[1].split()]
        elif line.startswith('# Histogram Overflows:'):
            overflows = [int(v) for v in line.split(':')[1].split()]
        elif line[:1].isdigit():
            rows.append([int(v) for v in line.split()])
    # Histogram column N is the N-th CPU cyclictest was allowed to run on.
    columns = len(rows[0]) - 1 if rows else 0
    if columns != len(other_cpus) or len(overflows) != columns or len(maxes) != columns:
        # The stall and SMI lines below do not depend on cyclictest, so they still print.
        print(f"cyclictest histogram not read: {columns} CPU columns, {len(overflows)} overflow "
              f"and {len(maxes)} max counts, expected {len(other_cpus)} ({','.join(map(str, other_cpus))})")
    else:
        # Overflows are samples past the histogram's 2000 us, so all of them are over 500 us.
        over = [sum(r[c + 1] for r in rows if r[0] >= 500) + overflows[c] for c in range(columns)]
        print("cyclictest max us: " + " ".join(f"{c}:{m}" for c, m in zip(other_cpus, maxes)))
        print("cyclictest samples over 500 us: " + " ".join(f"{c}:{n}" for c, n in zip(other_cpus, over)))
for at, gap in stalls:
    hit = sum(n for t, n in smi if in_second(t, at))
    print(f"stall {clock(at)}  {gap:6.0f} us  smi in that second: {hit}  {state_at(at)}")
for t, n in smi_seconds:
    near = [g for at, g in stalls if in_second(t, at)]
    print(f"smi   {clock(t)}  x{n}  stall in that second: {f'{max(near):.0f} us' if near else '-'}  {state_at(t)}")
EOF
touch "$OUT/done"
