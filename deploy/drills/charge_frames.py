"""Writes what the fleet's frames say of its chargers while a run goes on, for vda_charge_report.py.

    python deploy/drills/charge_frames.py <out.jsonl.gz> [--seconds 3600]

The fleet's stream on the dev stack's Redis keeps some ten minutes, and a charge takes
longer, so the frames are written as they come. Of each only its time, the robots' names
and the chargers are kept. Ends with Ctrl-C or after `--seconds`; what was written until
then is whole.
"""

import argparse
import gzip
import json
import pathlib
import sys
import time

from pio_step_drill import Stream


def kept(frame: dict) -> dict | None:
    """What of `frame` the report reads; None for a record that is no frame."""
    if "robots" not in frame or not frame.get("wall_time_ms"):
        return None
    return {"wall_time_ms": frame["wall_time_ms"],
            "robots": [{"robot_id": r["robot_id"], "serial_number": r.get("serial_number")} for r in frame["robots"]],
            "chargers": frame.get("chargers") or []}


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("out", type=pathlib.Path)
    parser.add_argument("--seconds", type=float, default=float("inf"))
    args = parser.parse_args()
    if args.out.exists():
        sys.exit(f"{args.out} is there already")
    stream, until, written = Stream(), time.monotonic() + args.seconds, 0
    with gzip.open(args.out, "wt", encoding="utf-8") as out:
        try:
            while time.monotonic() < until:
                for frame in filter(None, map(kept, stream.frames())):
                    out.write(json.dumps(frame, separators=(",", ":")) + "\n")
                    written += 1
                time.sleep(1.0)
        except KeyboardInterrupt:
            pass
    print(f"{written} frames -> {args.out}")
    return 0 if written else 1


if __name__ == "__main__":
    sys.exit(main())
