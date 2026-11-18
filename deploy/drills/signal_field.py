"""Writes a wireless field for robot-sim-serve --signal from a seed's layout.

    python deploy/drills/signal_field.py storages/seeds/secondary_battery_200 \\
        --out storages/bench/signal-200.toml [--spacing 40] [--dead 3] [--seed 1]

The field (ADR-110) has three parts, all drawn from the seed's `overlay.json` and
`bundle.json`:

- access points on an even grid over the nodes, `--spacing` metres apart, their
  channels turned through four so neighbours do not share one;
- a shadow round every piece of equipment, its footprint as its type draws it and
  turned as it stands, `--equipment-margin` wider each side, taking
  `--equipment-loss` dB: a robot at a port reads its point through the machine;
- `--dead` dead spots, each a square `--dead-size` metres on a node in an aisle (no
  port node, none near another) taking `--dead-loss` dB: where the link fades out.
  Which nodes they sit on follows `--seed`, so the same seed gives the same field.

The numbers are assumptions, not a site survey, and the file says so in its first
line. The tool prints how the nodes read: how many fade out, how many read weak,
and any that fade out away from the dead spots, which a spacing too wide gives.
Pass the file to the stack as `run-local-stack.ps1 -Conduit -Signal <file>`.
"""

import argparse
import json
import math
import pathlib
import random
import sys

CHANNELS = ["ch36", "ch52", "ch100", "ch149"]


def load_seed(seed_dir: pathlib.Path) -> tuple[dict, dict]:
    """The seed's overlay and bundle."""
    overlay = json.loads((seed_dir / "overlay.json").read_text(encoding="utf-8"))
    bundle = json.loads((seed_dir / "bundle.json").read_text(encoding="utf-8"))
    return overlay, bundle


def node_points(overlay: dict) -> dict[str, tuple[float, float]]:
    """Each node's position, m."""
    return {n["id"]: (n["position"]["x"], n["position"]["y"]) for n in overlay["nodes"]}


def grid_points(nodes: list[tuple[float, float]], spacing: float) -> list[tuple[float, float, int, int]]:
    """Access points over the nodes' extent, `spacing` apart and half that in from
    its edges, as (x, y, column, row)."""
    xs = [p[0] for p in nodes]
    ys = [p[1] for p in nodes]
    cols = max(1, math.ceil((max(xs) - min(xs)) / spacing))
    rows = max(1, math.ceil((max(ys) - min(ys)) / spacing))
    # Centred on the extent, so the grid's slack splits between both edges.
    x0 = (min(xs) + max(xs)) / 2 - (cols - 1) * spacing / 2
    y0 = (min(ys) + max(ys)) / 2 - (rows - 1) * spacing / 2
    return [(x0 + c * spacing, y0 + r * spacing, c, r) for r in range(rows) for c in range(cols)]


def equipment_boxes(overlay: dict, bundle: dict, margin: float) -> list[tuple[str, float, float, float, float]]:
    """Each placed equipment's footprint, turned as it stands and `margin` wider each
    side, as an axis-aligned box (name, min x, min y, max x, max y), m."""
    types = {t["name"]: t["body"] for t in bundle["equipment_types"]}
    kind_of = {e["placement"]: e["equipment_type"] for e in bundle["equipment"]}
    boxes = []
    for placed in overlay["equipments"]:
        body = types.get(kind_of.get(placed["id"], ""))
        if not body:
            continue
        w, d = body["width_mm"] / 1000.0, body["depth_mm"] / 1000.0
        theta = placed["pose"].get("theta", 0.0)
        half_x = (abs(math.cos(theta)) * w + abs(math.sin(theta)) * d) / 2 + margin
        half_y = (abs(math.sin(theta)) * w + abs(math.cos(theta)) * d) / 2 + margin
        x, y = placed["pose"]["x"], placed["pose"]["y"]
        boxes.append((placed["id"], x - half_x, y - half_y, x + half_x, y + half_y))
    return boxes


def dead_spots(overlay: dict, nodes: dict, count: int, size: float, rng: random.Random) -> list[tuple[str, float, float, float, float]]:
    """`count` squares `size` across on aisle nodes, none on a port node and each at
    least three sizes from the others, as (node, min x, min y, max x, max y)."""
    ports = {p["node_id"] for p in overlay["ports"]}
    aisle = sorted(n for n in nodes if n not in ports)
    rng.shuffle(aisle)
    spots: list[tuple[str, float, float, float, float]] = []
    for node in aisle:
        if len(spots) == count:
            break
        x, y = nodes[node]
        if any(math.hypot(x - (s[1] + s[3]) / 2, y - (s[2] + s[4]) / 2) < 3 * size for s in spots):
            continue
        spots.append((node, x - size / 2, y - size / 2, x + size / 2, y + size / 2))
    if len(spots) < count:
        sys.exit(f"only {len(spots)} dead spots fit apart from each other, not {count}")
    return spots


def strength(points, shadows, exponent: float, tx: float, x: float, y: float) -> float:
    """The strongest signal at (x, y), dBm, as robot-sim reads the field without jitter."""
    lost = sum(s[-1] for s in shadows if s[0] <= x <= s[2] and s[1] <= y <= s[3])
    best = max(tx - 10 * exponent * math.log10(max(math.hypot(px - x, py - y), 1.0)) for px, py, _, _ in points)
    return best - lost


