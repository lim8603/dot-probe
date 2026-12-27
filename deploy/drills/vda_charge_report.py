"""Judges the charges of virtual VDA 5050 robots at chargers their fleet switches, from what the robots recorded and what the fleet's frames showed.

    python deploy/drills/vda_charge_report.py <record.jsonl> <frames.jsonl[.gz]> --target 80 [--restart <epoch s>]

The record is `vda-robot-serve --record`'s, the frames are `charge_frames.py`'s, written
while the run went on. The seed is to have chargers the fleet switches (`vda_mix.py
bundle --switched-chargers`): at any other the robot charges by itself, and the fleet's
station never reads as charging. A charge is the time a robot reports that it charges.
Each passes when

  began      the fleet's frames show a station charging for that robot meanwhile
  rose       the battery was fuller as it ended than as it began
  target     it ended at `--target` % or above, the least the site ends a charge at (its
             `release_for_work_soc`, or `target_soc` where no work waits), by the fleet's word: a `stopCharging` or a
             `cancelOrder` the robot carried out
  off first  the robot drove off only once the fleet's frames no longer showed the
             station charging

and one the record ends in, or the frames do not cover, is not judged. With `--restart`, the time the fleet was
killed, one of the charges must have been under way then: it is judged as the others
are. Exits 1 on a charge that failed, and on a run with none to judge.

The fleet's stations are stand-ins in its own memory that switch as they are told
(probe-charger's `StubCharger`), so `off first` says that the fleet switched the
station off before the robot left, not that a contact opened. Nor can a run have a
station that does not answer.
"""

import argparse
import gzip
import json
import pathlib
import sys

CHARGING = "Charging"
ENDS = ("stopCharging", "cancelOrder")


def stations(frames) -> tuple[dict[str, list[tuple[int, bool]]], tuple[int, int]]:
    """By robot, by its serial and its id alike: from when on, ms, a station was charging
    for it or no longer; and the times of the first and the last frame."""
    found: dict[str, list[tuple[int, bool]]] = {}
    first, last = None, 0
    for line in frames:
        if not line.strip():
            continue
        frame = json.loads(line)
        if "robots" not in frame or not frame.get("wall_time_ms"):
            continue
        last = int(frame["wall_time_ms"])
        first = last if first is None else first
        busy = {str(c.get("robot_id")) for c in frame.get("chargers") or [] if c.get("status") == CHARGING}
        for robot in frame["robots"]:
            on = str(robot["robot_id"]) in busy
            for name in {str(robot["robot_id"]), robot.get("serial_number")} - {None}:
                changes = found.setdefault(name, [])
                if not changes or changes[-1][1] != on:
                    changes.append((last, on))
    return found, (first or 0, last)


def charges(record) -> dict[str, list[dict]]:
    """Each robot's charges: when and how full it began and ended, whether the fleet's word
    ended it, and when the robot drove off; None for what the record does not show."""
    found: dict[str, list[dict]] = {}
    for line in record:
        try:
            line = json.loads(line)
        except ValueError:
            # A blank line, or half of one by a process killed as it wrote.
            continue
        if line["way"] != "out" or line["topic"] != "state":
            continue
        at, state = line["at"], line["message"]
        power = state["powerSupply"]
        mine = found.setdefault(line["robot"], [])
        now = mine[-1] if mine else None
        told = {a["actionId"] for a in (*state["instantActionStates"], *state["actionStates"])
                if a["actionType"] in ENDS and a["actionStatus"] == "FINISHED"}
        if power["charging"]:
            if now is None or now["ended"] is not None:
                now = {"began": at, "from": power.get("stateOfCharge"), "ended": None, "to": None,
                       "told": False, "left": None, "known": told}
                mine.append(now)
            now["to"] = power.get("stateOfCharge")
        elif now is not None and now["ended"] is None:
            now["ended"] = at
            # The record keeps no state that differs from the one before by its charge alone.
            now["to"] = power.get("stateOfCharge", now["to"])
        if now is not None and now["left"] is None:
            if now["ended"] is not None and told - now["known"]:
                now["told"] = True
            if state["driving"]:
                now["left"] = at
    return found


def judge(charge: dict, changes: list[tuple[int, bool]], target: float) -> list[str]:
    """What failed of one charge that ended."""
    failed = []
    began, ended, left = charge["began"], charge["ended"], charge["left"]
    if not any(on and at <= ended for at, on in changes) or not any(
            on and (i + 1 == len(changes) or changes[i + 1][0] >= began) for i, (_, on) in enumerate(changes)):
        failed.append("no station of the fleet's charged it")
    first, last = charge["from"], charge["to"]
    if first is None or last is None:
        failed.append("the robot does not say how full it is")
    elif last <= first:
        failed.append(f"its battery did not rise: {first:.1f} % to {last:.1f} %")
    elif last < target:
        failed.append(f"it ended at {last:.1f} %, short of {target:.0f} %")
    if not charge["told"]:
        failed.append("it did not end by the fleet's word")
    if left is not None and next((on for at, on in reversed(changes) if at <= left), False):
        failed.append("the robot drove off with its station still charging")
    return failed


def report(found: dict, seen: tuple[dict, tuple[int, int]], target: float,
           killed_ms: int | None) -> tuple[str, bool]:
    changes, (first, last) = seen
    lines, judged, well, spanned = [], 0, True, False
    for robot in sorted(found):
        for charge in found[robot]:
            if charge["ended"] is None:
                lines.append(f"{robot}: still charging as the record ends")
                continue
            if charge["began"] < first or (charge["left"] or charge["ended"]) > last:
                lines.append(f"{robot}: not judged, the frames do not cover it")
                continue
            judged += 1
            over = killed_ms is not None and charge["began"] < killed_ms < charge["ended"]
            spanned |= over
            failed = judge(charge, changes.get(robot, []), target)
            well &= not failed
            lasted = (charge["ended"] - charge["began"]) / 1000
            lines.append(f"{robot}: {lasted:.0f} s{', the fleet restarted meanwhile' if over else ''}: "
                         + ("; ".join(failed) or "PASS"))
    if not judged:
        lines.append("no charge to judge")
    if killed_ms is not None and not spanned:
        lines.append("no charge was under way as the fleet was killed")
    return "\n".join(lines), well and judged > 0 and (killed_ms is None or spanned)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("record", type=pathlib.Path)
    parser.add_argument("frames", type=pathlib.Path)
    parser.add_argument("--target", type=float, required=True, help="%% the site charges to")
    parser.add_argument("--restart", type=float, help="when the fleet was killed, epoch s")
    args = parser.parse_args()
    opens = gzip.open if args.frames.suffix == ".gz" else open
    with args.record.open(encoding="utf-8") as record, opens(args.frames, "rt", encoding="utf-8") as frames:
        killed = None if args.restart is None else int(args.restart * 1000)
        text, well = report(charges(record), stations(frames), args.target, killed)
    print(text)
    print("PASS" if well else "FAIL")
    return 0 if well else 1


if __name__ == "__main__":
    sys.exit(main())
