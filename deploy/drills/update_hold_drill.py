"""The update hold drill: a robot the fleet holds for a software update, through the real Solution, fleet, host agent and robot server.

The fleet parks a robot at its service point and keeps it there itself, sending
it nothing, until Solution says how the update ended (See ADR-048). CONDUIT-01
runs here as a site's robot does: a robot server a host agent installed, started
and restarts. Each scene holds it once, with an order for it left open meanwhile
that it carries out once let go:

  cancelled     the install fails; for 30 s the robot does not move, the fleet
                sends it no dispatch and no interrupt, and it stays on its hold;
                the update cancelled in Solution ends the order cancelled
  fleet again   the fleet is restarted with the robot held after a failed
                install: the new run holds it still, past the time robots have to
                claim their work, stands sw_update_failed again, and the
                install's success ends the hold
  robot again   the robot's process is killed while it is held and its agent
                starts it again: the hold stands throughout and after, and is
                cancelled; how long robot_comms_lost stood, and its grade, is
                said, not judged
  installed     a new version is installed for real: Solution's worker has the
                agent fetch it, the agent asks the robot twice whether it may be
                stopped, stops it, starts the new version and hears it, and
                only then the hold ends; robot_comms_lost is said as above

In the first three the update names a release of software the robot does not run,
so the install really fails and the robot stays held for a person. The success in
`fleet again` the drill writes into Solution's update ledger; the last scene's is
the install's own. Its two versions pack one executable under two numbers: that
the new one runs is read from the path and the id of the process.

Through the run no robot touches another, and none that holds a task stands a
minute with no alarm on it.

Needs the plaintext conduit stack without its first robot, its order ledger
emptied, on the curve seed, and both binaries built:

  cargo build -p probe-robot-server --bin robot-serve
  cargo build -p probe-agent-server --features serve,insecure-plaintext --bin agent-serve
  powershell -File deploy/seed-protocol-port.ps1 -Plaintext -Redraw -CurveDrill -WorkDone stay -DriveLimits
  powershell -File deploy/run-local-stack.ps1 -Conduit -Plaintext -NoPatrol -ResetLedger -FirstRobotOutside -SwInstanceId <install id>
  python deploy/drills/update_hold_drill.py --sw-instance-id <install id>

However it ends, the drill stops its agent and its robot and takes its packages,
releases and installs out of Solution's ledger again. The agent and the robot
print into storages/update-hold-drill/agent.log. Exit 0 = every expectation held.
"""

import argparse
import json
import math
import os
import re
import shutil
import subprocess
import sys
import time
from dataclasses import dataclass
from pathlib import Path

import r11c_rejoin as host_agent
from drill_common import BIN, ota_public_key, solution_sql, stack_robot_id
from drive_limits_drill import FLEET_HTTP, http, token
from fleet_restart_drill import AfterRestart, log_matches, settle_until
from handover_drill import Interrupts
from link_loss_drill import C1, C2, COMMS_LOST, NODES, collisions, hold, move
from rename_drill import (
    FAILED, HEARD_WITHIN_S, SETTLED_WITHIN_S, WAITS_AT, Drill, RenameWorld, cancel_update, put_back,
    release, send_update, signalled, update_ended, write_installed,
)
from robot_sim_orders import REPO

KEPT = REPO / "storages" / "update-hold-drill"
AGENT_DATA = KEPT / "agent"
AGENT_LOG = KEPT / "agent.log"
AGENT_ADDR = "127.0.0.1:27712"
DISCOVERY_PORT = 27711
ROBOT_PEER_PORT = 21131
PREFIX = "update-hold-drill-"
ROBOT_PACKAGE = f"{PREFIX}robot"
AGENT_PACKAGE = f"{PREFIX}agent"
HOST_NAME = f"{PREFIX}host"
MODEL = REPO / "deploy" / "robot-sim" / "handover-reboot.toml"
MODEL_START = "start = { x = 14.0, y = 30.0 }"
EXE = ".exe" if os.name == "nt" else ""
# How far a robot standing still may seem to move, m.
STILL_M = 0.01
# How long a held robot is watched standing still, s.
STILL_S = 30.0
# How long the new run of a restarted fleet is watched, s: past the 60 s robots have
# to claim the work they hold.
CLAIMED_S = 75.0
# How long a robot may take from its process started to ready, s.
READY_WITHIN_S = 90.0
# How long an install may take, s: the fetch of the release and the agent's ten
# asks whether the new version answers.
INSTALLED_WITHIN_S = 180.0
# The robot server's line for the agent's question whether it may be taken down.
SAFETY_ASKED = re.compile(r"robot: safety asked(.*)")
SCENES = ("cancelled", "fleet again", "robot again", "installed")


