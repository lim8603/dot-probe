"""The emergency stop latch drill: a simulation's immediate stop latches the real fleet's emergency stop, which an administrator releases at the console (ADR-079 · ADR-088 D5).

A live solution only drains when it stops, so the latch is engaged by stopping a
simulation at once: a draft of the live solution, on a fleet install of its own
and with simulators named, started as a simulation on the stack's fleet. The
drill reads the fleet's side: its status (`estop_latched`) and its robots'
Emergency alarms; the console's banner and its release are seen in a browser
between `restore` and `check`. The console's fleet view draws only a live
solution's fleet, so the latch is shown once the stack runs the live solution
again: the latch outlives the fleet's restart.

  prepare  a fleet install of the drill's own (host drill-estop-latch, the same
           fleet build as the live one), two simulator installs
           with no address (no scenario is pushed), and the draft
           drill-estop-latch cloned from the live solution as a SIMULATION
           with them; the live solution is stopped (drained), for one fleet
           serves one solution. A draft carries no world of its own and runs on
           the one its fleet stands on, so the live solution's is written to
           storages/estop-latch-drill/world.ir.json for the stack to boot
           with. The install is reached at gRPC port 21069:
           Solution keeps a simulation off every address a live fleet is
           reached at, and the live installs name 21061. Prints the install id
           the stack starts with.
  run      starts the draft, waits for the fleet to serve it and both robots
           to be heard, stops it at once: the fleet holds its emergency stop
           and each robot stands in its emergency stop. The latch is left
           engaged for the console.
  restore  stops the draft if it runs and starts the live solution again, on
           the stack started again on the live install.
  check    the latch was released (by the console): the fleet resumes the robots
           unless the console did, each robot is reset at its panel and stands
           out of its emergency stop.

  python deploy/drills/estop_latch_drill.py prepare
  powershell -ExecutionPolicy Bypass -File deploy/run-local-stack.ps1 -Conduit -Plaintext -NoPatrol -NoBuild -RobotModels panel-reset.toml,panel-reset.toml -SwInstanceId <the drill's install> -FleetGrpcPort 21069 -BootWorld storages/estop-latch-drill/world.ir.json
  python deploy/drills/estop_latch_drill.py run
  powershell -ExecutionPolicy Bypass -File deploy/run-local-stack.ps1 -Stop
  powershell -ExecutionPolicy Bypass -File deploy/run-local-stack.ps1 -Conduit -Plaintext -NoPatrol -NoBuild -RobotModels panel-reset.toml,panel-reset.toml -SwInstanceId <the live install>
  python deploy/drills/estop_latch_drill.py restore
  (the console: /fleet on the live solution shows the banner; release it as an administrator)
  python deploy/drills/estop_latch_drill.py check

Exit 0 = every expectation of the step held.
"""

import argparse
import sys
import time

from drill_common import REPO, solution_sql
from drive_limits_drill import FLEET_HTTP, SOLUTION, http, token
from handover_drill import C1, C2, ROBOT_SIM, emergency_on, until
from link_loss_drill import World

API = f"{SOLUTION}/api/v1"
LIVE_NAME = "dev-robot-cells"
DRAFT_NAME = "drill-estop-latch"
FLEET_HOST = "drill-estop-latch"
SIM_HOSTS = ("drill-estop-latch-order-sim", "drill-estop-latch-robot-sim")
# The drill fleet's gRPC port: Solution keeps a simulation off every address a live
# fleet is reached at, so the stack's fleet runs on another for the drill.
DRILL_GRPC_PORT = 21069
# The live solution's world, which the drill's fleet boots with.
WORLD_IR = REPO / "storages" / "estop-latch-drill" / "world.ir.json"
# How long a solution is given to start, drain or stop, s.
SETTLE_S = 120


def login() -> str:
    return http("POST", f"{API}/auth/login", body={"username": "developer", "password": "developer"})["access_token"]


def listing(bearer: str, path: str, only: str = "") -> list[dict]:
    """The first page of `path`, at most 100 rows: `only` narrows a list that outgrows it."""
    got = http("GET", f"{API}{path}?page=0&page_size=100{only}", bearer)
    return got["items"] if isinstance(got, dict) else got


def solution(bearer: str, name: str, lifecycle: str) -> dict | None:
    return next((s for s in listing(bearer, "/solutions", f"&filter[lifecycle]={lifecycle}")
                 if s["name"] == name and s.get("lifecycle") == lifecycle), None)


