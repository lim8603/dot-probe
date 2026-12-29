"""A robot drives as its load needs, through the real Solution and fleet (ADR-099).

The dev stack's first robot carries one order after another in its own cell, the
same pick and drop each time, and only the payload changes: a heavy pallet with
no number of its own, and a drum whose site tag holds the jerk down and declares a
vibration band. An order of a payload type the solution does not declare goes
first, and no robot is to move for it (ADR-086). While each of the others runs, the
drill asks the fleet for the limits the robot reports
(`GET /robots/{id}/drive-limits`) and keeps what it reported laden; at the end
it prints a table of each order's time and those limits.

Expectations: the order of the undeclared type is refused, and every other
completes; the robot reports its limits with the
settings in (`without_settings` false); laden with the pallet its gross mass
slows the acceleration (`gross_mass`, load mass known); with the drum the tag
sets the jerk.

Needs the Docker data tier, `grpcurl` on PATH, and the seed applied with its
drive facts and payloads:

  powershell -ExecutionPolicy Bypass -File deploy/run-local-stack.ps1 -Conduit -Plaintext -NoPatrol
  powershell -ExecutionPolicy Bypass -File deploy/seed-protocol-port.ps1 -Plaintext -Redraw -DriveLimits

The drill starts the stack itself (stopping one already up) and stops it at the
end unless `--keep`. Exit 0 = every expectation held.

  python deploy/drills/drive_limits_drill.py
"""

import argparse
import json
import sys
import time
import urllib.request
import uuid

from robot_sim_orders import CELLS, ENDED, grpc, handovers, last_frame_robots, stack, wait

SOLUTION = "http://127.0.0.1:8080"
FLEET_HTTP = "http://127.0.0.1:8081"
# The seed's payloads (-DriveLimits) and one the solution does not declare.
LOADS = ["drill-pallet", "drill-drum"]
UNDECLARED = "drill-undeclared"


def http(method: str, url: str, token: str | None = None, body: dict | None = None) -> dict:
    data = None if body is None else json.dumps(body).encode()
    request = urllib.request.Request(url, data=data, method=method)
    request.add_header("content-type", "application/json")
    if token:
        request.add_header("authorization", f"Bearer {token}")
    with urllib.request.urlopen(request, timeout=10) as response:
        return json.loads(response.read() or b"{}")


def token() -> str:
    return http("POST", f"{SOLUTION}/api/v1/auth/login",
                body={"username": "developer", "password": "developer"})["fleet_token"]


def submit(cell: dict, load: str) -> dict:
    """Orders the cell's pick and drop of `load`; the fleet's answer."""
    return grpc("SubmitOrder", {
        "order_source": "MES",
        "envelope": {"message_id": str(uuid.uuid4())},
        "source_zone_id": cell["pick"], "dest_zone_id": cell["drop"],
        "payload_type": load,
        "steps": [{"kind": "STEP_PICK", "target": cell["pick"]},
                  {"kind": "STEP_DROP", "target": cell["drop"]}],
    })


def refused_undeclared(cell: dict) -> list[str]:
    """What failed of an order of a type nobody declared being refused for that."""
    order = submit(cell, UNDECLARED).get("orderId")
    if not order:
        return [f"{UNDECLARED}: the order was not taken to be judged"]
    status = {}
    deadline = time.monotonic() + 30
    while time.monotonic() < deadline and status.get("state") not in ENDED:
        status = grpc("GetOrderStatus", {"order_id": order})
        time.sleep(0.5)
    said = (status.get("state"), status.get("rejectionReason"))
    print(f"{UNDECLARED}: {' '.join(str(word) for word in said)}")
    if said == ("ORDER_REJECTED", "REJECTION_UNKNOWN_PAYLOAD_TYPE"):
        return []
    return [f"{UNDECLARED}: expected refused as an unknown payload type, got {said}"]


