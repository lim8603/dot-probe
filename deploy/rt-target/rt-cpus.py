#!/usr/bin/env python3
"""Picks the CPUs to isolate for real-time threads from this machine's topology.

    python3 rt-cpus.py [physical cores, default 2]   ->  "<isolated> <housekeeping>"

The rule is positional so every robot of a platform gets the same answer without
anyone writing CPU numbers by hand:

- Whole physical cores: SMT siblings share execution units and L1/L2, so a busy
  sibling is jitter for its partner. Both siblings are isolated together.
- Never the core holding CPU 0: the boot CPU keeps legacy interrupts and kernel
  housekeeping.
- The last cores by CPU number: the kernel and tools fill from the low end.

Firmware numbers the CPUs (siblings as n and n+8 on one board, n and n+1 on
another), so the cores are found through `thread_siblings_list`, never assumed.
Performance ranking (CPPC) is deliberately ignored: it differs chip by chip and
the control periods need determinism, not peak clock. See ADR-078.
"""
import glob
import os
import sys


def cpu_list(cpus):
    """Formats CPU numbers in the kernel's list syntax (`6-7,14-15`)."""
    cpus = sorted(cpus)
    out, start = [], None
    for i, c in enumerate(cpus):
        if start is None:
            start = c
        if i + 1 == len(cpus) or cpus[i + 1] != c + 1:
            out.append(str(start) if start == c else f"{start}-{c}")
            start = None
    return ",".join(out)


def parse_list(text):
    cpus = []
    for part in text.strip().split(","):
        lo, _, hi = part.partition("-")
        cpus.extend(range(int(lo), int(hi or lo) + 1))
    return cpus


def physical_cores(root="/sys/devices/system/cpu"):
    """Groups online CPUs into physical cores, ordered by their lowest CPU number."""
    cores = set()
    for path in glob.glob(os.path.join(root, "cpu[0-9]*", "topology", "thread_siblings_list")):
        with open(path) as f:
            cores.add(tuple(parse_list(f.read())))
    return sorted(cores)


def pick(cores, count):
    candidates = [c for c in cores if 0 not in c]
    if count < 1 or count > len(candidates) - 1:
        raise ValueError(f"{count} isolated cores leave no housekeeping core besides CPU 0's")
    isolated = [cpu for core in candidates[-count:] for cpu in core]
    housekeeping = [cpu for core in cores for cpu in core if cpu not in isolated]
    return isolated, housekeeping


if __name__ == "__main__":
    count = int(sys.argv[1]) if len(sys.argv) > 1 else 2
    try:
        isolated, housekeeping = pick(physical_cores(), count)
    except ValueError as e:
        sys.exit(str(e))
    print(cpu_list(isolated), cpu_list(housekeeping))