class Sent(Interrupts):
    """The work and the interrupts the fleet sends one robot."""

    LEAVES = {"cmd": "cmd", "interrupt": "interrupt"}
    # `InterruptKind.RELEASE` of conduit.proto, which lets a task's drive on, and the
    # field an interrupt's kind is in.
    RELEASE, KIND = 5, 2

    def between(self, since: float, until: float) -> dict[str, int]:
        """How many dispatches, releases and other interrupts were sent in
        [since, until], monotonic s."""
        counted = {"dispatch": 0, "release": 0, "other interrupt": 0}
        for t, what, f in list(self.heard):
            if since <= t <= until:
                counted["dispatch" if what == "cmd" else
                        "release" if f.get(self.KIND) == self.RELEASE else "other interrupt"] += 1
        return counted


@dataclass
class Held:
    """A robot held for an update: the order, Solution's signal and the hold's task."""

    order: str
    signal: str
    ticket: str


class RobotHost:
    """CONDUIT-01's computer: a host agent enrolled with Solution, and the robot server
    it installed."""

    def __init__(self, w: RenameWorld, rid: str):
        self.w, self.rid = w, rid
        self.agent: subprocess.Popen | None = None
        self.releases: dict[str, tuple[str, str]] = {}
        self.versions = [time.strftime(f"{n}.%Y%m%d.%H%M%S") for n in (1, 2)]

    def package(self, version: str) -> bytes:
        """A robot release: the server built here and a model that starts at the wait node."""
        text = MODEL.read_text(encoding="utf-8")
        if MODEL_START not in text:
            sys.exit(f"FAIL: {MODEL} no longer reads `{MODEL_START}`: the drill cannot move its start")
        x, y = NODES[WAITS_AT[C1]]
        manifest = {"schema_version": 1, "package_name": ROBOT_PACKAGE, "executable": f"robot-serve{EXE}",
                    "args": ["robot.toml"], "peer_port": ROBOT_PEER_PORT, "stop_grace_secs": 10}
        return host_agent.zipped({
            "probe-manifest.json": json.dumps(manifest).encode(),
            f"robot-serve{EXE}": (BIN / f"robot-serve{EXE}").read_bytes(),
            "robot.toml": text.replace(MODEL_START, f"start = {{ x = {x:.1f}, y = {y:.1f} }}").encode(),
            "version.txt": version.encode(),
        })

    def set_up(self) -> None:
        """Registers the releases, enrolls the agent and has it install the first one, as a
        person at the site would."""
        shutil.rmtree(KEPT, ignore_errors=True)
        AGENT_DATA.mkdir(parents=True)
        host_agent.base.RUN.mkdir(parents=True, exist_ok=True)
        host_agent.forget_earlier_runs(PREFIX)
        first, second = self.versions
        self.releases[first] = host_agent.register(ROBOT_PACKAGE, first, self.package(first))
        package_id = solution_sql(f"SELECT id FROM sw_packages WHERE name = '{ROBOT_PACKAGE}'")
        self.releases[second] = host_agent.add_release(package_id, second, self.package(second))
        agent_release, _ = host_agent.register(AGENT_PACKAGE, first, host_agent.zipped({"readme.txt": b"drill agent\n"}))
        self.w.say(f"releases of {ROBOT_PACKAGE}: {first} and {second}")

        env = {k: v for k, v in os.environ.items() if not k.startswith("PROBE_TLS_")}
        env.update({
            "PROBE_AGENT_DATA_DIR": str(AGENT_DATA), "PROBE_AGENT_CONTROL_ADDR": AGENT_ADDR,
            "PROBE_AGENT_DISCOVERY_PORT": str(DISCOVERY_PORT),
            "PROBE_AGENT_REPORT_URL": "http://127.0.0.1:27420", "OTA_PUBLIC_KEY": ota_public_key(),
            "RUST_LOG": "info",
        })
        with AGENT_LOG.open("wb") as log:
            self.agent = subprocess.Popen([str(BIN / f"agent-serve{EXE}")], env=env, stdin=subprocess.DEVNULL,
                                          stdout=log, stderr=subprocess.STDOUT)
        row = self.enroll(agent_release)
        host_agent.STATE["owner_token"] = solution_sql(f"SELECT agent_owner_token FROM sw_instances WHERE id = '{row}'")

        _, artifact = self.releases[first]
        self.command("Stage", {"release_id": artifact}, 300)
        frames = self.command("Install", {
            "release_id": artifact, "safety_basis": "SAFETY_BASIS_HUMAN_AT_SITE",
            "instance_config": {
                "ROBOT_ID": self.rid, "CONDUIT_BROKER_HOST": "127.0.0.1", "CONDUIT_BROKER_PORT": "1883",
                "ROBOT_DATA_DIR": str(KEPT / "robot"), "ROBOT_PEER_ADDR": f"127.0.0.1:{ROBOT_PEER_PORT}",
                "ROBOT_PACKAGE_NAME": ROBOT_PACKAGE, "RUST_LOG": "info",
            }}, 180)
        if not frames or frames[-1].get("state") != "INSTALL_COMPLETED":
            raise RuntimeError(f"the first install did not complete: {frames[-1:]}")
        host_agent.api("POST", "/sw-instances", {
            "artifact_id": artifact, "host_name": HOST_NAME, "agent_instance_id": row, "host_kind": "Robot",
            "robot_instance_id": self.rid, "source": "Manual", "state": "Running"})
        self.w.say(f"{ROBOT_PACKAGE} {first} installed and started (pid {self.pid()})")

    def enroll(self, agent_release: str) -> str:
        """Has Solution discover the agent and approve it as the robot's; its row's id."""
        port = int(AGENT_ADDR.split(":")[1])
        deadline = time.monotonic() + 30
        while time.monotonic() < deadline:
            try:
                found = host_agent.api("POST", "/agent-discovery/scan", {
                    "targets": ["127.0.0.1"], "port": DISCOVERY_PORT, "mdns": False, "window_ms": 1000})
            except RuntimeError:
                found = []
            ours = next((c for c in found if c["control_port"] == port), None)
            if ours:
                return host_agent.api("POST", f"/agent-discovery/candidates/{ours['agent_id']}/approve", {
                    "release_id": agent_release, "host_name": HOST_NAME, "host_kind": "Robot",
                    "robot_instance_id": self.rid})["id"]
            time.sleep(1)
        raise RuntimeError(f"Solution did not discover the agent: see {AGENT_LOG}")

    def command(self, method: str, body: dict, timeout: float) -> list[dict]:
        frames = host_agent.grpc_stream(method, body, timeout, AGENT_ADDR)
        failed = [f["errorMessage"] for f in frames if f.get("errorMessage")]
        if failed:
            raise RuntimeError(f"{method}: {failed[-1]}")
        return frames

    def pid(self) -> int | None:
        """The process of the robot server the agent runs now."""
        try:
            pids = json.loads((AGENT_DATA / "running-pids.json").read_text(encoding="utf-8"))
        except (OSError, ValueError):
            return None
        return pids.get(ROBOT_PACKAGE)

    def kill_robot(self) -> int | None:
        pid = self.pid()
        if pid:
            host_agent.kill_pid(pid)
        return pid

    def stop(self) -> None:
        """Ends the agent first, for it would start the robot again."""
        if self.agent:
            self.agent.kill()
            self.agent.wait()
        self.kill_robot()
        host_agent.forget_earlier_runs(PREFIX)


