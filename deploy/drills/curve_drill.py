"""The curve drill, timed from the fleet's side (ADR-096).

Sends one robot a move order to a node of the corners `seed-protocol-port.ps1
-CurveDrill` lays down, waits for the order to end, then reads the fleet's frames
of that robot from the event stream and reports how long it moved, how far and
how fast. The robot drives the way the fleet plans for it: along the curve when it
says it follows curves, the square way round when it does not.

The frames come every ~215 ms but a robot's pose in them changes only every
~430 ms, so a time is good to about half a second. The stream keeps
600 s, and is read once the order has ended: nothing here polls the stream while
the robot drives, so the drill adds no load to the run it times.

Needs the TLS conduit stack (`run-local-stack.ps1 -Conduit -NoPatrol`), `grpcurl`
and `docker` on PATH. Each run appends a row to storages/local-stack/curve-drill.csv:

  python deploy/drills/curve_drill.py --robot CONDUIT-01 --to C3B
  python deploy/drills/curve_drill.py --robot CONDUIT-01 --to C3A   # back to the start
"""

from __future__ import annotations

import argparse
import csv
import json
import math
import re
import subprocess
import sys
import time
import uuid
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
FLEET = "127.0.0.1:21061"
CERTS = REPO / "deploy" / "certs"
CSV = REPO / "storages" / "local-stack" / "curve-drill.csv"
# A robot that shifted more than this between two frames was moving, m. The
# frames carry no speed for a conduit robot, so motion is read off its position.
MOVING = 0.002
OPEN = ("ORDER_RECEIVED", "ORDER_PROCESSING")


def grpc(method: str, body: dict) -> dict:
    out = subprocess.run(
        ["grpcurl", "-max-time", "10",
         "-cacert", str(CERTS / "ca.crt"), "-cert", str(CERTS / "order-client.crt"), "-key", str(CERTS / "order-client.key"),
         "-import-path", str(REPO / "proto"), "-proto", "order.proto", "-d", json.dumps(body), FLEET,
         f"probe.order.OrderService/{method}"],
        capture_output=True, text=True, encoding="utf-8", errors="replace", check=True,
    )
    return json.loads(out.stdout)


def frames_since(since_ms: int) -> list[dict]:
    """The fleet's frames from `since_ms` (Unix ms) on, oldest first."""
    out = subprocess.run(
        ["docker", "exec", "probe-redis", "redis-cli", "--raw", "XRANGE", "probe:fleet:events", f"{since_ms}-0", "+"],
        capture_output=True, text=True, encoding="utf-8", errors="replace", check=True,
    ).stdout.splitlines()
    frames = []
    # Each entry is its id, then field and value lines in turn.
    i = 0
    while i < len(out):
        if not re.fullmatch(r"\d+-\d+", out[i]):
            i += 1
            continue
        fields = {}
        i += 1
        while i + 1 < len(out) and not re.fullmatch(r"\d+-\d+", out[i]):
            fields[out[i]] = out[i + 1]
            i += 2
        if fields.get("kind") == "Frame":
            frames.append(json.loads(fields["payload"]))
    return frames


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--robot", required=True, help="serial, e.g. CONDUIT-01")
    ap.add_argument("--to", required=True, help="the node to move to, e.g. C3B")
    ap.add_argument("--label", default="", help="a note for the CSV row")
    args = ap.parse_args()

    sent_ms = int(time.time() * 1000)
    reply = grpc("SubmitOrder", {
        "order_source": "MES", "envelope": {"message_id": str(uuid.uuid4())},
        "kind": "ORDER_KIND_MOVE", "dest_zone_id": args.to, "robot": args.robot,
    })
    order = reply.get("orderId")
    if not reply.get("success") or not order:
        print(f"refused: {reply}", file=sys.stderr)
        return 1
    deadline = time.monotonic() + 300
    while True:
        time.sleep(2)
        state = grpc("GetOrderStatus", {"order_id": order}).get("state", "ORDER_RECEIVED")
        if state not in OPEN:
            break
        if time.monotonic() > deadline:
            # Left open, it would hold the robot and the next order would wait behind it.
            grpc("CancelOrder", {"envelope": {"message_id": str(uuid.uuid4())}, "external_id": order})
            print(f"order {order} still {state} after 300 s; cancelled it", file=sys.stderr)
            return 1

    mine = []
    for frame in frames_since(sent_ms):
        for robot in frame.get("robots", []):
            if robot.get("serial_number") == args.robot:
                mine.append((frame["wall_time_ms"], robot))
    # The pose in a frame changes only every other frame or so (~430 ms), so a
    # time or a speed is read off the frames where it changed, never off repeats.
    changes = [k for k in range(1, len(mine))
               if math.hypot(mine[k][1]["x"] - mine[k - 1][1]["x"], mine[k][1]["y"] - mine[k - 1][1]["y"]) > MOVING]
    if not changes:
        print(f"order {order} {state}, but {args.robot} never moved", file=sys.stderr)
        return 1
    first, last = changes[0], changes[-1]
    # From the last frame standing before it set off to the frame it stood still in.
    start_ms = mine[first - 1][0]
    end_ms = mine[last][0]
    points = [mine[first - 1]] + [mine[k] for k in changes]

    def dist(a: int, b: int) -> float:
        return math.hypot(points[b][1]["x"] - points[a][1]["x"], points[b][1]["y"] - points[a][1]["y"])

    path = sum(dist(k - 1, k) for k in range(1, len(points)))
    # A speed over at least a second of pose changes.
    top = 0.0
    for a in range(len(points) - 1):
        run = 0.0
        for b in range(a + 1, len(points)):
            run += dist(b - 1, b)
            if points[b][0] - points[a][0] >= 1000:
                top = max(top, run / ((points[b][0] - points[a][0]) / 1000))
                break
    end = mine[last][1]
    row = {
        "when": time.strftime("%Y-%m-%dT%H:%M:%S"), "robot": args.robot, "to": args.to, "state": state,
        "move_s": round((end_ms - start_ms) / 1000, 2), "order_s": round((end_ms - sent_ms) / 1000, 2),
        "path_m": round(path, 2), "top_mps": round(top, 3),
        "end_x": round(end["x"], 3), "end_y": round(end["y"], 3), "label": args.label, "order": order,
    }
    print(json.dumps(row))
    new = not CSV.exists()
    with CSV.open("a", newline="", encoding="utf-8") as f:
        w = csv.DictWriter(f, fieldnames=list(row))
        if new:
            w.writeheader()
        w.writerow(row)
    return 0 if state == "ORDER_COMPLETED" else 1


if __name__ == "__main__":
    sys.exit(main())
