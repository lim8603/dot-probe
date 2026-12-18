"""The lifetime counters drill: a robot's counters through restarts, versions, a new fleet, a new site, a part replaced, a factory baseline, a replaced controller, a restore meant for another controller and a cloned disk, on a real robot server (ADR-091).

robot-sim keeps no lifetime counters, so CONDUIT-01 runs as a robot server of its
own on the stack's broker, its data folder under storages/counters-drill, and the
drill reads what came of each scene three ways: the Solution's copy
(`GET /robot-instances/{id}/counters`), the robot's own store (counters_store.py)
and, for a write, the Solution's audit log. A robot reports at most every ten
minutes, when its link comes up and as it stops, and the Solution reads the
fleets every minute, so the drill stops and starts the robot to have it report.

  --run restart    D1  killed, then stopped: the next start counts on, the chain goes on
  --run versions   D3  the oldest build released on the same data folder, then this one again
  --run promotion  D4  the fleet started again with no copy of the robot's counters
  --run move       D5  the Solution's copy dropped, as a site that never held it
  --run replace    D6  a part replaced
  --run baseline   D7  the factory baseline
  --run retry      D8  a write's request id sent again, for it and for another write
  --run restore    D9  a controller replaced right after rows the Solution had not
                       taken: the fleet gives them, then an empty data folder and a restore
  --run unfillable D12 rows made off the fleet, then the controller replaced and
                       restored onto: the Solution reads the gap as left by it
  --run controllers D11 a restore whose answer was lost, sent again to the controller
                       that replaced its target: an empty one, a copy of the target's
                       disk on another computer, and one on a computer reading none
  --run clone      D10 a disk cloned while the chain held reports only, restored onto
  --run all            D1, D3 - D9, D12, D11 and D10 in this order
  --run reboot     D2  on the RT PC, no fleet: --phase before, a reboot, --phase after

Runs D1 and D3 - D12 need the plaintext dev stack with the first robot outside robot-sim,
as the handover drill's run 2, and a robot-serve build. The Solution asks for a
robot's counters by its robot instance id, and the fleet files them under the id
it connects the robot by, so the stack connects CONDUIT-01 by its instance id, as
a site's roster does; the drill reads that id from the Solution and runs the
robot under it:

  cargo build -p probe-robot-server --bin robot-serve
  powershell -ExecutionPolicy Bypass -File deploy/run-local-stack.ps1 -Conduit -Plaintext -NoPatrol -FirstRobotOutside -FirstRobotId <CONDUIT-01's instance id> -SwInstanceId <id>
  python deploy/drills/counters_drill.py --run restart

The runs share one data folder and go in the order above: restore goes on with
the new controller's folder, unfillable with another's and leaves a gap no one can
fill, controllers asks a restore of a controller waiting for one, and clone, last, starts a copy of the folder the restart run kept while
the chain held reports only. A clone first would leave the Solution's chain
forked, which a person settles, and the restore would find nothing restorable.
versions needs the oldest build released, the first whose rows carry their
chain's identity (--old-server): an older one's rows are refused by design.

The Solution sends a restore to the controller connected when the request is
first made, with an identity of its own to go on under, and sends the same
again on every retry of that request id: the drill only names the request id.
The controllers of the controllers run all run on this PC, which every one of
them would read the same hardware value of, so each is given its own in
PROBE_HOST_ID.
The reboot run is the RT PC's, without a stack (deploy/drills/counters_drill.py
--run reboot --phase before|after --server <robot-serve> --data <folder>).

Exit 0 = every expectation held. What each scene saw is kept under
storages/counters-drill/<run>/.
"""

from __future__ import annotations

import argparse
import json
import os
import shutil
import signal
import subprocess
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path
from uuid import uuid4

import counters_store

REPO = Path(__file__).resolve().parents[2]
STACK = REPO / "storages" / "local-stack"
SCRATCH = REPO / "storages" / "counters-drill"
DATA = SCRATCH / "data"
# The data folder as the restart run left it, its chain reports only.
SNAPSHOT = SCRATCH / "data-after-restart"
EXE = "robot-serve.exe" if os.name == "nt" else "robot-serve"
ROBOT_SERVER = REPO / "target" / "debug" / EXE
MODEL = REPO / "deploy" / "robot-sim" / "counters-drill.toml"
C1_SERIAL = "CONDUIT-01"
# The robot's id: on the stack, its Solution robot instance id, which main reads
# before any scene; the reboot run, with no Solution, keeps this one.
C1_ID = "11111111-1111-1111-1111-111111111111"
SOLUTION ="http://127.0.0.1:8080/api/v1"
SOLUTION_DB = ("probe-postgres", "probe_solution")
LEDGER_DB = ("probe-timescale", "probe_fleet")
# A commit is a minute apart: past it, what the robot counted is committed.
COMMITTED_S = 70
# The Solution reads the fleets every minute.
TAKEN_IN_S = 150
STOPPED_WITHIN_S = 60
# The robot connects and announces itself within this after it starts.
CONNECTED_S = 20
WRITE_ANSWERED_WITHIN_S = 30
VERIFIED = "verified"
MISMATCH = "mismatch"
UNVERIFIED = "unverified"
# The hardware values the controllers run's controllers announce.
Y_HOST = "d11a0000-0000-4000-8000-0000000000a1"
Z_HOST = "d11a0000-0000-4000-8000-0000000000b2"
OTHER_HOST = "d11a0000-0000-4000-8000-0000000000c3"
# A value that is not a UUID reads as none: a computer whose firmware gives none.
NO_HOST = "none"
WRONG_CONTROLLER = "robot_counters_wrong_controller"
CONTROLLER_REPLACED = "controller_replaced"
# A port no broker listens on: a controller started with it runs off the fleet.
OFFLINE_BROKER_PORT = "9"
# How long a controller off the fleet runs before it stops: its stop commits a row.
OFFLINE_RUN_S = 5
# What the robot logs once a start's brake release test has engaged the brake again.
BRAKE_TESTED = "brake release test passed"


def say(text: str) -> None:
    print(f"{time.strftime('%H:%M:%S')} {text}", flush=True)


def robot_env(base: dict[str, str], data: Path, host_id: str | None,
              offline: bool = False) -> dict[str, str]:
    """The environment CONDUIT-01 runs in on the stack: its id, the broker, its data
    folder and, when `host_id` is given, the hardware value it announces in place
    of the one it reads (none given = what this PC's firmware gives). `offline`
    points it at a port no broker listens on: it counts and commits, and the fleet
    hears none of it."""
    env = {k: v for k, v in base.items() if not k.startswith("PROBE_TLS_") and k != "PROBE_HOST_ID"}
    env.update({
        "ROBOT_ID": C1_ID,
        "CONDUIT_BROKER_HOST": "127.0.0.1",
        "CONDUIT_BROKER_PORT": "1883",
        "ROBOT_DATA_DIR": str(data),
        "ROBOT_PEER_ADDR": "127.0.0.1:0",
        "RUST_LOG": "info",
    })
    if host_id is not None:
        env["PROBE_HOST_ID"] = host_id
    if offline:
        env["CONDUIT_BROKER_PORT"] = OFFLINE_BROKER_PORT
    return env


def suspend(pid: int, resume: bool = False) -> None:
    """Stops the process `pid` where it stands, or lets it go on: it answers
    nothing meanwhile, as a controller that hangs."""
    if os.name != "nt":
        os.kill(pid, signal.SIGCONT if resume else signal.SIGSTOP)
        return
    import ctypes
    process_suspend_resume = 0x0800
    kernel32, ntdll = ctypes.windll.kernel32, ctypes.windll.ntdll
    handle = kernel32.OpenProcess(process_suspend_resume, False, pid)
    if not handle:
        sys.exit(f"FAIL: cannot open process {pid} to suspend it")
    try:
        status = (ntdll.NtResumeProcess if resume else ntdll.NtSuspendProcess)(handle)
    finally:
        kernel32.CloseHandle(handle)
    if status != 0:
        sys.exit(f"FAIL: suspending process {pid} answered {status:#x}")


