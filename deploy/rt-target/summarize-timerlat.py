#!/usr/bin/env python3
"""Per-CPU table from an `rtla timerlat hist` file, in the layout of measure-latency.sh.

    python3 summarize-timerlat.py <file.hist>

The wakeup column is the user-space thread (Usr) when rtla ran user threads, which
is what cyclictest measures; otherwise the kernel thread (Thr). IRQ is the timer
interrupt's own delay, so wakeup minus IRQ is time spent getting the thread running.
"""
import sys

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
print(f"{'cpu':>4} {'p99.9':>7} {'max':>7} {'irq max':>8} {'overflow':>9}")
for c, name in enumerate(cols):
    if name.startswith(kind + '-'):
        cpu = name[4:]
        irq = cols.index('IRQ-' + cpu)
        print(f"{int(cpu):>4} {p999(c):>7} {stats['max'][c]:>7} {stats['max'][irq]:>8} {stats['over'][c]:>9}")
