#!/usr/bin/env python3
"""Judges a certify.sh run and prints the record for the platform profile.

    python3 certify-report.py <out-dir> [--budget-us 500] [--safety-us 500] [--control-us 1000]

Prints Markdown: what the platform is, then one table per measurement.

- cyclictest: the platform's wake-up latency, judged as platform-check.py judges it
  (isolated CPUs within the budget, nothing past the histogram).
- The drive server's real-time threads under load, from the report robot-serve wrote
  (PROBE_TICK_REPORT). C1: the threads' worst execution times over their periods add
  up to at most half a core. C2: the safety and control threads' worst response, from
  the deadline to the work done with wake-up and preemption included, stays within
  their budgets. A device thread's response is shown and not judged.
- The drive server at rest: how busy each CPU was and how much CPU the server itself
  took, for the housekeeping CPUs a robot needs. Shown, not judged.

The verdict is "pass" only when every judged line passes. See ADR-078.
"""
import argparse
import importlib.util
import json
import pathlib
import sys

HERE = pathlib.Path(__file__).resolve().parent

# C1: the real-time threads may take at most this share of their core.
UTILISATION_LIMIT = 0.5


def platform_check():
    spec = importlib.util.spec_from_file_location("platform_check", HERE / "platform-check.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def cpu_list(text):
    cpus = []
    for part in filter(None, text.strip().split(",")):
        lo, _, hi = part.partition("-")
        cpus.extend(range(int(lo), int(hi or lo) + 1))
    return cpus


def key_values(path):
    values = {}
    for line in path.read_text().splitlines():
        key, sep, value = line.partition(":")
        if sep:
            values[key.strip()] = value.strip()
    return values


def cyclictest_lines(out, budget_us):
    """Table lines and whether every phase passed."""
    check = platform_check()
    run = out / "cyclictest"
    tpm = check.tpm_state(run)
    lines, passed = [], True
    for phase in check.PHASES:
        summary = run / f"{phase}.summary"
        if summary.exists():
            line = check.phase_line("cyclictest", tpm, phase, *check.read_summary(summary), budget_us)
            passed &= line.rstrip(" |").endswith("pass")
            lines.append(line)
    if not lines:
        sys.exit(f"{run}: no idle.summary or load.summary (measure-latency.sh)")
    return lines, passed


def thread_lines(out, budgets):
    """Rows for each thread, the utilisation line, and whether C1 and C2 passed."""
    report = out / "robot-load" / "ticks.json"
    if not report.exists():
        sys.exit(f"{report}: missing (robot-serve with PROBE_TICK_REPORT)")
    threads = json.loads(report.read_text())["threads"]
    rows, passed, utilisation = [], True, 0.0
    for t in threads:
        if t["ticks"] == 0 or t["interval_us"] == 0:
            sys.exit(f"{report}: thread {t['name']} recorded no tick")
        utilisation += t["exec"]["max_us"] / t["interval_us"]
        budget = budgets.get(t["name"])
        response = t["response"]["max_us"]
        if budget is None:
            verdict = "-"
        else:
            verdict = "pass" if response <= budget else "FAIL"
            passed &= verdict == "pass"
        rows.append(
            f"| {t['name']} | {t['interval_us']} | {t['ticks']} | {t['overruns']} | "
            f"{t['wake']['max_us']} | {t['exec']['p99_us']} | {t['exec']['max_us']} | "
            f"{t['response']['p99_us']} | {t['response']['p999_us']} | {response} | "
            f"{'-' if budget is None else budget} | {verdict} |"
        )
    c1 = utilisation <= UTILISATION_LIMIT
    return rows, utilisation, c1, passed


def rest_lines(out):
    """Rows of each CPU's busy share at rest and the server's own CPU, or None."""
    run = out / "robot-idle"
    if not (run / "cpu.after").exists():
        return None
    info = key_values(run / "run.txt")
    isolated = set(cpu_list(info["isolated"]))
    ticks = int(info["clock ticks"])

    def times(name):
        table = {}
        for line in (run / name).read_text().splitlines():
            cpu, busy, total = line.split()
            table[int(cpu[3:])] = (int(busy), int(total))
        return table

    before, after = times("cpu.before"), times("cpu.after")
    rows = []
    for cpu in sorted(after):
        busy = after[cpu][0] - before[cpu][0]
        total = after[cpu][1] - before[cpu][1]
        share = 100 * busy / total if total else 0
        rows.append(f"| {cpu} | {'rt' if cpu in isolated else ''} | {share:.1f} |")
    wall = sum(after[c][1] - before[c][1] for c in after) / len(after) / ticks
    robot = (int((run / "robot.after").read_text()) - int((run / "robot.before").read_text())) / ticks
    housekeeping = [c for c in after if c not in isolated]
    hk_busy = sum(after[c][0] - before[c][0] for c in housekeeping) / ticks
    summary = (
        f"over {wall:.0f} s: robot-serve took {100 * robot / wall:.1f} % of one CPU; "
        f"the {len(housekeeping)} housekeeping CPUs were busy "
        f"{100 * hk_busy / wall:.1f} % of one CPU in all"
    )
    return rows, summary


def trace_cause(text):
    """What rtla timerlat's auto analysis found, as one line.

    It stops at the first wake-up past its threshold and analyses that one: the CPU,
    the latency it hit and what blocked it. A phase with none ends on its summary
    table instead, whose ALL row closes with the worst user-thread wake-up.

    The analysis breaks the latency down above a dashed line and gives the total
    below it. The breakdown has an "IRQ latency" line of its own, a part of a thread
    latency, so the total is read only past the line. The analysis ends at the next
    "##" heading or the first line flush left.
    """
    lines = text.splitlines()
    for i, line in enumerate(lines):
        if line.startswith("## CPU") and "hit stop tracing" in line:
            cpu = line.split()[2]
            blocked = total = None
            past_line = False
            for after, below in zip(lines[i + 1:], lines[i + 2:] + [""]):
                if after.startswith("---"):
                    past_line = True
                    continue
                if after[:1] not in ("", " "):
                    break
                label, _, value = after.strip().partition(":")
                if past_line and label in ("IRQ latency", "Thread latency") and value.strip():
                    total = f"{label} {value.split('(')[0].strip()}"
                elif not past_line and label == "Blocking thread" and below.strip():
                    blocked = f"blocked by {' '.join(below.split())}"
            found = [f"CPU {cpu}", total, blocked]
            return ", ".join(part for part in found if part)
    total = next((line for line in lines if line.startswith("ALL")), None)
    if total is None:
        return "not read (no analysis and no summary in cause.txt)"
    return f"none past the threshold (worst wake-up {total.split()[-1]} us)"


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("out", type=pathlib.Path, help="certify.sh output directory")
    parser.add_argument("--budget-us", type=int, default=500,
                        help="isolated-CPU wake-up latency budget for cyclictest (default 500)")
    parser.add_argument("--safety-us", type=int, default=500,
                        help="safety thread response budget (default 500)")
    parser.add_argument("--control-us", type=int, default=1000,
                        help="control thread response budget (default 1000)")
    args = parser.parse_args()
    out = args.out

    platform = key_values(out / "platform.txt")
    cyclic, cyclic_ok = cyclictest_lines(out, args.budget_us)
    budgets = {"SafetyThread": args.safety_us, "ControlThread": args.control_us}
    threads, utilisation, c1, c2 = thread_lines(out, budgets)
    rest = rest_lines(out)
    verdict = "pass" if cyclic_ok and c1 and c2 else "FAIL"

    print(f"## Platform record — {platform.get('mode', '?')}: {verdict}")
    print()
    for key in ("cpu", "board", "bios", "kernel", "phase length", "drive server", "model",
                "containers"):
        print(f"- {key}: {platform.get(key, 'unknown')}")
    log = out / "robot-load" / "robot-serve.log"
    realtime = next((line.split("robot_serve: ", 1)[-1] for line in log.read_text().splitlines()
                     if "realtime:" in line), None) if log.exists() else None
    print(f"- drive server {realtime or 'realtime: not in its log'}")
    trace = out / "trace-skipped.txt"
    if trace.exists():
        print(f"- {trace.read_text().strip()}")
    elif (out / "trace" / "done").exists():
        files = sorted(p.name for p in (out / "trace").iterdir() if p.name != "done")
        print(f"- trace: recorded in trace/ ({', '.join(files)})")
        cause = out / "trace" / "cause.txt"
        if cause.exists():
            print(f"- trace, first wake-up past the threshold: {trace_cause(cause.read_text())}")
    print()
    print(f"### cyclictest (isolated CPUs within {args.budget_us} us)")
    print()
    print("| run | TPM | phase | length | max all CPUs us | max isolated us | "
          "p99.9 isolated us | over 2 ms | SMI per CPU | SMI per CPU per hour | "
          "swap pages written | verdict |")
    print("|---|---|---|---|---|---|---|---|---|---|---|---|")
    for line in cyclic:
        print(line)
    print()
    print("### Drive server real-time threads under load (us)")
    print()
    print("| thread | period | ticks | overruns | wake max | exec p99 | exec max | "
          "response p99 | response p99.9 | response max | budget | verdict |")
    print("|---|---|---|---|---|---|---|---|---|---|---|---|")
    for row in threads:
        print(row)
    print()
    print(f"C1 utilisation (worst exec over period, all threads): {100 * utilisation:.2f} % "
          f"of one core, limit {100 * UTILISATION_LIMIT:.0f} % — {'pass' if c1 else 'FAIL'}")
    print(f"C2 response (safety {args.safety_us} us, control {args.control_us} us): "
          f"{'pass' if c2 else 'FAIL'}")
    if rest is not None:
        rows, summary = rest
        print()
        print("### Drive server at rest — CPU busy share")
        print()
        print("| cpu | iso | busy % |")
        print("|---|---|---|")
        for row in rows:
            print(row)
        print()
        print(summary)


if __name__ == "__main__":
    main()