class Robot:
    """CONDUIT-01 as a robot server of its own on the stack's broker."""

    def __init__(self, data: Path, server: Path = ROBOT_SERVER, logs: Path = SCRATCH,
                 host_id: str | None = None, offline: bool = False):
        self.data, self.server, self.logs, self.host_id = data, server, logs, host_id
        self.offline = offline
        self.process: subprocess.Popen | None = None
        self.boots = 0

    def start(self, fresh: bool = False) -> None:
        if not self.server.exists():
            sys.exit(f"FAIL: no {self.server}: build it first (see the drill's notes)")
        if fresh:
            shutil.rmtree(self.data, ignore_errors=True)
        self.data.mkdir(parents=True, exist_ok=True)
        env = robot_env(dict(os.environ), self.data, self.host_id, self.offline)
        self.boots += 1
        self.logs.mkdir(parents=True, exist_ok=True)
        log = open(self.logs / f"robot-boot-{self.boots}.log", "w", encoding="utf-8")
        # Its own process group on Windows, so a CTRL_BREAK reaches it alone.
        flags = subprocess.CREATE_NEW_PROCESS_GROUP if os.name == "nt" else 0
        self.process = subprocess.Popen([str(self.server), str(MODEL)], env=env, stdout=log,
                                        stderr=subprocess.STDOUT, creationflags=flags)
        say(f"robot started, boot {self.boots} (pid {self.process.pid}) on {self.data}")

    def on_link(self) -> None:
        """Has it running and on the fleet's link, started if it is not."""
        if self.process is None or self.process.poll() is not None:
            self.start()
            time.sleep(CONNECTED_S)

    def brake_tested(self, within: float = CONNECTED_S) -> bool:
        """Waits until this start's brake release test has passed, as its log says.

        The test engages the brake a moment after the link comes up; a robot stopped
        before then counts no engagement for that start."""
        log = self.logs / f"robot-boot-{self.boots}.log"
        deadline = time.monotonic() + within
        while True:
            if log.exists() and BRAKE_TESTED in log.read_text(encoding="utf-8", errors="replace"):
                return True
            if time.monotonic() > deadline:
                return False
            time.sleep(0.2)

    def stop(self) -> None:
        """Stops it as an operator would: it commits and reports once more."""
        if self.process is None or self.process.poll() is not None:
            return
        self.process.send_signal(signal.CTRL_BREAK_EVENT if os.name == "nt" else signal.SIGTERM)
        try:
            self.process.wait(STOPPED_WITHIN_S)
            say("robot stopped")
        except subprocess.TimeoutExpired:
            self.kill()
            say(f"robot did not stop within {STOPPED_WITHIN_S} s: killed")

    def kill(self) -> None:
        """Kills it as a power cut would: nothing more is committed."""
        if self.process is not None and self.process.poll() is None:
            self.process.kill()
            self.process.wait()

    def pause(self) -> None:
        """Holds it where it stands: its link stays up, and it answers nothing."""
        if self.process is not None and self.process.poll() is None:
            suspend(self.process.pid)


def sql(db: tuple[str, str], query: str) -> list[list[str]]:
    out = subprocess.run(
        ["docker", "exec", db[0], "psql", "-U", "probe", "-d", db[1], "-tAF|", "-c", query],
        capture_output=True, text=True, encoding="utf-8", errors="replace", check=True)
    return [line.split("|") for line in out.stdout.splitlines() if line.strip()]


class Credential:
    """A user's bearer token, taken again when the Solution refuses it."""

    def __init__(self, user: str):
        self.user = user
        self.token = take_token(user)

    def renew(self) -> None:
        self.token = take_token(self.user)


def send(method: str, path: str, token: str | None = None, body: dict | None = None) -> tuple[int, object]:
    """The Solution's status and answer, an error's included."""
    data = None if body is None else json.dumps(body).encode()
    request = urllib.request.Request(f"{SOLUTION}{path}", data=data, method=method)
    request.add_header("content-type", "application/json")
    if token:
        request.add_header("authorization", f"Bearer {token}")
    try:
        with urllib.request.urlopen(request, timeout=WRITE_ANSWERED_WITHIN_S) as response:
            return response.status, json.loads(response.read() or b"{}")
    except urllib.error.HTTPError as e:
        text = e.read().decode("utf-8", errors="replace")
        try:
            return e.code, json.loads(text)
        except json.JSONDecodeError:
            return e.code, text


def take_token(user: str) -> str:
    status, answer = send("POST", "/auth/login", body={"username": user, "password": user})
    if status != 200:
        sys.exit(f"FAIL: {user} cannot log in to the Solution: {status} {answer}")
    return answer["access_token"]


def login(user: str) -> Credential:
    return Credential(user)


def call(method: str, path: str, credential: Credential | None = None,
         body: dict | None = None) -> tuple[int, object]:
    """The Solution's status and answer; a token it refuses (it expires within a long run)
    is taken again once and the call sent once more."""
    status, answer = send(method, path, credential and credential.token, body)
    if status != 401 or credential is None:
        return status, answer
    credential.renew()
    status, answer = send(method, path, credential.token, body)
    if status == 401:
        sys.exit(f"FAIL: the Solution refuses {credential.user}'s token taken again: "
                 f"{method} {path}: {answer}")
    return status, answer


def instance_in(page: object, serial: str) -> str | None:
    """The id of the robot instance `serial` names in a page of robot instances."""
    items = page.get("items") if isinstance(page, dict) else None
    return next((r["id"] for r in items or [] if r.get("serial_number") == serial), None)


def instance_id(token: Credential, serial: str) -> str:
    query = urllib.parse.urlencode({"page": 0, "page_size": 100, "filter[serial_number]": serial})
    status, answer = call("GET", f"/robot-instances?{query}", token)
    found = instance_in(answer, serial) if status == 200 else None
    if found is None:
        sys.exit(f"FAIL: the Solution has no robot instance {serial}: {status} {answer}")
    return found


def view(token: Credential) -> dict:
    status, answer = call("GET", f"/robot-instances/{C1_ID}/counters", token)
    if status != 200:
        sys.exit(f"FAIL: the Solution's counters of {C1_ID}: {status} {answer}")
    return answer


def view_seq(v: dict) -> int | None:
    reported = v.get("reported")
    return reported.get("seq") if isinstance(reported, dict) else None


def settled_at(seq: int):
    """Whether the Solution's copy holds row `seq` and has settled the chain below
    it: not unverified, the state of rows before it not yet received.

    The Solution fills such a gap from the robot in its next round, a minute at
    most; a copy read in between would judge the chain before it is, and a scene
    that swaps the controller first leaves a gap no robot can fill any more."""
    return lambda v: view_seq(v) == seq and v.get("chain") != UNVERIFIED


def wait_view(token: Credential, holds, within: float = TAKEN_IN_S) -> dict:
    """The Solution's copy once `holds` it, or as it stands when `within` runs out."""
    deadline = time.monotonic() + within
    while True:
        v = view(token)
        if holds(v) or time.monotonic() > deadline:
            return v
        time.sleep(3)


def store(data: Path) -> dict:
    return counters_store.summary(counters_store.read(str(data / "robot.sqlite")), C1_ID)


def head_values(s: dict) -> dict[str, float]:
    return (s.get("head") or {}).get("robot", {})


def view_values(v: dict) -> dict[str, float]:
    return {c["item"]: c["value"] for c in v.get("robot", [])}


