"""Writes a copy of a robot-sim roster with each robot's battery charge at start.

    python deploy/drills/roster_start_soc.py <roster.toml> --bands 0.8-0.95:40,0.5-0.8:40,0.32-0.5:20 \\
        --out storages/bench/roster-200t.toml [--seed 1]

`--bands` splits the robots by share: each `low-high:percent` band (or `charge:percent`
for one value) takes that percent of them, each robot drawn evenly between the band's
ends. The percents add up to 100. Which robot lands in which band is shuffled with
`--seed`, so the charge does not follow roster order (the seed lists robots by where
they park) and the same seed gives the same roster again.

A 24-hour site has no moment when every robot is full: robots charge in turn on
fewer chargers, so a run that measures steady work starts from a spread. Until a long
run has measured that spread, the bands are an assumption, and the copy says so in its
first line.

The copy keeps every other line of the roster as written; a `start_soc` already there
is replaced. Pass it to the stack as `run-local-stack.ps1 -Conduit -Roster <copy>`: a
robot's model is found beside the copy or in deploy/robot-sim, as for the seed's own.
"""

import argparse
import pathlib
import random
import re
import sys

ROBOTS = re.compile(r"^\s*\[\[robots\]\]")
TABLE = re.compile(r"^\s*\[")
ID = re.compile(r"""^\s*id\s*=""")
START_SOC = re.compile(r"^\s*start_soc\s*=")


def parse_bands(spec: str) -> list[tuple[float, float, float]]:
    """`spec` as (low, high, percent) bands; refuses charges outside 0 to 1 and
    percents that do not add up to 100."""
    bands = []
    for part in spec.split(","):
        charge, sep, percent = part.strip().rpartition(":")
        if not sep:
            raise ValueError(f"band `{part}`: expected charge:percent")
        low, _, high = charge.partition("-")
        low_f, high_f = float(low), float(high or low)
        if not (0.0 <= low_f <= high_f <= 1.0):
            raise ValueError(f"band `{part}`: charges run 0 to 1, low before high")
        share = float(percent)
        if share <= 0:
            raise ValueError(f"band `{part}`: the percent must be above 0")
        bands.append((low_f, high_f, share))
    total = sum(b[2] for b in bands)
    if abs(total - 100.0) > 1e-6:
        raise ValueError(f"the percents add up to {total:g}, not 100")
    return bands


def counts(bands: list[tuple[float, float, float]], robots: int) -> list[int]:
    """How many robots each band takes: its share rounded by largest remainder, so
    the counts add up to `robots`."""
    exact = [robots * b[2] / 100.0 for b in bands]
    whole = [int(e) for e in exact]
    by_remainder = sorted(range(len(bands)), key=lambda i: exact[i] - whole[i], reverse=True)
    for i in by_remainder[: robots - sum(whole)]:
        whole[i] += 1
    return whole


def charges(bands: list[tuple[float, float, float]], robots: int, seed: int) -> list[float]:
    """One charge per robot in roster order, rounded to 0.001."""
    rng = random.Random(seed)
    drawn = []
    for (low, high, _), n in zip(bands, counts(bands, robots)):
        drawn += [round(rng.uniform(low, high), 3) for _ in range(n)]
    rng.shuffle(drawn)
    return drawn


def with_start_soc(text: str, socs: list[float]) -> str:
    """`text` with each [[robots]] table's start_soc set, in order: written under the
    table's id, any earlier one dropped."""
    out = []
    robot = -1
    in_robot = False
    for line in text.splitlines(keepends=True):
        if ROBOTS.match(line):
            robot += 1
            in_robot = True
        elif TABLE.match(line):
            in_robot = False
        if in_robot and START_SOC.match(line):
            continue
        out.append(line)
        if in_robot and ID.match(line):
            if not line.endswith("\n"):
                out[-1] = line + "\n"
            out.append(f"start_soc = {socs[robot]}\n")
    return "".join(out)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("roster", type=pathlib.Path)
    parser.add_argument("--bands", required=True, help="low-high:percent,... adding up to 100")
    parser.add_argument("--out", type=pathlib.Path, required=True)
    parser.add_argument("--seed", type=int, default=1)
    args = parser.parse_args()

    try:
        bands = parse_bands(args.bands)
    except ValueError as e:
        sys.exit(f"--bands: {e}")
    text = args.roster.read_text(encoding="utf-8")
    robots = sum(1 for line in text.splitlines() if ROBOTS.match(line))
    if robots == 0:
        sys.exit(f"{args.roster} lists no [[robots]]")
    ids = sum(1 for line in text.splitlines() if ID.match(line))
    if ids != robots:
        sys.exit(f"{args.roster}: {robots} [[robots]] tables but {ids} id lines")
    socs = charges(bands, robots, args.seed)
    head = (f"# start_soc by deploy/drills/roster_start_soc.py from {args.roster.name}: "
            f"bands {args.bands}, seed {args.seed} (an assumption until a long run measures the spread)\n")
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(head + with_start_soc(text, socs), encoding="utf-8", newline="\n")
    for (low, high, share), n in zip(bands, counts(bands, robots)):
        print(f"  {low:.2f}-{high:.2f}  {share:g} %  {n} robots")
    print(f"wrote {robots} robots to {args.out}: mean charge {sum(socs) / robots:.3f}, "
          f"lowest {min(socs):.3f}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