def running_exe(pid: int | None) -> str:
    """The path of the program process `pid` runs, empty when there is none."""
    if not pid:
        return ""
    if os.name != "nt":
        return os.path.realpath(f"/proc/{pid}/exe")
    out = subprocess.run(["powershell", "-NoProfile", "-Command", f"(Get-Process -Id {pid}).Path"],
                         capture_output=True, text=True)
    return out.stdout.strip()


def silences(raised: list[tuple[float, str, str, str]], cleared: list[tuple[float, str, str]],
             serial: str, since: float) -> list[str]:
    """Each robot_comms_lost on `serial` since `since`: its grade, when it rose and how
    long it stood."""
    said = []
    for t, who, code, grade in raised:
        if who != serial or code != COMMS_LOST or t < since:
            continue
        end = next((c for c, w, k in cleared if w == serial and k == code and c >= t), None)
        said.append(f"{grade} at +{t - since:.1f} s, " + (f"stood {end - t:.1f} s" if end else "still stands"))
    return said


def judge_new_version(before: tuple[int | None, str], after: tuple[int | None, str], version: str,
                      asked: list[str]) -> list[str]:
    """What went wrong with a real install, from the robot's (process, program) before and
    after it and the agent's questions as the robot logged them (`asked`)."""
    f = []
    if not after[0] or after[0] == before[0]:
        f.append(f"the robot's process is {after[0]}, {before[0]} before the install: it was not restarted")
    if version not in Path(after[1]).parts:
        f.append(f"the robot runs {after[1] or 'nothing'}, not version {version}")
    if len(asked) < 2:
        f.append(f"the agent asked the robot {len(asked)} time(s) before stopping it, not twice")
    refused = [a for a in asked if "refused" in a]
    if refused:
        f.append(f"the robot refused to be taken down: {refused}")
    return f


