"""Two simulated robots carry an order each through the real fleet (ADR-070).

The dev stack runs the drive simulator's two robots against the real Solution and
fleet (`run-local-stack.ps1 -Conduit -Plaintext -NoPatrol`). Each robot has a cell
of its own (`seed-protocol-port.ps1`): a port that hands a payload over and one
that takes it. The drill orders a pick and a drop per cell and waits for both
orders to end:

  --equipment normal   both orders complete, each payload at its cell's drop port,
                       and each robot stands where it backed out of its own
                       cell's drop dock
  --equipment error:4  every port's equipment raises its error at step 4, so both
                       orders fail at their pick with the payload never having
                       left the pick port
  --fork               the first robot is the fork model and works the rack that
                       trades no signals instead of its conveyors: a pick at the
                       lower level and a drop at the upper one, then it stands
                       at the rack dock's entry node
  --fork --equipment misplaced
                       the rack's pick only, at a rack holding no payload: the
                       fork's scanner finds it empty from the entry node, so the
                       order fails as payload absent with the payload never
                       having left the pick port and the robot never having
                       driven in

Needs the Docker data tier, `grpcurl` on PATH, and the seed applied once:

  powershell -ExecutionPolicy Bypass -File deploy/run-local-stack.ps1 -Conduit -Plaintext -NoPatrol
  powershell -ExecutionPolicy Bypass -File deploy/seed-protocol-port.ps1 -Plaintext

The drill starts the stack itself (stopping one already up) and stops it at the
end unless `--keep`. Exit 0 = every expectation held.

  python deploy/drills/robot_sim_orders.py --equipment normal
  python deploy/drills/robot_sim_orders.py --equipment error:4
  python deploy/drills/robot_sim_orders.py --fork
  python deploy/drills/robot_sim_orders.py --fork --equipment misplaced
"""

import argparse
import json
import subprocess
import sys
import time
import uuid
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
STACK = REPO / "storages" / "local-stack"
SCRATCH = REPO / "storages" / "robot-sim-drill"
FLEET = "127.0.0.1:21061"

# The seed's cells: the pick port, the drop port, and the robot whose start is in
# that cell with where it stands once it has dropped. A robot backs out of a dock
# to its entry node when the transfer ends, and the drop dock's entry node is the
# cell's start node. See ADR-094.
CELLS = [
    {"pick": "pl-1-A1", "drop": "pl-2-A1", "robot": "CONDUIT-01", "done_at": (14.0, 30.0)},
    {"pick": "pl-3-A1", "drop": "pl-4-A1", "robot": "CONDUIT-02", "done_at": (14.0, 10.0)},
]
# The first robot's work with -Fork: the rack's two levels share one dock, whose
# entry node is cell 1's start node.
RACK = {"pick": "pl-5-A1", "drop": "pl-5-A1-L2", "robot": "CONDUIT-01", "done_at": (14.0, 30.0)}


def stack(*flags: str) -> None:
    SCRATCH.mkdir(parents=True, exist_ok=True)
    with open(SCRATCH / "stack.log", "a", encoding="utf-8") as log:
        # Output to a file: a pipe would keep this call open as long as the
        # stack's processes, which inherit it.
        subprocess.run(
            ["powershell.exe", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File",
             str(REPO / "deploy" / "run-local-stack.ps1"), *flags],
            stdin=subprocess.DEVNULL, stdout=log, stderr=subprocess.STDOUT, check=True,
        )


# The order states nothing follows (proto/order.proto `OrderState`). Any other,
# ORDER_EXCEPTION among them and one a drill does not know, is still open.
ENDED = frozenset({
    "ORDER_COMPLETED", "ORDER_PARTIALLY_COMPLETED", "ORDER_FAILED", "ORDER_REJECTED",
    "ORDER_CANCELLED", "ORDER_DEADLINE_EXCEEDED",
})