def audits(request_id: str) -> int:
    rows = sql(SOLUTION_DB, "SELECT count(*) FROM audit_log "
                            f"WHERE detail ->> 'request_id' = '{request_id}'")
    return int(rows[0][0])


def keep(run: str, name: str, what: object) -> None:
    folder = SCRATCH / run
    folder.mkdir(parents=True, exist_ok=True)
    (folder / f"{name}.json").write_text(json.dumps(what, indent=2, default=str), encoding="utf-8")


# --- verdicts: plain values in, what failed out ------------------------------


def judge_chain(s: dict, v: dict | None, expect_chain: str = VERIFIED) -> list[str]:
    """The store's chain checks, and the Solution holds its head as `expect_chain`."""
    failed = [f"the robot's chain: {p}" for p in s.get("problems", [])]
    if v is not None:
        if v.get("chain") != expect_chain:
            failed.append(f"the Solution reads the chain {v.get('chain')} "
                          f"({v.get('mismatch_reason')}), not {expect_chain}")
        head = (s.get("head") or {}).get("seq")
        if expect_chain == VERIFIED and view_seq(v) != head:
            failed.append(f"the Solution holds row {view_seq(v)}, the robot row {head}")
    return failed


def judge_counted_on(before: dict[str, float], after: dict[str, float], starts: int) -> list[str]:
    """`after` counts on from `before` across `starts` starts of the drive server
    in the same host boot: no counter went down."""
    failed = []
    if after.get("server_starts", 0) != before.get("server_starts", 0) + starts:
        failed.append(f"server starts {before.get('server_starts')} -> {after.get('server_starts')}, "
                      f"not {starts} more")
    if after.get("os_boots") != before.get("os_boots"):
        failed.append(f"host boots {before.get('os_boots')} -> {after.get('os_boots')} without a reboot")
    failed += [f"{item} went down: {value} -> {after.get(item, 0)}"
               for item, value in before.items() if after.get(item, 0) < value]
    return failed


def judge_rebooted(before: dict[str, float], after: dict[str, float]) -> list[str]:
    """`after` counts on from `before` across one host reboot: one more boot and
    start, time on that went on rather than starting again."""
    failed = []
    if after.get("os_boots") != before.get("os_boots", 0) + 1:
        failed.append(f"host boots {before.get('os_boots')} -> {after.get('os_boots')}, not one more")
    if after.get("server_starts") != before.get("server_starts", 0) + 1:
        failed.append(f"server starts {before.get('server_starts')} -> {after.get('server_starts')}, "
                      "not one more")
    if after.get("pc_on_boot_base_s", 0) < before.get("pc_on_s", 0):
        failed.append(f"this boot's time-on base {after.get('pc_on_boot_base_s')} is below the "
                      f"time on before the reboot {before.get('pc_on_s')}")
    failed += [f"{item} went down: {value} -> {after.get(item, 0)}"
               for item, value in before.items() if after.get(item, 0) < value]
    return failed


def judge_refused(status: int, answer: object, what: str) -> list[str]:
    """A write refused with a reason, not done and not left unanswered."""
    if status == 200:
        return [f"{what} was carried out: {answer}"]
    if status not in (409, 422) or not str(answer).strip():
        return [f"{what} answered {status} {answer}, not a refusal with its reason"]
    return []


def judge_part_kept(store_: dict, part: str, serial: str) -> list[str]:
    """`part` of `serial` is the one fitted in the robot's store and the part it
    replaced is still there, retired."""
    failed = []
    fitted = [p for p in store_.get("parts", []) if p["name"] == part]
    if not any(p["serial"] == serial and p["retired_seq"] is None for p in fitted):
        failed.append(f"no {part} of serial {serial} fitted in the robot's store: {fitted}")
    if not any(p["retired_seq"] is not None for p in fitted):
        failed.append(f"no {part} retired in the robot's store: {fitted}")
    return failed


def judge_replaced(status: int, store_after: dict, part: str, serial: str, counted_before: float,
                   next_head: dict, audit_rows: int, starts: int) -> list[str]:
    """A part replacement: done, the old part retired and the new one fitted in the
    robot's store, the new one counted from zero, audited once.

    `next_head` is the row the robot committed as it stopped after `starts` starts
    since the replacement. The drill's robot releases its brakes and engages them
    again once in each start and drives nothing, so the new brake counts exactly
    `starts`, whatever the old one had counted (`counted_before`, kept for the
    message). The row its link commits as it comes up is no measure: it lands
    before that start's release test.
    """
    failed = [] if status == 200 else [f"the replacement answered {status}"]
    failed += judge_part_kept(store_after, part, serial)
    reported = (next_head.get("parts") or {}).get(part, {})
    if reported.get("serial") != serial:
        failed.append(f"the next report names {part} {reported.get('serial')}, not {serial}")
    counted = sum(reported.get("values", {}).values())
    if counted != starts:
        failed.append(f"the new {part} counts {counted} as the robot stopped, not one for each of "
                      f"its {starts} start(s) since it was fitted (the old one had {counted_before})")
    if audit_rows != 1:
        failed.append(f"{audit_rows} audit rows for the replacement, not 1")
    return failed


def judge_versions(status: int, before: dict, older: dict, older_view: dict, older_stopped: dict,
                   after: dict, after_view: dict, counted_before: float, audit_rows: int) -> list[str]:
    """The oldest build released on the same data folder, then this one again: the
    older build carries out a part replacement, the counts go on across both
    builds (each started twice), and the Solution holds each one's newest row.
    This build again still has the part the older build fitted, the one it
    replaced still retired, and the part's count gone up with its starts.

    The older build was started once after the replacement and then stopped
    (`older_stopped`); this build was started twice.
    """
    failed = [f"the older build: {f}" for f in
              judge_replaced(status, older_stopped, "brake", "OLD-BUILD", counted_before,
                             older_stopped.get("head") or {}, audit_rows, 1)]
    failed += [f"the older build: {f}" for f in
               judge_counted_on(head_values(before), head_values(older), 2) + judge_chain(older, older_view)]
    failed += [f"this build again: {f}" for f in
               judge_counted_on(head_values(older), head_values(after), 2) + judge_chain(after, after_view)]
    failed += [f"this build again: {f}" for f in judge_part_kept(after, "brake", "OLD-BUILD")]
    kept = (after.get("head") or {}).get("parts", {}).get("brake") or {}
    if kept.get("serial") != "OLD-BUILD":
        failed.append(f"this build again: its newest row names brake {kept.get('serial')}, not OLD-BUILD")
    engaged_before = sum(((older_stopped.get("head") or {}).get("parts", {}).get("brake") or {})
                         .get("values", {}).values())
    engaged = sum(kept.get("values", {}).values())
    if engaged <= engaged_before:
        failed.append(f"this build again: the brake's engagements {engaged_before} -> {engaged}, "
                      "not counted on with its starts")
    return failed


def judge_baseline(status: int, denied_status: int, store_after: dict, audit_rows: int) -> list[str]:
    failed = [] if status == 200 else [f"the baseline answered {status}"]
    if denied_status != 403:
        failed.append(f"a baseline asked by an administrator answered {denied_status}, not 403")
    if (store_after.get("head") or {}).get("kind") != "baseline":
        failed.append(f"the robot's newest row is {(store_after.get('head') or {}).get('kind')}, "
                      "not the baseline")
    if store_after.get("baseline_values", 0) == 0:
        failed.append("the robot's store keeps no baseline values")
    if audit_rows != 1:
        failed.append(f"{audit_rows} audit rows for the baseline, not 1")
    return failed