class HoldDrill(Drill):
    """The rename drill's run, CONDUIT-01 on a host of its own."""

    def __init__(self, args):
        super().__init__(args)
        self.rid = self.id[C1]
        self.host = RobotHost(self.w, self.rid)

    def on_hold(self, held: Held) -> bool:
        return self.w.live.get(self.rid, {}).get("current_task") == held.ticket

    def take(self, release_id: str) -> Held | str:
        """Orders the update and waits for the frames to show the robot on its hold; what
        went wrong instead."""
        since = solution_sql("SELECT now()")
        order = send_update(self.w, C1, release_id)
        signal = signalled(self.rid, since)
        if not signal:
            return "the fleet never signalled the robot held"
        ticket = solution_sql(f"SELECT hold_ticket FROM sw_update_signals WHERE id = '{signal}'")
        held = Held(order, signal, ticket)
        if not settle_until(self.w, lambda: self.on_hold(held), HEARD_WITHIN_S):
            return f"the frames show the robot on {self.w.live[self.rid].get('current_task')}, not its hold {ticket}"
        self.w.say(f"held as {ticket[:8]}")
        return held

    def take_failed(self) -> Held | str:
        """As [`take`], by a release the robot cannot be given, until its failure stands."""
        held = self.take(release())
        if isinstance(held, str):
            return held
        if not settle_until(self.w, lambda: FAILED in self.w.alarms_on(self.rid), SETTLED_WITHIN_S):
            return f"{FAILED} never stood on the held robot"
        return held

    def leaves_hold(self, held: Held, seconds: float) -> list[str]:
        """Watches the held robot for `seconds`: what it did other than stand on its hold."""
        at = self.w.live[self.rid]
        x, y = at["x"], at["y"]

        def left() -> bool:
            r = self.w.live[self.rid]
            return not self.on_hold(held) or math.hypot(r["x"] - x, r["y"] - y) > STILL_M

        if not settle_until(self.w, left, seconds):
            return []
        r = self.w.live[self.rid]
        return [f"the held robot is on {r.get('current_task')} at ({r['x']:.2f}, {r['y']:.2f}), "
                f"held as {held.ticket} at ({x:.2f}, {y:.2f})"]

    def let_go(self, held: Held, state: str, waiting: str) -> list[str]:
        """Waits for the update order to end `state`, the hold and its alarm gone and the
        order that waited carried out; what went wrong."""
        f = []
        ended = update_ended(self.w, held.order)
        if ended != state:
            f.append(f"the update order is {ended}, not {state}")
        if not settle_until(self.w, lambda: not self.on_hold(held) and FAILED not in self.w.alarms_on(self.rid),
                            HEARD_WITHIN_S):
            f.append(f"the robot is still held: alarms {sorted(self.w.alarms_on(self.rid))}")
        return f + self.settle({"the order that waited": waiting})