def write_field(path: pathlib.Path, args, points, equipment, spots) -> None:
    """The signal file, in robot-sim's shape."""
    lines = [
        "# Assumed values, not a site survey: a field drawn by deploy/drills/signal_field.py",
        f"# from {args.seed_dir.as_posix()} (spacing {args.spacing} m, {args.dead} dead spots, seed {args.seed}).",
        "",
        f"path_loss_exponent = {args.exponent}",
        f"noise_floor_dbm = {args.noise}",
        f"drop_below_dbm = {args.drop}",
        f"jitter_db = {args.jitter}",
    ]
    for i, (x, y, col, row) in enumerate(points):
        lines += [
            "",
            "[[ap]]",
            f"x = {x:.2f}",
            f"y = {y:.2f}",
            f"tx_dbm = {args.tx}",
            f'medium = "{args.medium}"',
            f'attach_id = "02:00:00:00:{i // 256:02x}:{i % 256:02x}"',
            f'band = "{CHANNELS[(col + 2 * row) % len(CHANNELS)]}"',
        ]
    for name, x0, y0, x1, y1 in equipment:
        lines += ["", f"# {name}", "[[shadow]]", f"min_x = {x0:.2f}", f"min_y = {y0:.2f}",
                  f"max_x = {x1:.2f}", f"max_y = {y1:.2f}", f"loss_db = {args.equipment_loss}"]
    for i, (node, x0, y0, x1, y1) in enumerate(spots, 1):
        lines += ["", f"# dead spot {i}, on {node}", "[[shadow]]", f"min_x = {x0:.2f}", f"min_y = {y0:.2f}",
                  f"max_x = {x1:.2f}", f"max_y = {y1:.2f}", f"loss_db = {args.dead_loss}"]
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text("\n".join(lines) + "\n", encoding="utf-8", newline="\n")


def survey(nodes, points, equipment, spots, args) -> dict:
    """How the nodes read: faded out, weak (within 10 dB of fading), and faded out
    away from every dead spot."""
    shadows = [(*b[1:], args.equipment_loss) for b in equipment] + [(*s[1:], args.dead_loss) for s in spots]
    in_spot = lambda x, y: any(s[1] <= x <= s[3] and s[2] <= y <= s[4] for s in spots)  # noqa: E731
    faded = weak = stray = 0
    for x, y in nodes.values():
        signal = strength(points, shadows, args.exponent, args.tx, x, y)
        if signal < args.drop:
            faded += 1
            stray += not in_spot(x, y)
        elif signal < args.drop + 10:
            weak += 1
    return {"nodes": len(nodes), "faded": faded, "weak": weak, "faded_outside_spots": stray}


def parse_args(argv=None):
    p = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    p.add_argument("seed_dir", type=pathlib.Path)
    p.add_argument("--out", type=pathlib.Path, required=True)
    p.add_argument("--spacing", type=float, default=40.0, help="between access points, m")
    p.add_argument("--tx", type=float, default=-30.0, help="each point's signal 1 m off, dBm")
    p.add_argument("--medium", choices=["wifi", "cellular"], default="wifi")
    p.add_argument("--exponent", type=float, default=3.0, help="how fast the signal falls with distance")
    p.add_argument("--noise", type=float, default=-95.0, help="noise floor, dBm")
    p.add_argument("--drop", type=float, default=-85.0, help="the link fades out below, dBm")
    p.add_argument("--jitter", type=float, default=2.0, help="a reading's stray, dB")
    p.add_argument("--equipment-margin", type=float, default=2.0, help="round each footprint, m")
    p.add_argument("--equipment-loss", type=float, default=8.0, help="dB")
    p.add_argument("--dead", type=int, default=3, help="dead spots")
    p.add_argument("--dead-size", type=float, default=12.0, help="m across")
    p.add_argument("--dead-loss", type=float, default=35.0, help="dB")
    p.add_argument("--seed", type=int, default=1)
    return p.parse_args(argv)


def main(argv=None) -> dict:
    args = parse_args(argv)
    overlay, bundle = load_seed(args.seed_dir)
    nodes = node_points(overlay)
    points = grid_points(list(nodes.values()), args.spacing)
    equipment = equipment_boxes(overlay, bundle, args.equipment_margin)
    spots = dead_spots(overlay, nodes, args.dead, args.dead_size, random.Random(args.seed))
    write_field(args.out, args, points, equipment, spots)
    report = survey(nodes, points, equipment, spots, args)
    print(f"wrote {args.out}: {len(points)} access points, {len(equipment)} equipment shadows, {len(spots)} dead spots")
    print(f"  nodes {report['nodes']}: faded {report['faded']} · weak {report['weak']}"
          f" · faded away from the dead spots {report['faded_outside_spots']}")
    if report["faded_outside_spots"]:
        print("  some nodes fade out away from the dead spots: narrow --spacing", file=sys.stderr)
    return report


if __name__ == "__main__":
    main()
