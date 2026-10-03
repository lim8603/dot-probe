#!/usr/bin/env python3
"""Per-CPU table from an `rtla timerlat hist` file, in the layout of measure-latency.sh.

    python3 summarize-timerlat.py <file.hist> [isolated CPU list, default: this machine's]

The wakeup column is the user-space thread (Usr) when rtla ran user threads, which
is what cyclictest measures; otherwise the kernel thread (Thr). IRQ is the timer
interrupt's own delay, so wakeup minus IRQ is time spent getting the thread running.
"""
import sys

ISOLATED_FILE = "/sys/devices/system/cpu/isolated"

cols, rows, stats = None, [], {}
for line in open(sys.argv[1]):
    f = line.split()
    if not f:
        continue
    if f[0] == 'ALL:':
        break  # whole-system totals follow; the per-CPU rows are done
    if f[0] == 'Index':
        cols = f[1:]
    elif f[0].isdigit() and cols:
        rows.append([int(v) for v in f])
    elif cols and f[0].endswith(':'):
        stats[f[0][:-1]] = f[1:]
if not cols or 'max' not in stats:
    sys.exit('no histogram in ' + sys.argv[1])

if len(sys.argv) > 2:
    iso_text = sys.argv[2]
else:
    try:
        iso_text = open(ISOLATED_FILE).read()
    except OSError:
        iso_text = ''
isolated = set()
for part in filter(None, iso_text.strip().split(',')):
    lo, _, hi = part.partition('-')
    isolated.update(range(int(lo), int(hi or lo) + 1))

kind = 'Usr' if any(c.startswith('Usr-') for c in cols) else 'Thr'


def p999(c):
    counts = [r[c + 1] for r in rows]
    total = sum(counts) + int(stats['over'][c])
    seen = 0
    for us, n in zip((r[0] for r in rows), counts):
        seen += n
        if seen >= total * 0.999:
            return us
    return '>max'


print(f"wakeup = {kind} thread, us")
print(f"{'cpu':>4} {'iso':>3} {'p99.9':>7} {'max':>7} {'irq max':>8} {'overflow':>9}")
for c, name in enumerate(cols):
    if name.startswith(kind + '-'):
        cpu = name[4:]
        irq = cols.index('IRQ-' + cpu)
        mark = 'rt' if int(cpu) in isolated else ''
        print(f"{int(cpu):>4} {mark:>3} {p999(c):>7} {stats['max'][c]:>7} {stats['max'][irq]:>8} {stats['over'][c]:>9}")