def install(bearer: str, host: str, like: dict, service_url: str | None) -> dict:
    """The install on `host` of `like`'s build at `service_url`, made or pointed
    there when it is not."""
    found = next((i for i in listing(bearer, "/sw-instances") if i.get("host_name") == host), None)
    row = {
        "artifact_id": like["artifact_id"],
        "host_name": host,
        "host_address": "127.0.0.1",
        "state": "Running",
        "service_url": service_url,
    }
    if found is None:
        return http("POST", f"{API}/sw-instances", bearer, row)
    if found.get("service_url") != service_url:
        return http("PUT", f"{API}/sw-instances/{found['id']}", bearer, row)
    return found


def wait_state(bearer: str, sid: str, states: tuple[str, ...], within: float) -> str:
    deadline = time.monotonic() + within
    state = ""
    while time.monotonic() < deadline:
        state = http("GET", f"{API}/solutions/{sid}", bearer)["state"]
        if state in states:
            return state
        time.sleep(1)
    return state


def fleet_status() -> dict:
    return http("GET", f"{FLEET_HTTP}/status", token())


def make_draft(bearer: str, live: dict, name: str, fleet_id: str, sim_ids: list[str]) -> dict:
    """The draft `name` cloned from the live solution, as a simulation on the fleet
    install `fleet_id` with the order and robot simulators' installs `sim_ids`."""
    draft = solution(bearer, name, "draft")
    if draft is None:
        draft = http("POST", f"{API}/solutions/{live['id']}/clone", bearer, {"name": name})
    http("PUT", f"{API}/solutions/{draft['id']}/environment-profile", bearer, {"profile": "SIMULATION"})
    http("PUT", f"{API}/solutions/{draft['id']}/fleet", bearer,
         {"fleet_sw_instance_id": fleet_id, "fleet_backup_sw_instance_id": None})
    s = http("GET", f"{API}/solutions/{draft['id']}", bearer)
    http("PUT", f"{API}/solutions/{draft['id']}", bearer, {
        "name": s["name"],
        "robot_assignments": s["robot_assignments"],
        "policy_json": s.get("policy_json"),
        "sw_package_ids": s.get("sw_package_ids"),
        "work_instruction_ids": s.get("work_instruction_ids") or [],
        "job_template_ids": s.get("job_template_ids") or [],
        "payload_ids": s.get("payload_ids") or [],
        "organization_id": s.get("organization_id"),
        "sim_order_sw_instance_id": sim_ids[0],
        "sim_robot_sw_instance_id": sim_ids[1],
    })
    return draft


def prepare() -> list[str]:
    bearer = login()
    live = solution(bearer, LIVE_NAME, "live")
    if live is None:
        return [f"no live {LIVE_NAME}: seed it first"]
    live_fleet = next(i for i in listing(bearer, "/sw-instances") if i["id"] == live["fleet_sw_instance_id"])
    fleet = install(bearer, FLEET_HOST, live_fleet, f"http://127.0.0.1:{DRILL_GRPC_PORT}")
    sims = [install(bearer, host, live_fleet, None) for host in SIM_HOSTS]
    draft = make_draft(bearer, live, DRAFT_NAME, fleet["id"], [i["id"] for i in sims])
    world = solution_sql("SELECT p.world_ir FROM world_packs p JOIN solutions s USING (world_pack_hash) "
                         f"WHERE s.id = '{live['id']}' LIMIT 1")
    if not world:
        return [f"the live {LIVE_NAME} has no world: promote it again"]
    WORLD_IR.parent.mkdir(parents=True, exist_ok=True)
    WORLD_IR.write_text(world, encoding="utf-8")
    print(f"draft {draft['id']} on the fleet install {fleet['id']}, simulators {[i['id'] for i in sims]}")
    if live["state"] != "Stopped":
        http("POST", f"{API}/solutions/{live['id']}/stop", bearer, {})
        state = wait_state(bearer, live["id"], ("Stopped",), SETTLE_S)
        if state != "Stopped":
            return [f"the live {LIVE_NAME} did not stop within {SETTLE_S} s: {state}"]
        print(f"live {LIVE_NAME} {live['id']} stopped")
    print(f"start the stack with -SwInstanceId {fleet['id']} -FleetGrpcPort {DRILL_GRPC_PORT} "
          f"-BootWorld {WORLD_IR.relative_to(REPO).as_posix()}, then: run")
    return []