def grpc(method: str, body: dict) -> dict:
    out = subprocess.run(
        ["grpcurl", "-plaintext", "-max-time", "10", "-import-path", str(REPO / "proto"),
         "-proto", "order.proto", "-d", json.dumps(body), FLEET,
         f"probe.order.OrderService/{method}"],
        capture_output=True, text=True, encoding="utf-8", errors="replace", check=True,
    )
    return json.loads(out.stdout)


def move(w, serial: str, node: str) -> str:
    """Orders `serial` to `node` and says so; the id of the order. `w` is the drill's world."""
    answer = grpc("SubmitOrder", {
        "order_source": "MES", "envelope": {"message_id": str(uuid.uuid4())},
        "kind": "ORDER_KIND_MOVE", "dest_zone_id": node, "robot": serial,
    })
    if not answer.get("success"):
        sys.exit(f"FAIL: move {serial} -> {node} refused: {answer}")
    w.say(f"{serial} -> {node}: order {answer['orderId']}")
    return answer["orderId"]


def settle(w, orders: dict[str, str], timeout_s: float, during=None,
           cancel=None) -> dict[str, str]:
    """Pumps the frames until every order in `orders` (name -> id) ended; their states.

    `w` is the drill's world (`pump`, `say`). An order still open at the timeout is
    cancelled with `cancel(order_id)`, by default straight through the order service.
    """
    ends: dict[str, str] = {}
    deadline = time.monotonic() + timeout_s
    while time.monotonic() < deadline and len(ends) < len(orders):
        w.pump()
        if during:
            during()
        for name, oid in orders.items():
            if name not in ends:
                state = grpc("GetOrderStatus", {"order_id": oid}).get("state")
                if state in ENDED:
                    ends[name] = state
                    w.say(f"{name} {state}")
        time.sleep(0.5)
    for name in orders.keys() - ends.keys():
        ends[name] = "OPEN"
        if cancel:
            cancel(orders[name])
        else:
            grpc("CancelOrder", {"envelope": {"message_id": str(uuid.uuid4())},
                                 "external_id": orders[name]})
        w.say(f"{name} still open after {timeout_s:.0f} s: cancelled")
    return ends


def wait(what: str, done, timeout_s: float):
    deadline = time.monotonic() + timeout_s
    while time.monotonic() < deadline:
        found = done()
        if found:
            return found
        time.sleep(2)
    sys.exit(f"FAIL: {what} within {timeout_s:.0f} s")


def handovers() -> int:
    log = STACK / "robot-sim.log"
    return log.read_text(encoding="utf-8", errors="replace").count("took the handover") if log.exists() else 0


def last_frame() -> dict:
    """The fleet's latest frame on its event stream, `{}` before the first."""
    out = subprocess.run(
        ["docker", "exec", "probe-redis", "redis-cli", "--raw", "XREVRANGE",
         "probe:fleet:events", "+", "-", "COUNT", "50"],
        capture_output=True, text=True, encoding="utf-8", errors="replace", check=True,
    )
    for line in out.stdout.splitlines():
        line = line.strip()
        if line.startswith("{") and '"robots"' in line:
            return json.loads(line)
    return {}