def judge_retried(again: tuple[int, object], rows_before: int, rows_after: int, audits_before: int,
                  audits_after: int, others: list[tuple[int, object]]) -> list[str]:
    """The same write sent again is answered as done and writes nothing; the id
    sent with another write is refused."""
    failed = [] if again[0] == 200 else [f"the same write sent again answered {again}"]
    if rows_after != rows_before:
        failed.append(f"the robot's chain went from {rows_before} to {rows_after} rows")
    if audits_after != audits_before:
        failed.append(f"audit rows went from {audits_before} to {audits_after}")
    for i, other in enumerate(others):
        failed += judge_refused(*other, f"another write under the same id ({i})")
    return failed


def judge_restored(waiting: dict, status: int, store_after: dict, copy: dict, fresh_rows: int,
                   own: dict[str, float], restored_view: dict, again: tuple[int, object],
                   audit_rows: int, ran_s: float = 0.0) -> list[str]:
    """A replaced controller restored: the Solution saw it waiting, the restored row
    goes on from the copy with the copy added to what the new controller counted,
    its own reports set aside, the Solution verified it, and a second is refused.

    The robot adds the copy to what it has committed when the restore comes, which
    is past its row `own` by up to the `ran_s` it ran since: a time counter lands
    within that, every other counter exactly.
    """
    failed = []
    if not (waiting.get("chain") == MISMATCH and waiting.get("mismatch_reason") == "chain_restarted"
            and waiting.get("restorable")):
        failed.append("before the restore the Solution did not read the robot as restorable: "
                      f"{waiting.get('chain')} {waiting.get('mismatch_reason')} {waiting.get('restorable')}")
    if status != 200:
        failed.append(f"the restore answered {status}")
    head = store_after.get("head") or {}
    if head.get("kind") != "restored" or head.get("seq") != copy["seq"] + 1:
        failed.append(f"the robot's newest row is {head.get('kind')} {head.get('seq')}, "
                      f"not restored {copy['seq'] + 1}")
    if len(store_after.get("set_aside", [])) != fresh_rows:
        failed.append(f"{len(store_after.get('set_aside', []))} reports set aside, not the "
                      f"{fresh_rows} the new controller made")
    values = head.get("robot", {})
    for item, value in copy["robot"].items():
        if item == "pc_on_boot_base_s":
            expect = own.get(item, 0) + copy["robot"].get("pc_on_s", 0)
        else:
            expect = own.get(item, 0) + value
        slack = 1e-6 * max(1.0, abs(expect))
        moves = ran_s if item.endswith("_s") and item != "pc_on_boot_base_s" else 0.0
        if not expect - slack <= values.get(item, 0) <= expect + moves + slack:
            within = f"within {moves:.1f} s of {expect}" if moves else str(expect)
            failed.append(f"{item} restored as {values.get(item)}, not {within}")
    if restored_view.get("chain") != VERIFIED or restored_view.get("restorable"):
        failed.append(f"after the restore the Solution reads {restored_view.get('chain')} "
                      f"restorable {restored_view.get('restorable')}")
    failed += judge_refused(*again, "a second restore")
    if audit_rows != 1:
        failed.append(f"{audit_rows} audit rows for the restore, not 1")
    return failed


def judge_answer_lost(waiting: dict, status: int, answer: object) -> list[str]:
    """The scene's start: the Solution read the new controller as waiting for a
    restore, and the restore asked of it while it hung got no answer."""
    failed = []
    if not waiting.get("restorable"):
        failed.append("the Solution did not read the new controller as waiting for a restore: "
                      f"{waiting.get('chain')} {waiting.get('mismatch_reason')}")
    if status == 200:
        failed.append(f"the restore asked of the hung controller was answered: {answer}")
    return failed


def judge_wrong_controller(retry: tuple[int, object], before: dict, after: dict,
                           request_id: str) -> list[str]:
    """A restore sent again to a controller it is not meant for: refused as for
    another controller, and the controller's store holds no command of it and no
    restored row, set no report aside, has no chain problem and no counter that
    went down or started again."""
    status, answer = retry
    code = answer.get("reason_code") if isinstance(answer, dict) else None
    failed = [] if (status, code) == (409, WRONG_CONTROLLER) else \
        [f"the restore sent again answered {status} {answer}, not {WRONG_CONTROLLER}"]
    if any(c["request_id"] == request_id for c in after.get("commands", [])):
        failed.append(f"the controller carried request {request_id} out")
    restored = [r["seq"] for r in after.get("chain", []) if r["kind"] == "restored"]
    if restored != [r["seq"] for r in before.get("chain", []) if r["kind"] == "restored"]:
        failed.append(f"the controller's chain took restored rows {restored}")
    if after.get("set_aside", []) != before.get("set_aside", []):
        failed.append("the controller set reports aside")
    failed += [f"the controller's chain: {p}" for p in after.get("problems", [])]
    # No start between the two reads: its own commits only add time and the like.
    failed += [f"the controller's counters: {f}"
               for f in judge_counted_on(head_values(before), head_values(after), 0)]
    return failed


def judge_controller_identity(y_head: dict | None, name: str | None = None, z_head: dict | None = None,
                              host_given: str | None = None) -> list[str]:
    """The identity a controller of the controllers run writes into its rows. Y's
    own head is read on its own (no `name`): a chain of its own and the host value
    it was given. Another controller's head: an empty one starts a chain of its
    own, a copy of Y's disk goes on in Y's chain; its host value is the one it was
    given, or empty when `host_given` is NO_HOST (the value reads as none)."""
    y_head = y_head or {}
    if name is None:
        failed = [] if y_head.get("chain_id") else ["controller y wrote no chain identity"]
        if y_head.get("host_id") != Y_HOST:
            failed.append(f"controller y wrote host {y_head.get('host_id')!r}, not {Y_HOST}")
        return failed
    if z_head is None:
        return ["the controller wrote no row"]
    failed = []
    chain_id = z_head.get("chain_id")
    if not chain_id:
        failed.append("the controller wrote no chain identity")
    elif (name == "empty") == (chain_id == y_head.get("chain_id")):
        failed.append(f"the controller is of chain {chain_id!r}, controller y's is "
                      f"{y_head.get('chain_id')!r}: expected {'another' if name == 'empty' else 'the same'}")
    expect = "" if host_given == NO_HOST else host_given
    if z_head.get("host_id") != expect:
        failed.append(f"the controller wrote host {z_head.get('host_id')!r}, not {expect!r}")
    return failed


def judge_untaken(made: dict, waiting: dict, before: int, held: list[int],
                  held_before_swap: list[int] = ()) -> list[str]:
    """A controller replaced right after rows the Solution had not taken: the
    controller that made them answers nothing any more, so the fleet's copy is
    where they come from. The Solution, waiting for a restore, holds the replaced
    controller's last row and every row it made past `before`; `held` are those
    of them it holds. A fleet that kept only the newest row would give the last
    one alone, so the scene needs at least two new rows, and at least two of them
    that the Solution did not hold yet when the controller was replaced
    (`held_before_swap`): a round that took rows first leaves the fleet's copy
    unproved. A scene short of that is inconclusive, which fails the drill."""
    failed = [] if waiting.get("restorable") else \
        [f"the Solution reads the new controller as not waiting for a restore: {waiting.get('chain')}"]
    made_rows = list(range(before + 1, head_seq(made) + 1))
    if len(made_rows) < 2:
        failed.append(f"the replaced controller made {len(made_rows)} new row(s), fewer than 2: a fleet "
                      "that kept only the newest row would pass")
    else:
        untaken = [seq for seq in made_rows if seq not in held_before_swap]
        if len(untaken) < 2:
            failed.append(f"inconclusive: the Solution already held rows {sorted(set(made_rows) - set(untaken))} "
                          f"of the replaced controller's {made_rows} when it was replaced, leaving "
                          f"{len(untaken)} only the fleet could give: run the scene again")
    if view_seq(waiting) != head_seq(made):
        failed.append(f"the Solution holds row {view_seq(waiting)}, the replaced controller's last is "
                      f"{head_seq(made)}: rows it had not taken were lost with the controller")
    lost = [seq for seq in range(before + 1, head_seq(made) + 1) if seq not in held]
    if lost:
        failed.append(f"rows {lost} the replaced controller made are not in the Solution")
    return failed