def scene_cancelled(d: HoldDrill) -> None:
    w, name = d.w, SCENES[0]
    f = d.home(C2, C1)
    sent = Sent(d.rid)
    try:
        held = d.take_failed()
        if isinstance(held, str):
            return d.scene(name, f + [held])
        since = time.monotonic()
        waiting = d.order(move(w, C1, "N1"))
        f += d.leaves_hold(held, STILL_S)
        counted = sent.between(since, time.monotonic())
        if any(counted.values()):
            f.append(f"the fleet sent the held robot {counted}")
        ending = time.monotonic()
        cancel_update(held.signal)
        f += d.let_go(held, "cancelled", waiting)
        # The order that waited is dispatched and released in the same time.
        counted_after = sent.between(ending, time.monotonic())
        if counted_after["other interrupt"]:
            f.append(f"the fleet sent the robot {counted_after['other interrupt']} interrupt(s) as the hold ended")
        if not counted_after["dispatch"]:
            f.append("the listener heard no dispatch of the order that waited: its count of none proves nothing")
        f += sent.lost()
        w.say(f"sent while held: {counted}; from its end on: {counted_after}")
        d.scene(name, f)
    finally:
        sent.stop(KEPT / "sent.log")


def scene_fleet_again(d: HoldDrill) -> None:
    w, name = d.w, SCENES[1]
    f = d.home(C2, C1)
    held = d.take_failed()
    if isinstance(held, str):
        return d.scene(name, f + [held])
    waiting = d.order(move(w, C1, "N1"))
    d.restarts.now()
    after = AfterRestart(w, d.restarts.killed_ms)
    w.after = after
    if not settle_until(w, lambda: after.new_run() and d.on_hold(held), READY_WITHIN_S):
        return d.scene(name, f + [f"the new run shows the robot on {w.live[d.rid].get('current_task')}, "
                                  f"not its hold {held.ticket}"])
    f += d.leaves_hold(held, CLAIMED_S)
    f += after.failures()
    if (C1, FAILED) not in after.alarms_seen:
        f.append(f"the new run never stood {FAILED} on the held robot")
    if not write_installed(w, held.signal):
        f.append("the update was no failed one any more")
    f += d.let_go(held, "completed", waiting)
    d.scene(name, f)


def scene_robot_again(d: HoldDrill) -> None:
    w, name = d.w, SCENES[2]
    f = d.home(C2, C1)
    held = d.take_failed()
    if isinstance(held, str):
        return d.scene(name, f + [held])
    waiting = d.order(move(w, C1, "N1"))
    since = w.now()
    killed = d.host.kill_robot()
    w.say(f"killed the robot (pid {killed})")
    let_go: list[float] = []

    def back() -> bool:
        if not d.on_hold(held) and not let_go:
            let_go.append(w.now() - since)
        return (d.host.pid() not in (None, killed) and w.now() - since > HEARD_WITHIN_S
                and w.live[d.rid].get("status") != "Offline" and COMMS_LOST not in w.alarms_on(d.rid))

    if not settle_until(w, back, READY_WITHIN_S):
        f.append(f"the robot was not back within {READY_WITHIN_S:.0f} s: pid {d.host.pid()}, "
                 f"{w.live[d.rid].get('status')}")
    if let_go:
        f.append(f"the frames showed the robot off its hold {let_go[0]:.1f} s after the kill")
    f += d.leaves_hold(held, STILL_S)
    w.say(f"{COMMS_LOST} over the restart: {silences(w.raised, w.cleared, C1, since) or 'never stood'}")
    cancel_update(held.signal)
    f += d.let_go(held, "cancelled", waiting)
    d.scene(name, f)