def last_frame_robots() -> dict:
    """The robots of the fleet's latest frame on its event stream, by serial."""
    return {r["serial_number"]: r for r in last_frame().get("robots", []) if r.get("serial_number")}


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument(
        "--equipment", default="normal", help="normal, error:N or misplaced (default normal)")
    parser.add_argument("--keep", action="store_true", help="leave the stack up at the end")
    parser.add_argument("--fork", action="store_true", help="the first robot works the rack as a fork")
    args = parser.parse_args()
    failing = args.equipment != "normal"
    misplaced = args.equipment == "misplaced"
    if failing and args.fork != misplaced:
        # A step-numbered scenario drives the PIO module, and the rack has none; a
        # misplaced payload is what the fork's own sensors are there to find.
        sys.exit("--fork runs with --equipment normal or misplaced, and misplaced only with --fork")

    flags = ["-Conduit", "-Plaintext", "-NoPatrol"]
    if failing:
        flags += ["-RobotEquipment", args.equipment]
    if args.fork:
        flags.append("-Fork")
    print(f"stack: {' '.join(flags)}")
    stack("-Stop")
    stack(*flags)
    wait("both robots took the fleet's handover", lambda: handovers() >= 2, 120)

    # A misplaced pick at the conveyor cell would stall its equipment for the
    # step's whole time-out; the rack alone shows the scanner's finding.
    cells = [RACK] if misplaced else [RACK, CELLS[1]] if args.fork else CELLS
    orders = []
    for cell in cells:
        answer = grpc("SubmitOrder", {
            "order_source": "MES",
            "envelope": {"message_id": str(uuid.uuid4())},
            "source_zone_id": cell["pick"], "dest_zone_id": cell["drop"],
            "payload_type": "pallet",
            "steps": [{"kind": "STEP_PICK", "target": cell["pick"]},
                      {"kind": "STEP_DROP", "target": cell["drop"]}],
        })
        if not answer.get("success"):
            sys.exit(f"FAIL: order {cell['pick']} -> {cell['drop']} refused: {answer}")
        orders.append((cell, answer["orderId"]))
        print(f"order {answer['orderId']}: pick {cell['pick']}, drop {cell['drop']}")

    started = time.monotonic()

    def ended():
        statuses = [grpc("GetOrderStatus", {"order_id": oid}) for _, oid in orders]
        open_ = [s for s in statuses if s.get("state") not in ENDED]
        return None if open_ else statuses

    statuses = wait("the orders ended", ended, 240)
    print(f"ended in {time.monotonic() - started:.0f} s")

    failures = []
    robots = last_frame_robots()
    for (cell, oid), status in zip(orders, statuses):
        state = status.get("state")
        place = status.get("payloadLocation", {})
        print(f"order {oid}: {state} · payload {place}")
        if failing:
            failure = status.get("equipmentFailure")
            if state != "ORDER_FAILED" or not failure:
                failures.append(f"{oid}: expected a failed handshake, got {state} {failure}")
            elif place.get("kind") != "PAYLOAD_PLACE_ORIGIN" or place.get("target") != cell["pick"]:
                failures.append(f"{oid}: the payload should never have left {cell['pick']}: {place}")
            if misplaced:
                cause = (failure or {}).get("cause")
                if cause != "HANDSHAKE_CAUSE_PAYLOAD_ABSENT":
                    failures.append(f"{oid}: expected the scanner's payload absent, got {cause}")
                robot = robots.get(cell["robot"])
                x, y = cell["done_at"]
                if not robot or abs(robot["x"] - x) > 0.5 or abs(robot["y"] - y) > 0.5:
                    failures.append(f"{cell['robot']} should never have left the entry node {cell['done_at']}: {robot}")
                else:
                    print(f"{cell['robot']} stays at the rack dock's entry node "
                          f"({robot['x']:.2f}, {robot['y']:.2f})")
        else:
            if state != "ORDER_COMPLETED":
                failures.append(f"{oid}: expected completed, got {state} {status.get('errorMessage', '')}")
            if place.get("target") != cell["drop"]:
                failures.append(f"{oid}: the payload should be at {cell['drop']}: {place}")
            robot = robots.get(cell["robot"])
            if not robot:
                failures.append(f"{cell['robot']}: not in the fleet's last frame")
            else:
                x, y = cell["done_at"]
                if abs(robot["x"] - x) > 0.5 or abs(robot["y"] - y) > 0.5:
                    failures.append(
                        f"{cell['robot']} should stand at its drop dock's entry node {cell['done_at']}, "
                        f"stands at ({robot['x']:.2f}, {robot['y']:.2f})")
                else:
                    print(f"{cell['robot']} stands at its drop dock's entry node "
                          f"({robot['x']:.2f}, {robot['y']:.2f})")

    if not args.keep:
        stack("-Stop")
    for f in failures:
        print(f"FAIL: {f}")
    print("PASS" if not failures else f"{len(failures)} expectation(s) failed")
    return 0 if not failures else 1


if __name__ == "__main__":
    sys.exit(main())