def judge_unfillable(waiting: dict, past_gap: int, status: int, after: dict, missing: list[int],
                     held: list[int], late: list[int] = ()) -> list[str]:
    """Rows only the replaced controller's disk ever held, below the row a restore
    went on from: the restore is carried out, and the Solution reads the chain
    unverified because the controller that could give them is gone, not as whole
    and not with no reason. `missing` are the rows made off the fleet, `held`
    those of them the Solution holds, and `past_gap` the row the controller made
    on the link past them, the one the restore is to go on from.

    The Solution must also hold the restored row, `past_gap + 1`: the same reason
    reads of a gap above the chain's head, which says nothing of the restore.
    `late` are the rows of the replaced chain's span that reached the Solution
    after the restore was asked: the new controller can give none of them, so any
    is a gap filled from the wrong controller, as the Solution asking it again."""
    failed = [] if waiting.get("restorable") else \
        [f"the Solution reads the new controller as not waiting for a restore: {waiting.get('chain')}"]
    if view_seq(waiting) != past_gap:
        failed.append(f"the Solution holds row {view_seq(waiting)}, not row {past_gap} past the rows "
                      "made off the fleet: the restore leaves no gap below it")
    if status != 200:
        failed.append(f"the restore answered {status}")
    if not missing:
        failed.append("no row was made off the fleet: the scene made no gap")
    if held:
        failed.append(f"rows made off the fleet reached the Solution: {held}")
    if (after.get("chain"), after.get("unverified_reason")) != (UNVERIFIED, CONTROLLER_REPLACED):
        failed.append(f"after the restore the Solution reads {after.get('chain')} "
                      f"({after.get('unverified_reason')}), not {UNVERIFIED} ({CONTROLLER_REPLACED})")
    if after.get("restorable"):
        failed.append("after the restore the Solution reads the robot as restorable again")
    seq = view_seq(after)
    kind = (after.get("reported") or {}).get("kind")
    if seq is None or seq < past_gap + 1 or kind != "restored":
        failed.append(f"after the restore the Solution holds row {seq} ({kind}), not the restored "
                      f"row {past_gap + 1}")
    if late:
        failed.append(f"after the restore the Solution took rows {list(late)} below the restored row: "
                      "it asked a controller for the gap again")
    return failed


def judge_relayed(held_seq: int, in_ledger: list[int], taken: list[int]) -> list[str]:
    """The new fleet relayed a new row of the robot. `held_seq` is the robot's last
    row before the old fleet was killed, `in_ledger` the rows past it seen in the
    fleet's own table and `taken` those the Solution took through the fleet.

    The Solution stamps a row it fills from the robot itself as received now, so
    what it holds cannot tell the fleet's relay from its own gap fill: only a row
    seen in the fleet's table proves the relay, and the Solution must then take
    it. Rows at or below `held_seq` are the old fleet's."""
    new_ledger = [seq for seq in in_ledger if seq > held_seq]
    new_taken = [seq for seq in taken if seq > held_seq]
    if new_ledger and new_taken:
        return []
    if new_ledger:
        return [f"the new fleet held row(s) {new_ledger} but the Solution took none past row {held_seq}"]
    if new_taken:
        return [f"inconclusive: the Solution holds row(s) {new_taken} past row {held_seq} but the new "
                "fleet's table never showed one: a relay and the Solution's own fill from the robot "
                "look alike, run the scene again"]
    return [f"the new fleet relayed no row of the robot's past row {held_seq} after it connected"]


def judge_unsettled(record: list[list[str]]) -> list[str]:
    """The request's record after controllers it was not meant for refused it: still
    sent, a refusal seen. Only its target settles it."""
    if record != [["sent", "t"]]:
        return [f"the Solution's record of the request is {record}, not sent with a "
                "wrong controller seen"]
    return []


def judge_clone_refused(v: dict, restore: tuple[int, object], rows_before: int, rows_after: int) -> list[str]:
    """A cloned disk: the Solution reads the chain forked, not restorable, and the
    robot refuses a restore onto it, writing nothing."""
    failed = []
    if v.get("chain") != MISMATCH or v.get("restorable"):
        failed.append(f"the Solution reads the clone's chain {v.get('chain')} "
                      f"({v.get('mismatch_reason')}) restorable {v.get('restorable')}")
    failed += judge_refused(*restore, "a restore onto the clone")
    if rows_after != rows_before:
        failed.append(f"the clone's chain went from {rows_before} to {rows_after} rows")
    return failed


# --- scenes ------------------------------------------------------------------


def head_seq(s: dict) -> int:
    return (s.get("head") or {}).get("seq") or 0


def past_row(read, seq: int, within: float, pause: float = 0.5) -> dict:
    """What `read` returns once its newest row is past row `seq`, or as it stands
    when `within` runs out."""
    deadline = time.monotonic() + within
    while True:
        s = read()
        if head_seq(s) > seq or time.monotonic() > deadline:
            return s
        time.sleep(pause)


def started(robot: Robot) -> dict:
    """Starts the stopped robot and returns its store once it holds the row its
    link coming up commits.

    That row lands a moment after the start; a store read at once still ends on
    the stop's row, while the Solution soon holds the newer one.
    """
    stopped_on = head_seq(store(robot.data))
    robot.start()
    s = past_row(lambda: store(robot.data), stopped_on, CONNECTED_S)
    if head_seq(s) <= stopped_on:
        say(f"the robot committed no row past {stopped_on} within {CONNECTED_S} s of its start")
    return s


def reported_now(robot: Robot, token: Credential, run: str, name: str) -> tuple[dict, dict]:
    """Has the robot report what it committed (stopped, then started so its link
    comes up again) and waits until the Solution holds the robot's newest row and
    has filled any gap below it; the store and the Solution's copy then, kept
    under `name`."""
    robot.stop()
    s = started(robot)
    v = wait_view(token, settled_at(head_seq(s)))
    keep(run, f"{name}-store", s)
    keep(run, f"{name}-solution", v)
    return s, v


def run_restart(robot: Robot, token: Credential) -> list[str]:
    robot.start()
    time.sleep(COMMITTED_S)
    robot.kill()
    before = store(robot.data)
    keep("restart", "killed-store", before)
    say(f"killed after a commit: row {(before.get('head') or {}).get('seq')}")
    robot.start()
    time.sleep(COMMITTED_S)
    after, v = reported_now(robot, token, "restart", "after")
    # The chain holds reports only yet: the clone scene starts a disk cloned now.
    robot.stop()
    shutil.rmtree(SNAPSHOT, ignore_errors=True)
    shutil.copytree(robot.data, SNAPSHOT)
    # Started twice after the kill: once after it, once to report.
    return judge_counted_on(head_values(before), head_values(after), 2) + judge_chain(after, v)


