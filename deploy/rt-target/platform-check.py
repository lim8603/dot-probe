#!/usr/bin/env python3
"""Sets measure-latency.sh runs side by side for a platform profile and judges each.

    python3 platform-check.py <out-dir>[=label] ... [--budget-us 500]

Meant for one platform measured under different firmware settings, above all with
the TPM on and with it off: on some boards the firmware TPM brings SMIs (firmware
stopping every CPU at once, out of the kernel's sight), on others it does not, so
whether to turn it off is decided from the measurement of that platform. Prints a
Markdown table to paste into the platform profile, one line per run and phase.

A run passes a phase when its isolated CPUs stayed within the budget (the safety
loop's period by default) with no sample past the histogram. SMIs are shown, not
judged: one that never stretched an isolated CPU past the budget does no harm, but
a run that saw none says nothing about a rarer one, so compare the runs' lengths
with how often SMIs came in the run that saw them. The TPM state is read from
system.txt; a label after `=` names a run recorded before it was. See ADR-078.
"""
import argparse
import pathlib
import re
import sys

PHASES = ("idle", "load")
# cyclictest runs every CPU at a 1 ms period.
PERIOD_S = 0.001


def read_summary(path):
    """Rows of (cpu, isolated, samples, p99.9 or None, max, overflow), SMIs per CPU
    as (low, high) or None, and swap pages written or None."""
    rows, smi, swap = [], None, None
    for line in path.read_text().splitlines():
        parts = line.split()
        if line.startswith("smi per cpu:"):
            m = re.match(r"smi per cpu: (\d+)-(\d+)", line)
            smi = (int(m.group(1)), int(m.group(2))) if m else None
        elif line.startswith("swap pages written:"):
            swap = int(line.split(":")[1])
        elif parts and parts[0].isdigit():
            isolated = parts[1] == "rt"
            rest = parts[2:] if isolated else parts[1:]
            samples, p999, peak, overflow = rest
            rows.append((
                int(parts[0]),
                isolated,
                int(samples),
                None if p999.startswith(">") else int(p999),
                int(peak),
                int(overflow),
            ))
    return rows, smi, swap


def tpm_state(out_dir):
    system = out_dir / "system.txt"
    if system.exists():
        for line in system.read_text().splitlines():
            if line.startswith("tpm:"):
                return line.split(":", 1)[1].strip()
    return "not recorded"


def phase_line(label, tpm, phase, rows, smi, swap, budget_us):
    isolated = [r for r in rows if r[1]]
    if not isolated:
        sys.exit(f"{label} {phase}: no isolated CPU in the summary (setup-2-isolate.sh)")
    minutes = max(r[2] for r in rows) * PERIOD_S / 60
    worst_all = max(r[4] for r in rows)
    worst_iso = max(r[4] for r in isolated)
    p999 = [r[3] for r in isolated]
    p999_iso = ">2000" if None in p999 else str(max(p999))
    overflow = sum(r[5] for r in rows)
    if smi is None:
        smi_text, rate = "not counted", "-"
    else:
        smi_text = f"{smi[0]}" if smi[0] == smi[1] else f"{smi[0]}-{smi[1]}"
        rate = f"{smi[1] / (minutes / 60):.1f}"
    verdict = "pass" if worst_iso <= budget_us and overflow == 0 else "FAIL"
    return (
        f"| {label} | {tpm} | {phase} | {minutes:.0f} min | {worst_all} | {worst_iso} | "
        f"{p999_iso} | {overflow} | {smi_text} | {rate} | "
        f"{'-' if swap is None else swap} | {verdict} |"
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("runs", nargs="+", help="measure-latency.sh output directory[=label]")
    parser.add_argument("--budget-us", type=int, default=500,
                        help="isolated-CPU latency budget in microseconds (default 500)")
    args = parser.parse_args()

    print(f"budget: isolated CPUs within {args.budget_us} us, no sample past the histogram")
    print()
    print("| run | TPM | phase | length | max all CPUs us | max isolated us | "
          "p99.9 isolated us | over 2 ms | SMI per CPU | SMI per CPU per hour | "
          "swap pages written | verdict |")
    print("|---|---|---|---|---|---|---|---|---|---|---|---|")
    for run in args.runs:
        path, _, given = run.partition("=")
        out_dir = pathlib.Path(path)
        label = out_dir.name
        tpm = given or tpm_state(out_dir)
        found = False
        for phase in PHASES:
            summary = out_dir / f"{phase}.summary"
            if summary.exists():
                found = True
                print(phase_line(label, tpm, phase, *read_summary(summary), args.budget_us))
        if not found:
            sys.exit(f"{out_dir}: no idle.summary or load.summary (measure-latency.sh)")


if __name__ == "__main__":
    main()