def scene_installed(d: HoldDrill) -> None:
    w, name = d.w, SCENES[3]
    f = d.home(C2, C1)
    version = d.host.versions[1]
    before = (d.host.pid(), running_exe(d.host.pid()))
    log_at = AGENT_LOG.stat().st_size
    since = w.now()
    held = d.take(d.host.releases[version][0])
    if isinstance(held, str):
        return d.scene(name, f + [held])
    waiting = d.order(move(w, C1, "N1"))

    def status() -> str:
        return solution_sql(f"SELECT status FROM sw_update_signals WHERE id = '{held.signal}'")

    early: list[float] = []

    def ended() -> bool:
        # The status after the frame: a hold gone by a frame before the install's end is
        # one the fleet let go too early.
        off = not d.on_hold(held)
        now = status()
        if off and now in ("pending", "installing") and not early:
            early.append(w.now() - since)
        return now in ("installed", "failed", "cancelled")

    settle_until(w, ended, INSTALLED_WITHIN_S)
    w.say(f"the install is {status()}")
    if status() != "installed":
        reason = solution_sql(f"SELECT failure_reason FROM sw_update_signals WHERE id = '{held.signal}'")
        f.append(f"the install is {status()}: {reason}")
        cancel_update(held.signal)
        return d.scene(name, f)
    if early:
        f.append(f"the hold was gone {early[0]:.1f} s in, before the install ended")
    f += d.let_go(held, "completed", waiting)
    after = (d.host.pid(), running_exe(d.host.pid()))
    asked = [m.group(1).strip() for m in log_matches(AGENT_LOG, log_at, SAFETY_ASKED)]
    f += judge_new_version(before, after, version, asked)
    w.say(f"robot {before[0]} -> {after[0]} running {after[1]}; asked {len(asked)} time(s)")
    w.say(f"{COMMS_LOST} over the install: {silences(w.raised, w.cleared, C1, since) or 'never stood'}")
    d.scene(name, f)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--scenes", default=",".join(SCENES), help=f"comma-separated, of: {', '.join(SCENES)}")
    parser.add_argument("--timeout", type=float, default=300, help="for each scene's orders, s")
    parser.add_argument("--sw-instance-id", default="",
                        help="the install the stack's fleet names (-SwInstanceId), if it was given one")
    args = parser.parse_args()
    sys.stdout.reconfigure(line_buffering=True)
    scenes = [s.strip() for s in args.scenes.split(",")]
    if not set(scenes) <= set(SCENES):
        parser.error(f"--scenes takes {', '.join(SCENES)}")
    for binary in ("robot-serve", "agent-serve"):
        if not (BIN / f"{binary}{EXE}").exists():
            sys.exit(f"FAIL: no {BIN / binary}: build it first (see the drill's notes)")
    held = http("GET", f"{FLEET_HTTP}/missions/held", token()) or []
    if held:
        sys.exit(f"FAIL: {len(held)} mission(s) held from before: settle them first")
    stack_robot_id(0)
    d = HoldDrill(args)
    w = d.w
    try:
        d.host.set_up()
        if not settle_until(w, lambda: w.live.get(d.rid, {}).get("status") == "Ready"
                            and w.named(d.rid) == C1 and w.robot.get(C2), READY_WITHIN_S):
            sys.exit(f"FAIL: {C1} never stood ready: {w.live.get(d.rid)}")
        runs = {SCENES[0]: scene_cancelled, SCENES[1]: scene_fleet_again,
                SCENES[2]: scene_robot_again, SCENES[3]: scene_installed}
        try:
            for scene in scenes:
                runs[scene](d)
        finally:
            f = put_back(d)
        hold(w, 3.0)
        f += [f"{serial} stood {s:.0f} s on its task with no alarm" for _, serial, s in w.unexplained]
        touched = collisions(token())[d.touched:]
        if touched:
            f.append(f"{len(touched)} collision(s): {touched}")
        f += [f"restart {i + 1} printed no recovery banner" for i, b in enumerate(d.restarts.banners) if not b]
        d.scene("whole run", f)
    finally:
        d.host.stop()
    print("\n| scene | result | what went wrong |\n|---|---|---|")
    for name, verdict, said in d.results:
        print(f"| {name} | {verdict} | {'; '.join(said)} |")
    print(f"alarms raised: {sorted({(who, code, grade) for _, who, code, grade in w.raised})}")
    passed = all(verdict == "PASS" for _, verdict, _ in d.results)
    print("PASS" if passed else "FAIL")
    return 0 if passed else 1


if __name__ == "__main__":
    sys.exit(main())