def run_versions(robot: Robot, token: Credential, old_server: Path, admin: Credential) -> list[str]:
    robot.stop()
    before = store(robot.data)
    counted = sum((before.get("head") or {}).get("parts", {}).get("brake", {}).get("values", {}).values())
    old = Robot(robot.data, old_server, SCRATCH / "versions")
    old.start()
    time.sleep(COMMITTED_S)
    request_id = str(uuid4())
    status, answer = call("POST", f"/robot-instances/{C1_ID}/counters/part-replacements", admin,
                          {"part": "brake", "serial": "OLD-BUILD", "request_id": request_id})
    keep("versions", "older-build-replacement", {"status": status, "answer": answer,
                                                 "request_id": request_id})
    say(f"a replacement asked of the older build answered {status}")
    # Its next start's release test engages the new brake: the stop commits it.
    older, older_view = reported_now(old, token, "versions", "older")
    tested = old.brake_tested()
    old.stop()
    older_stopped = store(robot.data)
    keep("versions", "older-stopped-store", older_stopped)
    robot.start()
    time.sleep(COMMITTED_S)
    after, after_view = reported_now(robot, token, "versions", "after")
    failed = [] if tested else [f"the older build: no brake release test passed within {CONNECTED_S} s"]
    return failed + judge_versions(status, before, older, older_view, older_stopped, after,
                                   after_view, counted, audits(request_id))


def run_promotion(robot: Robot, token: Credential, sw_instance_id: str | None) -> list[str]:
    robot.stop()
    held = store(robot.data)
    held_seq = head_seq(held)
    # The old fleet is dead from here: nothing it relays lands in the emptied
    # table, and every row `since` marks is the new fleet's.
    kill_fleet()
    sql(LEDGER_DB, f"DELETE FROM ledger.robot_counter_rows WHERE robot_id = '{C1_ID}'")
    since = sql(LEDGER_DB, "SELECT now()")[0][0]
    start_fleet(sw_instance_id)
    robot.start()
    # The fleet deletes a row once the Solution has taken it, so its table is read
    # from the robot's start on, before the Solution's minute round can empty it.
    in_ledger = wait_ledger_row(held_seq)
    taken = wait_relayed(since, held_seq)
    keep("promotion", "relayed", {"held_seq": held_seq, "in_ledger": in_ledger, "taken": taken})
    after, v = reported_now(robot, token, "promotion", "after")
    failed = judge_relayed(held_seq, in_ledger, taken)
    return failed + judge_counted_on(head_values(held), head_values(after), 2) + judge_chain(after, v)


def solution_seqs(low: int, high: int, received_after: str | None = None) -> list[int]:
    """The numbers of the robot's rows between `low` and `high` the Solution holds,
    those it took in after `received_after` when that is given."""
    since = f"AND received_at > '{received_after}' " if received_after else ""
    return [int(r[0]) for r in sql(SOLUTION_DB, "SELECT DISTINCT seq FROM robot_counter_rows "
                                                f"WHERE robot_instance_id = '{C1_ID}' {since}"
                                                f"AND seq BETWEEN {low} AND {high} ORDER BY seq")]


def run_move(robot: Robot, token: Credential) -> list[str]:
    robot.stop()
    sql(SOLUTION_DB, f"DELETE FROM robot_counter_rows WHERE robot_instance_id = '{C1_ID}'")
    sql(SOLUTION_DB, f"DELETE FROM robot_counters WHERE robot_instance_id = '{C1_ID}'")
    s = started(robot)
    v = wait_view(token, lambda v: v.get("chain") == VERIFIED and view_seq(v) == head_seq(s))
    keep("move", "store", s)
    keep("move", "solution", v)
    held = int(sql(SOLUTION_DB, "SELECT count(DISTINCT seq) FROM robot_counter_rows "
                                f"WHERE robot_instance_id = '{C1_ID}'")[0][0])
    failed = [] if held == len(s["chain"]) else \
        [f"the Solution holds {held} rows of the robot's {len(s['chain'])}: the gap was not filled"]
    return failed + judge_chain(s, v)


def run_replace(robot: Robot, token: Credential, admin: Credential) -> list[str]:
    robot.on_link()
    before = store(robot.data)
    counted = sum((before.get("head") or {}).get("parts", {}).get("brake", {}).get("values", {}).values())
    request_id = str(uuid4())
    status, answer = call("POST", f"/robot-instances/{C1_ID}/counters/part-replacements", admin,
                          {"part": "brake", "serial": "BRAKE-2", "request_id": request_id})
    keep("replace", "answer", {"status": status, "answer": answer, "request_id": request_id})
    # The next start's release test engages the new brake: the stop commits it.
    after, v = reported_now(robot, token, "replace", "after")
    (SCRATCH / "replace" / "request_id").write_text(request_id, encoding="utf-8")
    tested = robot.brake_tested()
    robot.stop()
    stopped = store(robot.data)
    keep("replace", "stopped-store", stopped)
    failed = [] if tested else [f"no brake release test passed within {CONNECTED_S} s"]
    # One start since the replacement: the one reported_now made.
    return failed + judge_replaced(status, stopped, "brake", "BRAKE-2", counted,
                                   stopped.get("head") or {}, audits(request_id), 1) + judge_chain(after, v)


def run_baseline(robot: Robot, token: Credential, admin: Credential, developer: Credential) -> list[str]:
    robot.on_link()
    denied, _ = call("POST", f"/robot-instances/{C1_ID}/counters/baseline", admin, {})
    request_id = str(uuid4())
    status, answer = call("POST", f"/robot-instances/{C1_ID}/counters/baseline", developer,
                          {"request_id": request_id})
    keep("baseline", "answer", {"status": status, "answer": answer, "denied": denied})
    s = store(robot.data)
    keep("baseline", "store", s)
    # The baseline's row comes in with the answer, before the rows the start
    # committed: the next round fills them, and the restore after this asks for
    # a chain that holds every row.
    v = wait_view(token, settled_at(head_seq(s)))
    return judge_baseline(status, denied, s, audits(request_id)) + judge_chain(s, v)


def run_retry(robot: Robot, token: Credential, admin: Credential, developer: Credential) -> list[str]:
    robot.on_link()
    request_id = (SCRATCH / "replace" / "request_id").read_text(encoding="utf-8").strip()
    rows_before = len(store(robot.data)["chain"])
    audits_before = audits(request_id)
    path = f"/robot-instances/{C1_ID}/counters"
    again = call("POST", f"{path}/part-replacements", admin,
                 {"part": "brake", "serial": "BRAKE-2", "request_id": request_id})
    others = [
        call("POST", f"{path}/part-replacements", admin,
             {"part": "brake", "serial": "BRAKE-3", "request_id": request_id}),
        call("POST", f"{path}/baseline", developer, {"request_id": request_id}),
    ]
    keep("retry", "answers", {"again": again, "others": others})
    s = store(robot.data)
    return judge_retried(again, rows_before, len(s["chain"]), audits_before, audits(request_id), others)