def axis(report: dict, name: str) -> str:
    for limit in report.get("axes", []):
        if limit["axis"] == name:
            source = limit["source"]
            if limit.get("tag"):
                source += f":{limit['tag']}"
            return f"{limit['value']:.2f} {source}"
    return "-"


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--keep", action="store_true", help="leave the stack up at the end")
    args = parser.parse_args()
    # Each order's line as it ends, not at the drill's end.
    sys.stdout.reconfigure(line_buffering=True)

    stack("-Stop")
    stack("-Conduit", "-Plaintext", "-NoPatrol")
    wait("both robots took the fleet's handover", lambda: handovers() >= 2, 120)
    cell = CELLS[0]
    robot = wait(f"{cell['robot']} in the fleet's frame",
                 lambda: last_frame_robots().get(cell["robot"]), 60)["robot_id"]
    bearer = token()
    # A run that faulted leaves its orders held; the payload went back where it was
    # picked, as the drive simulator starts every robot empty again.
    for held in http("GET", f"{FLEET_HTTP}/missions/held", bearer) or []:
        http("POST", f"{FLEET_HTTP}/missions/{held['mission_id']}/settle", bearer,
             {"outcome": "returned_to_origin"})
        print(f"settled held mission {held['mission_id']} (order {held['order_id']})")

    def report() -> dict | None:
        return http("GET", f"{FLEET_HTTP}/robots/{robot}/drive-limits", bearer).get("reported")

    idle = wait("the robot's first report", report, 60)
    print(f"standing: speed {axis(idle, 'speed_mps')} · accel {axis(idle, 'accel_mps2')} · "
          f"without settings {idle.get('without_settings')}")

    failures = []
    if idle.get("without_settings"):
        failures.append("the robot drives without the settings its fleet hands it")
    failures += refused_undeclared(cell)
    rows = []
    for load in LOADS:
        answer = submit(cell, load)
        if not answer.get("success"):
            failures.append(f"{load}: order refused: {answer}")
            continue
        order = answer["orderId"]
        started = time.monotonic()
        laden = None
        # Every distinct load mass reported while the order ran, in order: the load
        # named between the pick and the drop, and not known while either hands over.
        seen: list[tuple[float, dict, dict]] = []
        deadline = started + 300
        status = {}
        faulted = []
        while time.monotonic() < deadline:
            status = grpc("GetOrderStatus", {"order_id": order})
            now = report()
            mass = (now or {}).get("load_mass") or {}
            # Laden = any load mass but a known nothing.
            if mass and (mass.get("kind") != "known" or (mass.get("kg") or 0) > 0):
                laden = now
                if not seen or seen[-1][1] != mass:
                    seen.append((time.monotonic() - started, mass, now))
            if status.get("state") in ENDED:
                break
            # A robot that faults holds its order rather than end it.
            faulted = [s for s, r in last_frame_robots().items() if r.get("fault") == "Fault"]
            if faulted:
                failures.append(f"{load}: {', '.join(faulted)} faulted while the order ran")
                break
            time.sleep(1)
        took = time.monotonic() - started
        state = status.get("state")
        print(f"{load}: {state} in {took:.0f} s")
        if state != "ORDER_COMPLETED":
            failures.append(f"{load}: expected completed, got {state} {status.get('errorMessage', '')}")
        for at, mass, _ in seen:
            print(f"  {at:5.1f} s  {mass.get('kind')} {mass.get('kg') or ''}")
        named = next((now for _, mass, now in seen if mass.get("kind") == "known"), None)
        laden = named or laden
        rows.append((load, took, laden))
        if faulted:
            # The rest would go to another robot, or wait on this one.
            break

        if laden is None:
            failures.append(f"{load}: the robot never reported a load")
        elif load == "drill-pallet":
            mass = laden.get("load_mass") or {}
            if mass.get("kind") != "known" or "gross_mass" not in axis(laden, "accel_mps2"):
                failures.append(f"{load}: expected a known mass slowing the acceleration, got {laden}")
        elif load == "drill-drum":
            if "tag:drill-liquid" not in axis(laden, "jerk_mps3"):
                failures.append(f"{load}: expected the tag to set the jerk, got {laden}")

    print()
    print("| load | time s | load mass | speed | accel | decel | jerk |")
    print("|---|---|---|---|---|---|---|")
    for load, took, laden in rows:
        mass = (laden or {}).get("load_mass") or {}
        print(f"| {load} | {took:.0f} | {mass.get('kind', '-')} {mass.get('kg') or ''} | "
              f"{axis(laden or {}, 'speed_mps')} | {axis(laden or {}, 'accel_mps2')} | "
              f"{axis(laden or {}, 'decel_mps2')} | {axis(laden or {}, 'jerk_mps3')} |")

    if not args.keep:
        stack("-Stop")
    for f in failures:
        print(f"FAIL: {f}")
    print("PASS" if not failures else f"{len(failures)} expectation(s) failed")
    return 0 if not failures else 1


if __name__ == "__main__":
    sys.exit(main())