def run() -> list[str]:
    bearer = login()
    draft = solution(bearer, DRAFT_NAME, "draft")
    if draft is None:
        return ["no draft: prepare first"]
    if fleet_status().get("estop_latched"):
        return ["the fleet holds its emergency stop already: release it, then run again"]
    w = World(still_s=60)
    http("POST", f"{API}/solutions/{draft['id']}/start", bearer, {})
    state = wait_state(bearer, draft["id"], ("Running(Simulation)",), SETTLE_S)
    if state != "Running(Simulation)":
        return [f"the draft did not start: {state}"]
    if not until(w, lambda: fleet_status().get("serving_solution") == draft["id"]
                 and all(s in w.robot and w.robot[s].get("status") for s in (C1, C2)), SETTLE_S):
        return [f"the fleet never served the draft with both robots heard: {fleet_status()}, {sorted(w.robot)}"]
    w.say(f"the fleet serves the draft {draft['id']}; stopping it at once")
    http("POST", f"{API}/solutions/{draft['id']}/stop", bearer, {"mode": "immediate"})
    failed = []
    if not until(w, lambda: fleet_status().get("estop_latched"), 30):
        failed.append(f"the fleet does not hold its emergency stop 30 s after the immediate stop: {fleet_status()}")
    stood = until(w, lambda: all(emergency_on(w, s) for s in (C1, C2)), 30)
    w.say(f"latched {fleet_status().get('estop_latched')} · {C1} {emergency_on(w, C1)} · {C2} {emergency_on(w, C2)}")
    if not stood:
        failed.append(f"not every robot in its emergency stop: {C1} {emergency_on(w, C1)}, {C2} {emergency_on(w, C2)}")
    w.say(f"the draft is {wait_state(bearer, draft['id'], ('Stopped',), SETTLE_S)}")
    return failed


def check() -> list[str]:
    status = fleet_status()
    if status.get("estop_latched"):
        return ["the fleet still holds its emergency stop: release it at the console first"]
    w = World(still_s=60)
    try:
        http("POST", f"{FLEET_HTTP}/estop/resume", token(), {})
        w.say("the robots are resumed")
    except Exception as e:  # noqa: BLE001 - refused where the console resumed them already
        w.say(f"resume: {e}")
    until(w, lambda: all(s in w.robot for s in (C1, C2)), 30)
    failed = []
    for serial in (C1, C2):
        try:
            http("POST", f"{ROBOT_SIM}/robots/{w.robot_id(serial)}/reset", token())
        except Exception as e:  # noqa: BLE001 - each robot is still tried
            failed.append(f"{serial}'s reset: {e}")
    if not until(w, lambda: not emergency_on(w, C1) and not emergency_on(w, C2), 30):
        failed.append(f"still in emergency stop after the release and reset: "
                      f"{C1} {emergency_on(w, C1)}, {C2} {emergency_on(w, C2)}")
    w.say(f"released; {C1} {emergency_on(w, C1)} · {C2} {emergency_on(w, C2)}")
    return failed


def restore() -> list[str]:
    bearer = login()
    failed = []
    draft = solution(bearer, DRAFT_NAME, "draft")
    if draft and draft["state"] != "Stopped":
        http("POST", f"{API}/solutions/{draft['id']}/stop", bearer, {"mode": "immediate"})
        if wait_state(bearer, draft["id"], ("Stopped",), SETTLE_S) != "Stopped":
            failed.append("the draft did not stop")
    live = solution(bearer, LIVE_NAME, "live")
    if live and live["state"] == "Stopped":
        http("POST", f"{API}/solutions/{live['id']}/start", bearer, {})
        print(f"live {LIVE_NAME} {live['id']} started: start the stack again on its install "
              f"{live['fleet_sw_instance_id']}")
    return failed


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("step", choices=("prepare", "run", "check", "restore"))
    args = parser.parse_args()
    sys.stdout.reconfigure(line_buffering=True)
    failed = {"prepare": prepare, "run": run, "check": check, "restore": restore}[args.step]()
    for failure in failed:
        print(f"  - {failure}")
    print("PASS" if not failed else "FAIL")
    return 0 if not failed else 1


if __name__ == "__main__":
    sys.exit(main())