def run_unfillable(robot: Robot, token: Credential, admin: Credential) -> list[str]:
    """D12: the controller counts on off the fleet, comes on the link once and goes
    at once, and another controller replaces it and is restored onto: the rows it
    made off the fleet are on no disk the Solution can ask, so it reads the chain
    unverified, the gap left by a replaced controller."""
    robot.stop()
    on_fleet = head_seq(store(robot.data))
    off = Robot(robot.data, robot.server, SCRATCH / "unfillable" / "off-fleet", offline=True)
    for _ in range(2):
        off.start()
        time.sleep(OFFLINE_RUN_S)
        off.stop()
    off_fleet = head_seq(store(robot.data))
    # Its row on the link is past those: the Solution takes it, and the gap below
    # it can be asked of no one once the controller is gone.
    last = Robot(robot.data, robot.server, SCRATCH / "unfillable" / "on-link")
    gone = started(last)
    past_gap = head_seq(gone)
    # Gone once its row is on the fleet, before a round can ask it for the gap.
    relayed = wait_row_relayed(past_gap)
    last.kill()
    keep("unfillable", "replaced-store", gone)
    # As its link comes up the robot sends its newest row again, the last one made
    # off the fleet: the fleet never had the ones before it.
    missing = list(range(on_fleet + 1, off_fleet))
    fresh = Robot(SCRATCH / "data-unfillable-controller", robot.server, SCRATCH / "unfillable" / "new")
    fresh.start(fresh=True)
    time.sleep(COMMITTED_S)
    fresh.stop()
    fresh.on_link()
    waiting = wait_view(token, lambda v: bool(v.get("restorable")) and view_seq(v) == past_gap)
    keep("unfillable", "waiting", waiting)
    request_id = str(uuid4())
    asked_at = sql(SOLUTION_DB, "SELECT now()")[0][0]
    status, answer = call("POST", f"/robot-instances/{C1_ID}/counters/restore", admin,
                          {"request_id": request_id})
    keep("unfillable", "answer", {"status": status, "answer": answer, "request_id": request_id})
    # The restored row is past the gap's row: wait for it, not for a reason that a
    # gap above the chain's head gives as well.
    after = wait_view(token, lambda v: v.get("unverified_reason") == CONTROLLER_REPLACED
                      and (view_seq(v) or 0) >= past_gap + 1)
    keep("unfillable", "after-solution", after)
    held = solution_seqs(on_fleet + 1, off_fleet - 1) if missing else []
    # The new controller's chain begins low and its restored row is past the gap:
    # a row between the two taken after the restore came from no controller the
    # Solution could rightly ask.
    late = solution_seqs(on_fleet + 1, past_gap, received_after=asked_at)
    fresh.stop()
    robot.data = fresh.data
    failed = [] if relayed else [f"row {past_gap} did not reach the fleet within {CONNECTED_S} s"]
    return failed + judge_unfillable(waiting, past_gap, status, after, missing, held, late)


def run_clone(robot: Robot, token: Credential, admin: Credential) -> list[str]:
    """D10, last: the robot stops and a disk cloned from it while its chain held
    reports only starts in its place. Its rows fork from the Solution's chain, and
    a restore asked onto it is refused: the Solution reads no controller waiting
    for one, or the robot finds it holds the chain the copy is of."""
    robot.stop()
    clone = SCRATCH / "data-clone"
    shutil.rmtree(clone, ignore_errors=True)
    shutil.copytree(SNAPSHOT, clone)
    cloned = Robot(clone, robot.server, SCRATCH / "clone")
    cloned.start()
    time.sleep(COMMITTED_S)
    cloned.stop()
    cloned.on_link()
    v = wait_view(token, lambda v: v.get("chain") == MISMATCH)
    rows_before = len(store(clone)["chain"])
    restore = call("POST", f"/robot-instances/{C1_ID}/counters/restore", admin, {})
    rows_after = len(store(clone)["chain"])
    keep("clone", "solution", v)
    keep("clone", "restore", {"status": restore[0], "answer": restore[1]})
    cloned.stop()
    return judge_clone_refused(v, restore, rows_before, rows_after)


def run_restore(robot: Robot, token: Credential, admin: Credential) -> list[str]:
    # Rows the Solution has not taken yet: its stop, its link coming up and its
    # stop again commit three within seconds, and then it answers nothing more.
    before = head_seq(store(robot.data))
    robot.stop()
    started(robot)
    robot.stop()
    made = store(robot.data)
    keep("restore", "replaced-store", made)
    # What the Solution holds of them with the controller stopped and no other
    # started yet: what it took before the swap is no proof of the fleet's copy.
    held_before_swap = solution_seqs(before + 1, head_seq(made))
    keep("restore", "held-before-swap", held_before_swap)
    fresh = Robot(SCRATCH / "data-new-controller", robot.server, SCRATCH / "restore")
    fresh.start(fresh=True)
    time.sleep(COMMITTED_S)
    fresh.stop()
    # Its own row below is the one its link coming up commits at this start: it
    # runs on from there until the restore adds the copy to what it committed.
    since = time.monotonic()
    fresh.on_link()
    waiting = wait_view(token, lambda v: bool(v.get("restorable")) and view_seq(v) == head_seq(made))
    keep("restore", "waiting", waiting)
    # The restore goes on from the row the Solution holds.
    copy = {"seq": view_seq(waiting), "robot": view_values(waiting)}
    own = head_values(store(fresh.data))
    fresh_rows = len(store(fresh.data)["chain"])
    request_id = str(uuid4())
    status, answer = call("POST", f"/robot-instances/{C1_ID}/counters/restore", admin,
                          {"request_id": request_id})
    ran_s = time.monotonic() - since
    after = store(fresh.data)
    keep("restore", "after-store", after)
    restored_view = wait_view(token, lambda v: v.get("chain") == VERIFIED)
    again = call("POST", f"/robot-instances/{C1_ID}/counters/restore", admin, {})
    held = solution_seqs(before + 1, head_seq(made))
    failed = judge_untaken(made, waiting, before, held, held_before_swap) + judge_restored(
        waiting, status, after, copy, fresh_rows, own, restored_view, again, audits(request_id), ran_s)
    next_s, next_v = reported_now(fresh, token, "restore", "next")
    fresh.stop()
    robot.data = fresh.data
    return failed + judge_chain(next_s, next_v)


def run_controllers(robot: Robot, token: Credential, admin: Credential) -> list[str]:
    """D11: a restore reaches only the controller it is meant for.

    Controller Y replaces the robot's and waits for a restore. The restore is asked
    while Y hangs, so its answer is lost, and Y loses its power still hung: it never
    carried the restore out, and the Solution does not know that. Then the same
    request is sent again to each controller that replaces Y: an empty one, a copy
    of Y's disk on another computer, and a copy on a computer reading no hardware
    value. The Solution sends what it recorded for Y; each refuses it as meant for
    another controller and writes nothing, and the request stays unsettled.
    """
    run = "controllers"
    robot.stop()
    y = Robot(SCRATCH / "data-y", robot.server, SCRATCH / run / "y", host_id=Y_HOST)
    y.start(fresh=True)
    time.sleep(COMMITTED_S)
    y.stop()
    y_head = store(y.data).get("head")
    y_disk = SCRATCH / "data-y-disk"
    shutil.rmtree(y_disk, ignore_errors=True)
    shutil.copytree(y.data, y_disk)
    y.on_link()
    waiting = wait_view(token, lambda v: bool(v.get("restorable")))
    keep(run, "waiting", waiting)
    request_id = str(uuid4())
    y.pause()
    try:
        lost = call("POST", f"/robot-instances/{C1_ID}/counters/restore", admin,
                    {"request_id": request_id})
    finally:
        y.kill()
    keep(run, "lost", {"status": lost[0], "answer": lost[1], "request_id": request_id})
    failed = judge_answer_lost(waiting, *lost) + judge_controller_identity(y_head)
    after_y = [
        ("empty", SCRATCH / "data-z", Z_HOST),
        ("disk-copy", SCRATCH / "data-z-copy", OTHER_HOST),
        ("disk-copy-no-host", SCRATCH / "data-z-copy-no-host", NO_HOST),
    ]
    for name, data, host in after_y:
        shutil.rmtree(data, ignore_errors=True)
        if name != "empty":
            shutil.copytree(y_disk, data)
        z = Robot(data, robot.server, SCRATCH / run / name, host_id=host)
        if name == "empty":
            z.on_link()
            before = store(z.data)
        else:
            # The copied disk already holds a store: read it once the controller has
            # committed a row of its own past the copied head.
            copied_head = head_seq(store(z.data))
            before = started(z)
            if head_seq(before) <= copied_head:
                failed.append(f"{name}: the controller committed no row of its own past row {copied_head}")
        failed += [f"{name}: {f}" for f in
                   judge_controller_identity(y_head, name, before.get("head"), host)]
        retry = call("POST", f"/robot-instances/{C1_ID}/counters/restore", admin,
                     {"request_id": request_id})
        after = store(z.data)
        z.stop()
        keep(run, name, {"status": retry[0], "answer": retry[1], "before": before, "after": after})
        failed += [f"{name}: {f}" for f in judge_wrong_controller(retry, before, after, request_id)]
    record = sql(SOLUTION_DB, "SELECT outcome, wrong_controller_at IS NOT NULL "
                              f"FROM robot_counter_restores WHERE request_id = '{request_id}'")
    keep(run, "record", record)
    return failed + judge_unsettled(record)


def run_reboot(phase: str, server: Path, data: Path) -> list[str]:
    """D2 on the RT PC, no fleet: the robot runs two minutes and stops; between the
    phases a person reboots the host."""
    robot = Robot(data, server, data.parent / "counters-reboot-logs")
    robot.start()
    time.sleep(2 * COMMITTED_S)
    robot.stop()
    s = counters_store.summary(counters_store.read(str(data / "robot.sqlite")), C1_ID)
    kept = data.parent / f"counters-reboot-{phase}.json"
    kept.write_text(json.dumps(s, indent=2), encoding="utf-8")
    say(f"{phase}: row {(s.get('head') or {}).get('seq')} kept in {kept}")
    failed = [f"the robot's chain: {p}" for p in s["problems"]]
    if phase == "after":
        before = json.loads((data.parent / "counters-reboot-before.json").read_text(encoding="utf-8"))
        failed += judge_rebooted(head_values(before), head_values(s))
    return failed


def restart_command(sw_instance_id: str | None, robot_id: str) -> list[str]:
    """The stack script's fleet restart, connecting the robot by the same id again:
    without it the fleet would wait for the stack's default first robot instead."""
    cmd = ["powershell", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File",
           str(REPO / "deploy" / "run-local-stack.ps1"), "-RestartFleet", "-Plaintext", "-NoPatrol",
           "-FirstRobotId", robot_id]
    if sw_instance_id:
        cmd += ["-SwInstanceId", sw_instance_id]
    return cmd


def kill_fleet() -> None:
    """Kills the fleet, as the fleet restart drill does."""
    pid = next((int(line.split()[0]) for line in (STACK / "stack.pids").read_text().splitlines()
                if len(line.split()) == 2 and line.split()[1] == "fleet"), None)
    if pid is None:
        sys.exit("FAIL: no fleet pid in the stack's stack.pids: start the stack first")
    subprocess.run(["taskkill", "/F", "/PID", str(pid)], capture_output=True, check=False)
    say(f"killed the fleet (pid {pid})")


def start_fleet(sw_instance_id: str | None) -> None:
    """Starts the fleet again on the same ledger: the stack script's restart finds
    the fleet's pid gone, so it only launches."""
    cmd = restart_command(sw_instance_id, C1_ID)
    # The started fleet inherits the script's output handles: read through a pipe,
    # the output would not end until the new fleet does.
    with open(SCRATCH / "fleet-restart.out", "wb") as out:
        subprocess.run(cmd, stdout=out, stderr=subprocess.STDOUT, check=False)
    say("fleet started again")


def wait_row_relayed(seq: int, within: float = CONNECTED_S) -> bool:
    """Whether the robot's row `seq` reached the fleet within `within`: the fleet
    holds it, or the Solution has already taken it from there."""
    deadline = time.monotonic() + within
    while time.monotonic() < deadline:
        if sql(LEDGER_DB, f"SELECT 1 FROM ledger.robot_counter_rows WHERE robot_id = '{C1_ID}' AND seq = {seq}") \
                or sql(SOLUTION_DB, "SELECT 1 FROM robot_counter_rows "
                                    f"WHERE robot_instance_id = '{C1_ID}' AND seq = {seq}"):
            return True
        time.sleep(0.2)
    return False


def wait_ledger_row(held_seq: int, within: float = CONNECTED_S) -> list[int]:
    """The robot's rows past `held_seq` in the fleet's own table, once there is
    one. The fleet deletes a row as soon as the Solution has taken it, so this is
    polled fast and from the robot's start."""
    deadline = time.monotonic() + within
    while time.monotonic() < deadline:
        rows = sql(LEDGER_DB, "SELECT seq FROM ledger.robot_counter_rows "
                              f"WHERE robot_id = '{C1_ID}' AND seq > {held_seq} ORDER BY seq")
        if rows:
            return [int(r[0]) for r in rows]
        time.sleep(0.2)
    return []


def wait_relayed(since: str, held_seq: int, within: float = TAKEN_IN_S) -> list[int]:
    """The robot's rows past `held_seq` the Solution holds as received from the
    fleet after `since`, once there is one."""
    deadline = time.monotonic() + within
    while time.monotonic() < deadline:
        rows = sql(SOLUTION_DB, "SELECT seq FROM robot_counter_rows "
                                f"WHERE robot_instance_id = '{C1_ID}' AND seq > {held_seq} "
                                f"AND fleet_received_at > '{since}' ORDER BY seq")
        if rows:
            return [int(r[0]) for r in rows]
        time.sleep(3)
    return []


RUNS = ["restart", "versions", "promotion", "move", "replace", "baseline", "retry", "restore",
        "unfillable", "controllers", "clone"]


def main() -> int:
    global C1_ID
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--run", required=True, choices=RUNS + ["all", "reboot"])
    parser.add_argument("--old-server", type=Path,
                        help="versions: the oldest robot-serve released, whose rows carry their chain's identity")
    parser.add_argument("--sw-instance-id", help="promotion: the fleet install the stack names")
    parser.add_argument("--phase", choices=["before", "after"], help="reboot: before or after the reboot")
    parser.add_argument("--server", type=Path, default=ROBOT_SERVER, help="reboot: the robot-serve to run")
    parser.add_argument("--data", type=Path, default=SCRATCH / "reboot" / "data",
                        help="reboot: the robot's data folder")
    args = parser.parse_args()
    if args.run == "reboot":
        if args.phase is None:
            sys.exit("FAIL: reboot needs --phase before or after")
        failed = run_reboot(args.phase, args.server, args.data)
    else:
        token = admin = login("admin")
        developer = login("developer")
        C1_ID = instance_id(token, C1_SERIAL)
        say(f"{C1_SERIAL} = robot instance {C1_ID}: the stack's fleet connects it by this id "
            f"(run-local-stack.ps1 -FirstRobotId {C1_ID})")
        robot = Robot(DATA)
        runs = RUNS if args.run == "all" else [args.run]
        failed = []
        try:
            for run in runs:
                say(f"--- {run}")
                if run == "versions" and args.old_server is None:
                    sys.exit("FAIL: versions needs --old-server")
                scene = {
                    "restart": lambda: run_restart(robot, token),
                    "versions": lambda: run_versions(robot, token, args.old_server, admin),
                    "promotion": lambda: run_promotion(robot, token, args.sw_instance_id),
                    "move": lambda: run_move(robot, token),
                    "replace": lambda: run_replace(robot, token, admin),
                    "baseline": lambda: run_baseline(robot, token, admin, developer),
                    "retry": lambda: run_retry(robot, token, admin, developer),
                    "restore": lambda: run_restore(robot, token, admin),
                    "controllers": lambda: run_controllers(robot, token, admin),
                    "unfillable": lambda: run_unfillable(robot, token, admin),
                    "clone": lambda: run_clone(robot, token, admin),
                }[run]
                found = [f"{run}: {f}" for f in scene()]
                say(f"{run}: {'ok' if not found else f'{len(found)} failed'}")
                # Said as the scene ends, not only after the last one: a run of
                # all the scenes takes over half an hour.
                for f in found:
                    say(f"  FAIL {f}")
                keep(run, "failed", found)
                failed += found
        finally:
            robot.stop()
    for f in failed:
        print(f"FAIL: {f}")
    print("PASS" if not failed else f"{len(failed)} expectations failed")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
