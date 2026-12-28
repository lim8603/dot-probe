"""The pair drill: two real fleets on two hosts, run by their agents and judged by Solution.

A host is a Linux container with an agent, which installs and runs the fleet as it does on
site, and a PostgreSQL container of its own; the second host's database is a streaming copy of
the first one's. Solution runs on this machine, on a database made for the drill. Nothing the
drill makes shares a name, a port or a database with the development stack, and nothing but
what the drill named and labelled is ever removed. See ADR-081, ADR-082.

Orders are moves on the demo world. The robot that does them is the fleet's own stand-in, which
runs inside the fleet's process and drives nothing: an order that ends shows the fleet's work and
its records, and nothing of a robot or its link.

Simulated, and said so in the report:
  power      `docker kill` of the host and its database at once stands for a power cut.
  database   it runs beside its host's container, not in it. What the fleet has its host do to
             the database goes to it through a volume the two share.
  boot       a container shares the kernel's boot identity, so each start of the host's
             container replaces the one its agent recorded: the agent reads a host boot. That
             the operating system starts the agent is not shown.
  a person   what a person clicks is sent to the API. Only --hold watches a person at the
             real screens.

Scenes:
  1   settings   turned on in the order the screen gives (both stopped, main installed, backup
                 installed) and off again (standby stopped, the active one installed). An
                 action out of order is refused
  2   left       failover off, as the screen leaves it: the main host dies. Nothing takes over
                 by itself, and every order the main said yes to is in the backup's ledger. The
                 backup is refused while the main was heard within a minute, also on a person's
                 word, then started on that word: it makes its database the primary, says that the
                 fleet moved, drives and takes an order, and does so again after its process is
                 killed. The word is on record, and the main stays down when its host returns
  3a  one back   failover off, the running fleet's host goes down and returns: it starts
  3b  other back failover off, both go down, only the other host returns: its fleet is not
                 started, and waits for nothing, as the last records are not its own
  3c  both back  failover off, both go down and return, the other one first: only the one that
                 ran last starts
  3d  both, on   failover on, the backup stopped for over a minute before both go down: the main
                 starts first and the backup after it, its wait outliving its agent's restart
  3e  both ran   failover on, both running when both go down: both start, one drives
  4   made again the backup's database falls behind, both fleets stop, the pair is undone and
                 made again with the hosts the other way round, and the one behind starts
                 first: it does not take over, and the other one does with its later records
  5   backup gone failover off, the backup's host and its database go down: commits stand no longer
                 than the database takes to miss its standby and three seconds, new orders are
                 taken and completed, the main says that its records are in one place only, and
                 it starts again though its database still waits for a standby. Once the backup's
                 database is back it holds what was written meanwhile, commits wait for it again
                 and the alarm is gone
  6   handed back failover off, the main's fleet stopped and its agent answering: the backup is
                 started only on a person's word. Stopped in its turn it had the last records,
                 so the main's start asks in its turn, its restart is refused, and it starts
                 neither after both hosts booted nor when the backup is stopped after that. Turned
                 on again, the main comes back as the standby, its database rewound onto the
                 backup's, which drives all along, loses no order it said yes to and never says
                 that both drive
  7   both drive failover off, the main drives where its agent does not answer, and a person says
                 that it is stopped: the backup starts beside it, which this scene alone means to
                 bring about. Once the main's agent is heard the backup says that both drive. It
                 takes its lease again and drives after its process is killed and after Solution
                 was gone for longer than the lease lasts, the main heard to run all the while. The
                 main stopped, the alarm is gone

From the setup on both fleets are read every 0.2 s, and no scene passes with both driving at
once, but for the time scene 7 has them do so. When both drove otherwise, or an order said yes to
is lost, no further scene is played. What could not be read is no evidence: it is counted apart,
and a scene mostly unread is NOT REACHED. So is one that did not come to what it is for; neither
is a pass. Exit 0 = every chosen scene passed.

With the data tier up:

  python deploy/drills/pair_drill.py --plan                 what would be done; touches nothing
  python deploy/drills/pair_drill.py --build                the binaries, the slow part
  python deploy/drills/pair_drill.py --prepare              sets the hosts up and takes them down
  python deploy/drills/pair_drill.py --rehearse             a short run, under ten minutes
  python deploy/drills/pair_drill.py --scenes 1,2,3a
  python deploy/drills/pair_drill.py --hold 45              scene 1 clicked by a person: watches
  python deploy/drills/pair_drill.py --clean                removes what a killed run left

Needs `grpcurl` on PATH. Evidence lands in storages/drill-bundle2/pair/<time>/.
"""

from __future__ import annotations

import argparse
import base64
import hashlib
import hmac
import io
import json
import os
import re
import secrets
import shutil
import signal
import socket
import subprocess
import sys
import threading
import time
import urllib.error
import urllib.request
import uuid
import zipfile
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass, field
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from drill_common import BIN, REPO, DbNodes, Harness, docker  # noqa: E402

# Everything the drill makes carries one of these; what does not is never removed.
PREFIX = "probe-pairdrill-"
DB_PREFIX = "probe_pairdrill_"
LABEL = "probe.pairdrill"

ROOT = REPO / "storages" / "drill-bundle2" / "pair"
BIN_DIR = ROOT / "bin"
BUILT = BIN_DIR / "built.json"

SIDES = ("A", "B")
HOST = {"A": f"{PREFIX}host-a", "B": f"{PREFIX}host-b"}
NODE = {"A": f"{PREFIX}db-a", "B": f"{PREFIX}db-b"}
# What a host and its database share.
SHARED = {"A": f"{PREFIX}shared-a", "B": f"{PREFIX}shared-b"}
SITE, LINK = f"{PREFIX}site", f"{PREFIX}link"
# The databases reach each other by these names, which only the link between them knows.
ON_LINK = {"A": "ledger-a", "B": "ledger-b"}

SOLUTION_DB = f"{DB_PREFIX}solution"
SOLUTION_PG = "probe-postgres"
LEDGER = "probe_fleet"
FLEET_PACKAGE = f"{PREFIX}fleet"
AGENT_PACKAGE = f"{PREFIX}agent"

HOST_IMAGE = "probe-linux-build:1.96.0"
DB_IMAGE = "timescale/timescaledb:2.30.1-pg16"
# Kept between runs, and apart from the development target: two checkouts building into one
# target directory take each other's objects for fresh.
BUILD_TARGET = "probe-pairbuild-target"
BUILDER = f"{PREFIX}build"

SOLUTION_HTTP, SOLUTION_AGENTS, SOLUTION_FLEETS = 28080, 28420, 28421
PORTS = {
    "A": {"control": 28612, "discovery": 28611, "grpc": 28161, "http": 28181},
    "B": {"control": 28712, "discovery": 28711, "grpc": 28261, "http": 28281},
}
# Where Solution finds each fleet's gRPC: see `Relay`.
RELAYED = {"A": 28162, "B": 28262}
PEER_PORT, BEAT_PORT = 21062, 21063
PGDATA = "/var/lib/postgresql/data"

TTL_SECS = 10
ON = {"ha": "builtin", "ha_db": "replicated", "lease_ttl_secs": TTL_SECS}
OFF = ON | {"ha": "off"}

RUNNING, UNKNOWN = "fleet_pair.other_running", "fleet_pair.other_unknown"
TAKES_OVER, HELD_LAST = "fleet_pair.takes_over", "fleet_pair.other_held_last"
# Waited out here: how long the product believes a report that a fleet runs,
# and how long a fleet drives on without the renewal of its lease, a little more than that.
HEARD_SECS, OUTLASTS_LEASE = 60, 20

# What the fleet says of itself, by the codes of its alarms. The first stands while the main's
# records are in its own database only. The second is told once, by a fleet that goes on with the
# ledger of a run on another host.
SAYS_ONE_COPY = "fleet_standby_lost"
SAYS_PROMOTED = "fleet_host_switched"
# Stands on the lease's holder while the other fleet is heard to drive without the lease.
SAYS_BOTH_DRIVE = "fleet_pair_both_drive"
# What it prints: its database is the primary now, it drives, commits wait for no standby.
PRINTS_PROMOTED = "promoted this host's ledger database to primary"
PRINTS_ACTIVE = "fleet: ACTIVE"
PRINTS_RELEASED = "emptied synchronous_standby_names"

# How much longer than the database takes to miss its standby a commit may stand: how often the
# fleet looks (2 s), and the time it takes to end the wait (1 s).
RELEASED_WITHIN = 3.0
# How long the drill waits for one commit, one order taken and one order ended before it calls
# them stopped for good. Its own bounds, not the product's.
COMMIT_LIMIT, TAKEN_LIMIT, ENDED_LIMIT = 60, 60, 120
# Orders are sent up to the power cut, so the last one answered is as old as this at most.
LAST_ANSWER = 3.0
WORLD = REPO / "deploy" / "examples" / "demo-world.ir.json"
# Two neighbours in it, the first being where the stand-in robot starts.
PLACES = ("N-DOOR-N", "N-WH-N")

SAMPLE_EVERY = 0.2
PROBE_FRESH = 1.0
REHEARSAL_SECS = 600

PASS, FAIL, UNREACHED = "PASS", "FAIL", "NOT REACHED"
# Steps whose failure ends the run: robots driven by two fleets, or an order lost.
APART = "never both driving"
KEPT = "every order the main said yes to is on the backup"
NONE_LOST = "no order the backup said yes to is lost"
ENDS_THE_RUN = {APART, KEPT, NONE_LOST}
STANDBY_PHASES = {"standby", "standby_incompatible", "standby_manual"}


class NotReached(Exception):
    """The situation a scene is for did not come about, which says nothing of the product."""


# --- what may be removed -------------------------------------------------------------------------

def owned(name: str) -> str:
    """`name` itself when it is one of the drill's Docker names; refuses any other."""
    if not re.fullmatch(re.escape(PREFIX) + r"[a-z0-9][a-z0-9-]*", name):
        raise ValueError(f"{name!r} is not the drill's: not touched")
    return name


def owned_db(name: str) -> str:
    """Likewise a database name, which goes into a statement as it is."""
    if not re.fullmatch(re.escape(DB_PREFIX) + r"[a-z0-9][a-z0-9_]*", name):
        raise ValueError(f"{name!r} is not the drill's database: not touched")
    return name


def owned_dir(path: Path, root: Path = ROOT) -> Path:
    """Likewise a folder: named by the drill, within a run's folder of `root`, and no link."""
    where, top = path.resolve(), root.resolve()
    if path.is_symlink() or where.parent.parent != top or not where.name.startswith(PREFIX):
        raise ValueError(f"{path} is not the drill's folder: not touched")
    return where


def removable(name: str, label: str | None) -> str:
    """`name` when both the name and the label say the drill made it."""
    if label != "1":
        raise ValueError(f"{owned(name)!r} does not carry the drill's label: not touched")
    return owned(name)


# --- verdicts, from what was observed ------------------------------------------------------------

def stands(phase: str | None, procs: int | None, powered: bool) -> str:
    """How one fleet stands by what was read: `active`, `stopping`, `standby`, `absent`, or
    `unread`, which is evidence of nothing."""
    if not powered:
        return "absent"
    if phase is not None:
        if phase == "stopping":
            return "stopping"
        return "standby" if phase in STANDBY_PHASES else "active"
    return "absent" if procs == 0 else "unread"


@dataclass(frozen=True)
class Sample:
    """Both fleets at one moment; `procs` = its processes on the host, None = not known."""

    at: float
    stand: dict[str, str]
    procs: dict[str, int | None]


def tally(samples: list[Sample]) -> dict[str, float]:
    """Counts the moments both drove, those shown not to, and the unread ones. One fleet known
    not to drive settles a moment, whatever is known of the other."""
    out = {"samples": len(samples), "both": 0, "leaving": 0, "proven": 0, "unread": 0,
           "longest_unread_s": 0.0}
    since = None
    for sample in samples:
        pair = {sample.stand[side] for side in SIDES}
        if pair == {"active"}:
            out["both"] += 1
        elif "unread" in pair and not pair & {"standby", "absent"}:
            out["unread"] += 1
            since = sample.at if since is None else since
            out["longest_unread_s"] = max(out["longest_unread_s"], round(sample.at - since, 1))
            continue
        else:
            out["proven"] += 1
            out["leaving"] += pair == {"active", "stopping"}
        since = None
    return out


def judge_tally(counted: dict) -> tuple[str, str]:
    detail = (f"{counted['both']} of {counted['samples']} samples with both driving · "
              f"{counted['proven']} shown not to · {counted['unread']} unread, at most "
              f"{counted['longest_unread_s']} s on end · {counted['leaving']} with one still "
              "shutting down")
    if counted["both"]:
        return FAIL, detail
    if not counted["samples"] or counted["proven"] * 2 < counted["samples"]:
        return UNREACHED, f"too little was read: {detail}"
    return PASS, detail


def seen_up(sample: Sample, side: str) -> bool:
    return bool(sample.procs[side]) or sample.stand[side] in ("active", "standby", "stopping")


def judge_never_ran(samples: list[Sample], side: str) -> tuple[str, str]:
    """That no fleet was seen on the host of `side` in any of `samples`."""
    ran = sum(seen_up(s, side) for s in samples)
    unread = sum(s.stand[side] == "unread" and not seen_up(s, side) for s in samples)
    detail = f"{len(samples)} samples, {unread} unread"
    if ran:
        return FAIL, f"the fleet ran on {side} in {ran} of {detail}"
    if not samples or unread * 2 > len(samples):
        return UNREACHED, f"too little was read: {detail}"
    return PASS, detail


def first_up(samples: list[Sample], side: str) -> float | None:
    """When the fleet of `side` was first seen on its host."""
    return next((s.at for s in samples if seen_up(s, side)), None)


def judge_start_order(samples: list[Sample], first: str, then: str) -> tuple[str, str]:
    a, b = first_up(samples, first), first_up(samples, then)
    if a is None or b is None:
        missing = [side for side, at in ((first, a), (then, b)) if at is None]
        return FAIL, f"never started: {', '.join(missing)}"
    return (PASS if a < b else FAIL), f"{then} came {b - a:.1f} s after {first}"


def judge_refusal(status: int, body: dict, code: str, **params: str) -> tuple[str, str]:
    """That a request was refused (409) with `code` and `params` among the refusal's values."""
    got = body.get("reason_params") or {}
    said = f"{status} {body.get('reason_code')} {json.dumps(got, sort_keys=True)}"
    wrong = [k for k, v in params.items() if got.get(k) != v]
    if status != 409 or body.get("reason_code") != code or wrong:
        return FAIL, f"expected 409 {code} {params}, got {said}"
    return PASS, said


def runs_on(saved: dict, running: dict | None) -> bool:
    """Whether a fleet says it runs on `saved`; one turned off names nothing but that."""
    if not running or running.get("ha") != saved["ha"]:
        return False
    return saved["ha"] == "off" or all(running.get(k) == v for k, v in saved.items())


def judge_applied(pair: dict, stand: dict[str, str], running: dict[str, dict | None],
                  keeps: str = "A") -> tuple[str, str]:
    """That the pair's saved settings are what its fleets run on, with nothing left to install.

    Turned off, the fleet of `keeps` runs and the other one is left stopped. That one never
    takes the settings, so its waiting for an install is not held against the pair.
    """
    saved, wrong = pair.get("settings"), []
    if not saved:
        return FAIL, "no settings are saved"
    awaits = {"A": pair["main_awaits_install"], "B": pair["backup_awaits_install"]}
    off = saved["ha"] == "off"
    for side in (keeps,) if off else SIDES:
        if awaits[side]:
            wrong.append(f"{side} still waits for an install")
        if not runs_on(saved, running[side]):
            wrong.append(f"{side} runs on {running[side]}")
    want = {side: "active" if side == keeps else "absent" for side in SIDES}
    if (stand != want) if off else (sorted(stand.values()) != ["active", "standby"]):
        wrong.append(f"the fleets stand {stand}")
    return (FAIL, "; ".join(wrong)) if wrong else (PASS, f"{saved} · {stand}")


def judge_word(rows: list[dict], other: str) -> tuple[str, str]:
    """That a person's word about install `other` is on record exactly once, with their name."""
    good = (len(rows) == 1 and rows[0].get("user_id")
            and rows[0]["detail"].get("other_install") == other
            and rows[0]["detail"].get("action") == "start")
    return (PASS if good else FAIL), f"{len(rows)} on record: {json.dumps(rows)}"


def judge_made_again(before: dict, after: dict, main_host: str) -> tuple[str, str]:
    """That a pair undone and made again is the same pair, with where its lease stood."""
    kept = ("id", "generation", "settings", "holder_host", "standby_db")
    wrong = [f"{k}: {before.get(k)!r} became {after.get(k)!r}" for k in kept
             if before.get(k) != after.get(k)]
    if after.get("main_host") != main_host:
        wrong.append(f"the main is {after.get('main_host')}, not {main_host}")
    return (FAIL, "; ".join(wrong)) if wrong else (
        PASS, f"generation {after['generation']}, last held by {after['holder_host']}, "
              f"standby {after['standby_db']}")


# What a person is to bring about at the screens, in the order the screen gives.
MILESTONES = ("turned on and saved", "both stopped", "main installed", "backup installed",
              "on applied", "turned off and saved", "standby stopped", "off applied")


def milestones(pair: dict, stand: dict[str, str], running: dict[str, dict | None],
               seen: dict[str, float]) -> list[str]:
    """The milestones that hold now, given which were `seen` before."""
    saved = pair.get("settings")
    if not saved:
        return []
    absent = sum(stand[side] == "absent" for side in SIDES)
    if saved["ha"] == "off":
        # Failover saved as off before it was ever on is not the second half.
        holds = {"turned off and saved": True, "standby stopped": absent >= 1,
                 "off applied": any(judge_applied(pair, stand, running, side)[0] == PASS
                                    for side in SIDES)} if "on applied" in seen else {}
    else:
        holds = {"turned on and saved": True, "both stopped": absent == 2,
                 "main installed": not pair["main_awaits_install"],
                 "backup installed": not pair["backup_awaits_install"],
                 "on applied": judge_applied(pair, stand, running)[0] == PASS}
    return [name for name, now in holds.items() if now]


def judge_order(seen: dict[str, float]) -> tuple[str, str]:
    missing = [name for name in MILESTONES if name not in seen]
    if missing:
        return UNREACHED, f"not seen: {', '.join(missing)}"
    times = [seen[name] for name in MILESTONES]
    order = " -> ".join(f"{name} {seen[name]:.0f} s" for name in sorted(seen, key=seen.get))
    return (PASS if times == sorted(times) else FAIL), order


def judge_on_backup(answered: set[str], unanswered: int, held: set[str] | None,
                    last_answer: float | None) -> tuple[str, str]:
    """That every order the main said yes to is in the backup's ledger. `held` = the orders there,
    None = not read; `last_answer` = how long before the power cut the last yes came."""
    detail = f"{len(answered)} answered, {unanswered} not"
    if not answered or last_answer is None:
        return UNREACHED, f"no order was answered: {detail}"
    if held is None:
        return UNREACHED, f"the backup's ledger was not read: {detail}"
    if missing := answered - held:
        return FAIL, f"{len(missing)} of them not on the backup: {sorted(missing)[:5]}"
    if last_answer > LAST_ANSWER:
        return UNREACHED, f"the last answer came {last_answer:.1f} s before the cut: {detail}"
    return PASS, f"{detail} · the last answer {last_answer:.1f} s before the cut"


def longest_commit(ended: list[tuple[float, float]], under_way: float | None, since: float,
                   now: float) -> float | None:
    """The longest one of the commits that ended after `since`, each `(begun, ended)`, or of the one
    `under_way` since then; None when there was none."""
    took = [end - begun for begun, end in ended if end > since]
    if under_way is not None:
        took.append(now - under_way)
    return max(took, default=None)


def allowed_stall(sender_timeout_ms: int | None) -> float | None:
    """How long commits may stand once the standby is gone, seconds; None when the database never
    misses a silent one (0), or did not say."""
    return sender_timeout_ms / 1000 + RELEASED_WITHIN if sender_timeout_ms else None


def judge_stall(longest: float | None, allowed: float | None) -> tuple[str, str]:
    """That commits went on in time after the backup's database went down."""
    if allowed is None:
        return UNREACHED, "wal_sender_timeout is off or was not read: nothing says how long is right"
    if longest is None:
        return UNREACHED, "no commit was seen after the backup went down"
    detail = (f"the longest commit stood {longest:.1f} s; wal_sender_timeout "
              f"{allowed - RELEASED_WITHIN:g} s + {RELEASED_WITHIN:g} s allow {allowed:g} s")
    return (PASS if longest <= allowed else FAIL), detail


def judge_again(before: str | None, after: str | None, stand: str) -> tuple[str, str]:
    """That a fleet whose run `before` was killed drives again, as a run of its own."""
    if before is None:
        return UNREACHED, "the run before it was not known"
    if stand != "active" or after is None:
        return FAIL, f"it is {stand}"
    if after == before:
        return UNREACHED, "it is the same run: it was not killed"
    return PASS, f"run {after} after {before}"


def judge_boot_past_list(again: tuple[str, str], released: bool) -> tuple[str, str]:
    """That a fleet started while its database still waited for a standby that is gone; `released` =
    it printed that it ended that wait. One that found nothing to end did not come to it."""
    if again[0] == PASS and not released:
        return UNREACHED, "it started, and did not find the database waiting"
    return again


def judge_promoted(printed: str) -> tuple[str, str]:
    """That a fleet made its database the primary and drove after that, by what it `printed` since
    it was started."""
    promoted, active = printed.find(PRINTS_PROMOTED), printed.find(PRINTS_ACTIVE)
    if promoted < 0 or active < 0:
        missing = [text for text, at in ((PRINTS_PROMOTED, promoted), (PRINTS_ACTIVE, active)) if at < 0]
        return FAIL, f"not printed: {' · '.join(missing)}"
    return (PASS if promoted < active else FAIL), "promoted, then active" if promoted < active \
        else "it drove before its database was the primary"


def judge_moved(rows: list[dict] | None, since_ms: int, here: str, there: str) -> tuple[str, str]:
    """That the fleet on `here` told once that it goes on from `there`, by the `rows` of its
    history since `since_ms` on its host's clock; None = not read."""
    if rows is None:
        return UNREACHED, "its history was not read"
    told = [r.get("params") or {} for r in rows
            if r.get("code") == SAYS_PROMOTED and r.get("wall_ms", 0) >= since_ms]
    good = any(p.get("from") == there and p.get("to") == here for p in told)
    return (PASS if good else FAIL), f"{SAYS_PROMOTED}: {json.dumps(told)}"


def judge_kept_driving(samples: list[Sample], side: str, before: str | None,
                       after: str | None) -> tuple[str, str]:
    """That one run of the fleet of `side` drove in all of `samples`."""
    stood = [s.stand[side] for s in samples if s.stand[side] not in ("active", "unread")]
    unread = sum(s.stand[side] == "unread" for s in samples)
    detail = f"{len(samples)} samples, {unread} unread"
    if stood:
        return FAIL, f"it was {' and '.join(sorted(set(stood)))} in {len(stood)} of {detail}"
    if before and after and before != after:
        return FAIL, f"run {before} gave way to {after}"
    if not samples or unread * 2 > len(samples) or not before or not after:
        return UNREACHED, f"too little was read: {detail}"
    return PASS, detail


def judge_nothing_lost(answered: set[str], held: dict[str, set[str] | None]) -> tuple[str, str]:
    """That every order said yes to is in the ledger of each side of `held`."""
    if not answered:
        return UNREACHED, "no order was answered"
    missing = {side: len(answered - (got or set())) for side, got in held.items()}
    lost = ", ".join(f"{n} not on {side}" for side, n in missing.items() if n)
    return (FAIL, f"of {len(answered)} answered: {lost}") if lost else (
        PASS, f"{len(answered)} answered, all on {' and '.join(held)}")


def judge_waits_again(before: str | None, now: str | None) -> tuple[str, str]:
    """That commits wait for the standby as they did before it was gone, by the database's list."""
    if not before:
        return UNREACHED, f"commits waited for no standby to begin with: {before!r}"
    return (PASS if now == before else FAIL), f"synchronous_standby_names {now!r}, before {before!r}"


def judge_lowered(code: str, was_up: bool, alarms: set[str] | None) -> tuple[str, str]:
    """That alarm `code`, which was up, is not among `alarms` any more; None = not read."""
    if not was_up or alarms is None:
        return UNREACHED, "it was not up before" if not was_up else "its alarms were not read"
    return (FAIL if code in alarms else PASS), f"{code} among {sorted(alarms)}: {code in alarms}"


def judge_never_said(code: str, reads: list[set[str] | None]) -> tuple[str, str]:
    """That alarm `code` was up in none of `reads`, the alarms read one after another; None = one
    that was not read."""
    said, unread = sum(code in r for r in reads if r is not None), sum(r is None for r in reads)
    detail = f"{len(reads)} reads, {unread} unread"
    if said:
        return FAIL, f"{code} was up in {said} of {detail}"
    if not reads or unread * 2 > len(reads):
        return UNREACHED, f"too little was read: {detail}"
    return PASS, f"{code} was up in none of {detail}"


def judge_ended(orders: dict[str, str | None]) -> tuple[str, str]:
    """That each order was taken and completed; its state, None = it was never taken."""
    said = ", ".join(f"{name}: {state or 'not taken'}" for name, state in orders.items())
    if not orders:
        return UNREACHED, "no order was sent"
    done = all(state == "ORDER_COMPLETED" for state in orders.values())
    return (PASS if done else FAIL), said


def judge_caught_up(written: set[str], held: set[str] | None, streams: bool) -> tuple[str, str]:
    """That the backup's ledger holds what was `written` while it was down. A connection alone does
    not show that."""
    if not written:
        return UNREACHED, "nothing was written while the backup was down"
    missing = written - (held or set())
    detail = f"{len(written) - len(missing)} of {len(written)} orders there, streaming: {streams}"
    return (FAIL if missing or not streams else PASS), detail


def judge_says(code: str, alarms: set[str] | None) -> tuple[str, str]:
    """That alarm `code` stands on a fleet, by the codes of its `alarms`, None = not read."""
    if alarms is None:
        return UNREACHED, "its alarms were not read"
    return (PASS if code in alarms else FAIL), f"{code} among {sorted(alarms)}"


def verdict_of(steps: list[tuple[str, str, str]]) -> str:
    """A scene's verdict from its steps'; one without any showed nothing."""
    said = {verdict for _, verdict, _ in steps}
    if FAIL in said:
        return FAIL
    return UNREACHED if UNREACHED in said or not said else PASS


def exit_code(verdicts: dict[str, str]) -> int:
    return 0 if verdicts and all(v == PASS for v in verdicts.values()) else 1


def redacted(text: str, hidden: list[str]) -> str:
    for secret in filter(None, hidden):
        text = text.replace(secret, "[redacted]")
    return text


# --- removing what the drill made ----------------------------------------------------------------

KINDS = {
    # kind: (what lists the names, the label's place in `inspect`, what removes one)
    "container": (["ps", "-a", "--format", "{{.Names}}"], ".Config.Labels", ["rm", "-f", "-v"]),
    "volume": (["volume", "ls", "--format", "{{.Name}}"], ".Labels", ["volume", "rm", "-f"]),
    "network": (["network", "ls", "--format", "{{.Name}}"], ".Labels", ["network", "rm"]),
}


def admin_sql(query: str) -> str:
    out = subprocess.run(["docker", "exec", SOLUTION_PG, "psql", "-U", "probe", "-d", "postgres",
                          "-v", "ON_ERROR_STOP=1", "-tAc", query],
                         capture_output=True, text=True, encoding="utf-8", errors="replace")
    if out.returncode != 0:
        raise RuntimeError(f"{SOLUTION_PG}: {out.stderr.strip()[-300:]}")
    return out.stdout.strip()


def left_over() -> list[tuple[str, str]]:
    """What bears the drill's names now, as `(kind, name)`, in the order it can be removed."""
    found = [(kind, name) for kind, (listing, _, _) in KINDS.items()
             for name in docker(*listing).splitlines() if name.startswith(PREFIX)]
    names = admin_sql("SELECT datname FROM pg_database").splitlines()
    return found + [("database", name) for name in names if name.startswith(DB_PREFIX)]


def remove(kind: str, name: str) -> None:
    """Removes one thing the drill made; refuses any other."""
    if kind == "database":
        admin_sql(f'DROP DATABASE IF EXISTS "{owned_db(name)}" WITH (FORCE)')
        return
    _, labels, removal = KINDS[kind]
    label = docker(kind, "inspect", "--format", f'{{{{index {labels} "{LABEL}"}}}}', owned(name))
    docker(*removal, removable(name, label))


def clean() -> list[str]:
    """Removes everything the drill made; answers what could not be removed."""
    failed = []
    try:
        found = left_over()
    except (RuntimeError, OSError) as e:
        return [f"could not look for leftovers: {e}"]
    for kind, name in found:
        try:
            remove(kind, name)
            print(f"removed {kind} {name}", flush=True)
        except (RuntimeError, ValueError) as e:
            failed.append(f"{kind} {name}: {e}")
    return failed


def end_solution(pid: int) -> None:
    """Ends process `pid` when it is a Solution started from the drill's own folder."""
    query = f"(Get-Process -Id {pid} -ErrorAction SilentlyContinue).Path"
    path = subprocess.run(["powershell", "-NoProfile", "-Command", query],
                          capture_output=True, text=True).stdout.strip()
    if path and Path(path).resolve().parent == BIN_DIR.resolve():
        subprocess.run(["taskkill", "/F", "/PID", str(pid)], capture_output=True)


def guard(orders, end=end_solution, sweep=clean) -> bool:
    """Cleans up after a drill that ended without doing so itself; whether it had to.

    `orders` is a pipe the drill holds open: `solution <pid>` names a process to end, `done`
    says the drill cleaned up. The pipe ends when the drill does, however it is killed.
    """
    pids = []
    for line in orders:
        word, _, rest = line.strip().partition(" ")
        if word == "done":
            return False
        if word == "solution" and rest.isdigit():
            pids.append(int(rest))
    for pid in pids:
        end(pid)
    for failure in sweep():
        print(f"NOT REMOVED {failure}", flush=True)
    return True


def start_guard(log_file: Path) -> subprocess.Popen:
    """Starts [`guard`] as a process of its own, which an interrupt of the drill passes by."""
    with open(log_file, "ab") as log:
        return subprocess.Popen(
            [sys.executable, str(Path(__file__).resolve()), "--guard"], stdin=subprocess.PIPE,
            stdout=log, stderr=subprocess.STDOUT, text=True, cwd=REPO,
            creationflags=getattr(subprocess, "CREATE_NEW_PROCESS_GROUP", 0))


# --- building ------------------------------------------------------------------------------------

WINDOWS_BUILD = ["cargo", "build", "-p", "probe-solution-server", "--features",
                 "probe-solution-server/insecure-plaintext", "--bin", "solution-serve", "--bin",
                 "solution-sign-package"]
LINUX_CARGO = ("cargo build --locked -p probe-fleet-server -p probe-agent-server --features "
               "probe-fleet-server/serve,probe-fleet-server/insecure-plaintext,"
               "probe-agent-server/serve,probe-agent-server/insecure-plaintext "
               "--bin fleet-serve --bin agent-serve")
# Debug information would take a release past the size Solution accepts.
LINUX_STRIP = " && ".join(f"strip --strip-debug -o /out/{name} /target/debug/{name}"
                          for name in ("fleet-serve", "agent-serve"))
WINDOWS_BINARIES = ("solution-serve.exe", "solution-sign-package.exe")
BINARIES = (*WINDOWS_BINARIES, "fleet-serve", "agent-serve")


def linux_build() -> list[str]:
    return ["docker", "run", "--rm", "--name", BUILDER, "--label", f"{LABEL}=1",
            "-v", f"{REPO}:/src:ro", "-v", f"{BUILD_TARGET}:/target", "-v", f"{BIN_DIR}:/out",
            "-v", "probe-execution-tier_cargo-registry:/usr/local/cargo/registry",
            "-v", "probe-execution-tier_cargo-git:/usr/local/cargo/git",
            HOST_IMAGE, "sh", "-c", f"{LINUX_CARGO} && {LINUX_STRIP}"]


def git(*args: str) -> str:
    return subprocess.run(["git", *args], cwd=REPO, capture_output=True, text=True,
                          encoding="utf-8", check=True).stdout.strip()


# What a change of leaves the binaries as they are.
NOT_BUILT = [":!deploy", ":!client", ":!docs", ":!design", ":!.cowork", ":!.claude", ":!*.md"]


def build() -> None:
    BIN_DIR.mkdir(parents=True, exist_ok=True)
    BUILT.unlink(missing_ok=True)
    changed = git("status", "--porcelain", "--", ".", *NOT_BUILT)
    if changed:
        raise SystemExit(f"uncommitted changes would go into the binaries unrecorded:\n{changed}")
    commit = git("rev-parse", "HEAD")
    for cmd in (WINDOWS_BUILD, linux_build()):
        print(f"$ {' '.join(cmd)}", flush=True)
        if subprocess.run(cmd, cwd=REPO).returncode != 0:
            raise SystemExit("the build failed")
    # Copies: a test build puts a TLS-only binary under the same name in the target directory.
    for name in WINDOWS_BINARIES:
        shutil.copy2(BIN / name, BIN_DIR / name)
    BUILT.write_text(json.dumps({"commit": commit}), encoding="utf-8")
    print(f"built at {commit[:9]} into {BIN_DIR}")


def stale() -> str | None:
    """Why the binaries are not those of this checkout, or None."""
    missing = [name for name in (*BINARIES, BUILT.name) if not (BIN_DIR / name).exists()]
    if missing:
        return f"not built: {', '.join(missing)} (--build)"
    commit = json.loads(BUILT.read_text(encoding="utf-8"))["commit"]
    changed = git("diff", "--name-only", commit, "--", ".", *NOT_BUILT)
    return f"built at {commit[:9]}, and the sources changed since (--build)" if changed else None


# --- Solution's and the agents' wire -------------------------------------------------------------

def token(key: str, user: str, kind: str) -> str:
    def b64(raw: bytes) -> str:
        return base64.urlsafe_b64encode(raw).rstrip(b"=").decode()
    now = int(time.time())
    head = b64(json.dumps({"alg": "HS256", "typ": "JWT"}).encode())
    body = b64(json.dumps({"sub": user, "role": "Developer", "token_type": kind,
                           "iat": now, "exp": now + 3600}).encode())
    sig = hmac.new(key.encode(), f"{head}.{body}".encode(), hashlib.sha256).digest()
    return f"{head}.{body}.{b64(sig)}"


def zipped(entries: dict[str, bytes]) -> bytes:
    buffer = io.BytesIO()
    with zipfile.ZipFile(buffer, "w", zipfile.ZIP_DEFLATED) as z:
        for name, data in entries.items():
            z.writestr(name, data)
    return buffer.getvalue()


def multipart(fields: dict[str, str], file: bytes) -> tuple[bytes, str]:
    boundary = uuid.uuid4().hex
    parts = [f"--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
             .encode() for name, value in fields.items()]
    parts.append(f"--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; "
                 "filename=\"release.zip\"\r\nContent-Type: application/zip\r\n\r\n".encode())
    return (b"".join([*parts, file, f"\r\n--{boundary}--\r\n".encode()]),
            f"multipart/form-data; boundary={boundary}")


def frames_of(text: str) -> list[dict]:
    """The JSON objects grpcurl printed one after another."""
    decoder, rest, out = json.JSONDecoder(), text.lstrip(), []
    while rest:
        frame, end = decoder.raw_decode(rest)
        out.append(frame)
        rest = rest[end:].lstrip()
    return out


def ws_text(read) -> str:
    """The first text message of a WebSocket's server; `read(n)` gives exactly `n` bytes."""
    message = b""
    while True:
        head, size = read(2)
        code, size = head & 0x0F, size & 0x7F
        if size > 125:
            size = int.from_bytes(read(2 if size == 126 else 8), "big")
        body = read(size)
        if code == 8:
            raise OSError("the socket was closed")
        # Neither a ping nor a pong; a message may come in several frames.
        if code < 8:
            message += body
            if head & 0x80:
                return message.decode()


def fleet_frame(port: int, bearer: str) -> dict:
    """The fleet's state as its console socket sends it: the one place it names its alarms."""
    with socket.create_connection(("127.0.0.1", port), 3) as s, s.makefile("rb") as stream:
        s.settimeout(10)
        key = base64.b64encode(secrets.token_bytes(16)).decode()
        s.sendall((f"GET /ws HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nUpgrade: websocket\r\n"
                   f"Connection: Upgrade\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: {key}\r\n"
                   f"Sec-WebSocket-Protocol: probe.fleet.v1, bearer.{bearer}\r\n\r\n").encode())

        def read(n: int) -> bytes:
            got = stream.read(n)
            if len(got) < n:
                raise OSError("the socket ended")
            return got
        status = stream.readline()
        while stream.readline().strip():
            pass
        if b" 101 " not in status:
            raise OSError(f"the console socket: {status.decode(errors='replace').strip()}")
        return json.loads(ws_text(read))


# The boot mark is replaced on every start of the container, which is a boot of the host, and
# not when the agent alone ends, which is started again as the site's service manager does. A
# fleet its agent leaves behind goes on under the container's init.
HOST_SCRIPT = """\
mkdir -p /host/agent
for mark in /host/agent/*.boot-id; do
  [ -e "$mark" ] && echo 00000000-0000-0000-0000-000000000000 > "$mark"
done
[ -x /host/agent-serve ] || { cp /drill-bin/agent-serve /host/agent-serve && chmod 755 /host/agent-serve; }
while :; do
  /host/agent-serve &
  echo $! > /host/agent.pid
  wait $!
  echo "drill: the agent ended"
  sleep 1
done
"""

# Prints how many fleet processes the host has, five times a second.
PROBE_SCRIPT = """\
while :; do
  n=0
  for p in /proc/[0-9]*/comm; do
    read c < "$p" && [ "$c" = fleet-serve ] && n=$((n+1))
  done 2>/dev/null
  echo $n || exit
  sleep 0.2
done
"""


KILL_FLEET = """\
for p in /proc/[0-9]*; do
  read c < "$p/comm" && [ "$c" = fleet-serve ] && kill -9 "${p#/proc/}"
done 2>/dev/null
true
"""

# A database and what its host may ask of it. It outlives the server it runs, which a rewind needs
# stopped. $FROM is the other host's database.
DB_SCRIPT = f"""\
serve() {{
  docker-entrypoint.sh postgres -c wal_log_hints=on -c wal_sender_timeout=5s -c wal_keep_size=512MB &
}}
rm -f /shared/ask /shared/code
serve
while :; do
  if [ -f /shared/ask ]; then
    case $(cat /shared/ask) in
      stop) su-exec postgres pg_ctl -D {PGDATA} stop -m fast -w > /shared/said 2>&1 ;;
      rewind) su-exec postgres pg_rewind --target-pgdata={PGDATA} --source-server="$FROM" \\
                --write-recovery-conf > /shared/said 2>&1 ;;
      copy) rm -rf {PGDATA}/* && su-exec postgres pg_basebackup -d "$FROM" -D {PGDATA} -R -X stream \\
              --checkpoint=fast > /shared/said 2>&1 ;;
      start) serve
             n=0; until pg_isready -q -h 127.0.0.1 -U probe || [ $n -ge 60 ]; do n=$((n+1)); sleep 1; done
             pg_isready -h 127.0.0.1 -U probe > /shared/said 2>&1 ;;
      *) echo "not a thing to ask" > /shared/said; false ;;
    esac
    echo $? > /shared/code.new
    rm -f /shared/ask
    mv /shared/code.new /shared/code
  fi
  sleep 0.2
done
"""

# The host's side of it: what the fleet's rejoin runs in the place of the database's own tools.
ASK_DB = """\
rm -f /shared/code
echo "$1" > /shared/ask.new
mv /shared/ask.new /shared/ask
while [ ! -f /shared/code ]; do sleep 0.2; done
cat /shared/said
exit "$(cat /shared/code)"
"""


class Relay:
    """Solution's way to one fleet's gRPC, there only while that fleet drives.

    Docker takes a connection to a published port whether or not anything in the container
    listens. A fleet that does not drive listens on none, and Solution tells the one of a pair
    that does by which address takes the connection."""

    def __init__(self, at: int, to: int, drives) -> None:
        self.at, self.to, self.drives = at, to, drives
        self.ended = threading.Event()

    def start(self) -> None:
        threading.Thread(target=self._run, daemon=True).start()

    def _run(self) -> None:
        listener = None
        while not self.ended.is_set():
            if not self.drives():
                if listener:
                    listener.close()
                    listener = None
                self.ended.wait(0.1)
                continue
            if listener is None:
                listener = socket.create_server(("127.0.0.1", self.at))
                listener.settimeout(0.2)
            try:
                near, _ = listener.accept()
            except OSError:
                continue
            try:
                far = socket.create_connection(("127.0.0.1", self.to), 3)
            except OSError:
                near.close()
                continue
            far.settimeout(None)
            near.settimeout(None)
            for a, b in ((near, far), (far, near)):
                threading.Thread(target=self._pump, args=(a, b), daemon=True).start()
        if listener:
            listener.close()

    @staticmethod
    def _pump(a: socket.socket, b: socket.socket) -> None:
        try:
            while data := a.recv(65536):
                b.sendall(data)
        except OSError:
            pass
        for end in (a, b):
            try:
                end.shutdown(socket.SHUT_RDWR)
            except OSError:
                pass


class Commits:
    """Commits on one database, one after another in one session, each timed from this side.

    Nothing waits for one that hangs: `longest` counts the one under way by how long it has been."""

    def __init__(self, node: str) -> None:
        self.ended: list[tuple[float, float]] = []
        self.under_way: float | None = None
        self.stopped = threading.Event()
        self.session = subprocess.Popen(
            ["docker", "exec", "-i", node, "psql", "-U", "probe", "-d", LEDGER, "-v",
             "ON_ERROR_STOP=1", "-q"], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL, text=True)
        threading.Thread(target=self._run, daemon=True).start()

    def _run(self) -> None:
        try:
            while not self.stopped.is_set():
                self.under_way = begun = time.monotonic()
                # The echo is a process of its own: what psql prints itself may stay in its buffer.
                self.session.stdin.write("INSERT INTO drill(tag) VALUES (gen_random_uuid()::text);\n"
                                         "\\! echo done\n")
                self.session.stdin.flush()
                if not self.session.stdout.readline():
                    break
                self.ended.append((begun, time.monotonic()))
                self.under_way = None
                self.stopped.wait(0.05)
        except (OSError, ValueError):
            pass

    def longest(self, since: float) -> float | None:
        return longest_commit(list(self.ended), self.under_way, since, time.monotonic())

    def stop(self) -> None:
        self.stopped.set()
        self.session.kill()


class Watch:
    """Reads both fleets every `SAMPLE_EVERY` seconds, for as long as the drill runs."""

    def __init__(self, bearer) -> None:
        self.bearer = bearer
        self.samples: list[Sample] = []
        self.status: dict[str, dict | None] = dict.fromkeys(SIDES)
        self.powered = dict.fromkeys(SIDES, False)
        self.probed: dict[str, tuple[float, int]] = {}
        self.ended = threading.Event()
        self.probes: dict[str, subprocess.Popen] = {}

    def start(self) -> None:
        for side in SIDES:
            threading.Thread(target=self._probe, args=(side,), daemon=True).start()
        threading.Thread(target=self._read, daemon=True).start()

    def stop(self) -> None:
        self.ended.set()
        for probe in list(self.probes.values()):
            probe.kill()

    def _probe(self, side: str) -> None:
        while not self.ended.is_set():
            if self.powered[side]:
                probe = subprocess.Popen(["docker", "exec", HOST[side], "sh", "-c", PROBE_SCRIPT],
                                         stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
                                         stdin=subprocess.DEVNULL, text=True)
                self.probes[side] = probe
                for line in probe.stdout:
                    if line.strip().isdigit():
                        self.probed[side] = (time.monotonic(), int(line))
                probe.wait()
            self.ended.wait(0.3)

    def _ask(self, side: str) -> dict | None:
        if not self.powered[side]:
            return None
        request = urllib.request.Request(f"http://127.0.0.1:{PORTS[side]['http']}/status",
                                         headers={"Authorization": f"Bearer {self.bearer()}"})
        try:
            with urllib.request.urlopen(request, timeout=0.5) as answer:
                return json.loads(answer.read())
        except (OSError, ValueError):
            return None

    def _read(self) -> None:
        with ThreadPoolExecutor(2) as pool:
            while not self.ended.is_set():
                began = time.monotonic()
                said = dict(zip(SIDES, pool.map(self._ask, SIDES)))
                now, powered, procs = time.monotonic(), dict(self.powered), {}
                for side in SIDES:
                    at, count = self.probed.get(side, (0.0, 0))
                    procs[side] = count if powered[side] and now - at < PROBE_FRESH else None
                stand = {side: stands((said[side] or {}).get("phase"), procs[side], powered[side])
                         for side in SIDES}
                self.status = said
                self.samples.append(Sample(now, stand, procs))
                self.ended.wait(max(0.0, SAMPLE_EVERY - (time.monotonic() - began)))

    def now(self) -> dict[str, str]:
        return self.samples[-1].stand if self.samples else dict.fromkeys(SIDES, "unread")

    def running(self) -> dict[str, dict | None]:
        return {side: (self.status[side] or {}).get("pair_settings") for side in SIDES}

    def run_of(self, side: str) -> str | None:
        """The run of the fleet of `side`, which another start of it does not share."""
        return (self.status[side] or {}).get("epoch")

    def since(self, at: float) -> list[Sample]:
        return [s for s in self.samples if s.at >= at]


@dataclass
class Scene:
    """One scene's steps as they are judged."""

    name: str
    note: object
    steps: list[tuple[str, str, str]] = field(default_factory=list)
    # From when to when the scene itself had both drive.
    both_from: float = float("inf")
    both_to: float = float("inf")

    def judge(self, step: str, judged: tuple[str, str]) -> bool:
        verdict, detail = judged
        self.steps.append((step, verdict, detail))
        self.note(f"{verdict} {self.name} {step}: {detail}")
        return verdict == PASS

    def expect(self, step: str, holds: object, detail: str) -> bool:
        return self.judge(step, (PASS if holds else FAIL, detail))

    def apart(self, samples: list[Sample]) -> list[Sample]:
        """The `samples` in which nothing but a fault could have both drive."""
        return [x for x in samples if not self.both_from <= x.at <= self.both_to]

    def ends_the_run(self) -> list[str]:
        return [step for step, verdict, _ in self.steps if verdict == FAIL and step in ENDS_THE_RUN]

    def skip(self, why: str, *steps: str) -> None:
        """Steps that cannot be seen as an earlier one did not come out."""
        for step in steps:
            self.judge(step, (UNREACHED, why))


class Drill:
    """The two hosts, Solution and what is done to them."""

    def __init__(self, short: bool, bind: str) -> None:
        self.short, self.bind = short, bind
        self.run_dir = ROOT / time.strftime("%Y%m%d-%H%M%S")
        self.work = self.run_dir / f"{PREFIX}work"
        self.h = Harness(self.run_dir, events_file=True, sep=": ")
        self.wait = self.h.wait
        self.db = DbNodes(NODE, LEDGER)
        self.key = secrets.token_hex(32)
        self.hidden = [self.key]
        self.user = ""
        self.owner: dict[str, str] = {}
        self.install: dict[str, str] = {}
        self.package = self.version = self.solution = self.pair_id = self.public_key = ""
        self.signing_key = REPO / "storages" / "local-stack" / "ota-signing.key"
        self.watch = Watch(lambda: token(self.key, self.user or str(uuid.uuid4()), "fleet_access"))
        self.relays = [Relay(RELAYED[side], PORTS[side]["grpc"],
                             lambda side=side: self.watch.now()[side] == "active") for side in SIDES]
        self.guard: subprocess.Popen | None = None
        self.verdicts: dict[str, str] = {}
        self.scenes: list[Scene] = []
        self.linked = True

    def note(self, message: str) -> None:
        self.h.note(redacted(message, self.hidden))

    # Solution

    def api(self, method: str, path: str, body: dict | None = None, *, raw: bytes | None = None,
            kind: str = "application/json", timeout: float = 90) -> tuple[int, dict | list]:
        data = raw if raw is not None else None if body is None else json.dumps(body).encode()
        request = urllib.request.Request(
            f"http://127.0.0.1:{SOLUTION_HTTP}/api/v1{path}", data=data, method=method, headers={
                "Authorization": f"Bearer {token(self.key, self.user, 'access')}",
                "Content-Type": kind})
        try:
            with urllib.request.urlopen(request, timeout=timeout) as answer:
                status, text = answer.status, answer.read().decode()
        except urllib.error.HTTPError as e:
            status, text = e.code, e.read().decode(errors="replace")
        try:
            return status, json.loads(text) if text else {}
        except ValueError:
            return status, {"text": text[:500]}

    def must(self, method: str, path: str, body: dict | None = None, **options) -> dict | list:
        return self.done(f"{method} {path}", self.api(method, path, body, **options))

    @staticmethod
    def done(what: str, answered: tuple[int, dict | list]) -> dict | list:
        status, answer = answered
        if status >= 300:
            raise RuntimeError(f"{what}: {status} {json.dumps(answer)[:600]}")
        return answer

    def sql(self, query: str) -> str:
        out = subprocess.run(["docker", "exec", SOLUTION_PG, "psql", "-U", "probe", "-d",
                              owned_db(SOLUTION_DB), "-v", "ON_ERROR_STOP=1", "-tAc", query],
                             capture_output=True, text=True, encoding="utf-8", errors="replace")
        if out.returncode != 0:
            raise RuntimeError(f"the drill's Solution database: {out.stderr.strip()[-300:]}")
        return out.stdout.strip()

    def pair(self) -> dict:
        return self.must("GET", f"/fleet-pairs/{self.pair_id}")

    def save(self, settings: dict) -> None:
        self.note(f"save {settings}")
        self.must("PUT", f"/fleet-pairs/{self.pair_id}/settings", settings)

    def control(self, side: str, verb: str, seen_stopped: str | None = None) -> tuple[int, dict]:
        said = [self.install[seen_stopped]] if seen_stopped else []
        self.note(f"{verb} the fleet on {side}" + (
            f", saying that the one on {seen_stopped} was seen stopped" if said else ""))
        return self.api("POST", f"/sw-instances/{self.install[side]}/control",
                        {"verb": verb, "confirmed_stopped": said})

    def put(self, side: str) -> tuple[int, dict]:
        """Installs the version there is on the host of `side`, as the screen does."""
        self.note(f"install on {side}")
        return self.api("POST", f"/sw-instances/{self.install[side]}/install",
                        {"package_id": self.package, "version": self.version}, timeout=300)

    def set_installs(self, main: str, backup: str | None) -> None:
        self.note(f"the solution names main {main}, backup {backup}")
        self.must("PUT", f"/solutions/{self.solution}/fleet", {
            "fleet_sw_instance_id": self.install[main],
            "fleet_backup_sw_instance_id": self.install[backup] if backup else None})

    # Agents

    def agent(self, side: str, method: str, body: dict, timeout: int = 10) -> list[dict]:
        """Calls the agent of `side`. The body goes in by stdin and the owner token by the
        environment: a command line is readable by every program of this machine."""
        owner = self.owner.get(side)
        header = ["-expand-headers", "-H", "probe-owner-token: ${PAIR_DRILL_OWNER}"] if owner else []
        out = subprocess.run(
            ["grpcurl", "-plaintext", "-max-time", str(timeout), *header, "-import-path",
             str(REPO / "proto"), "-proto", "agent.proto", "-d", "@",
             f"127.0.0.1:{PORTS[side]['control']}", f"probe.agent.AgentControlService/{method}"],
            input=json.dumps(body), capture_output=True, text=True, encoding="utf-8",
            errors="replace", timeout=timeout + 10,
            env={**os.environ, "PAIR_DRILL_OWNER": owner or ""})
        if out.returncode != 0:
            raise RuntimeError(f"{method} on agent {side}: {out.stderr.strip()[-500:]}")
        return frames_of(out.stdout)

    def managed(self, side: str) -> dict | None:
        """What the agent of `side` says of its fleet; None when it does not answer."""
        try:
            answer = self.agent(side, "GetStatus", {})
        except (RuntimeError, ValueError, subprocess.TimeoutExpired):
            return None
        rows = answer[0].get("managed", []) if answer else []
        return next((r for r in rows if r.get("packageName") == FLEET_PACKAGE), {})

    def awaits(self, side: str) -> bool:
        return bool((self.managed(side) or {}).get("awaitsStart"))

    def wait_over(self, side: str) -> bool:
        """Whether the agent of `side` answers, and that its fleet waits for no start."""
        said = self.managed(side)
        return bool(said) and not said.get("awaitsStart")

    def host_log(self, side: str) -> str:
        out = subprocess.run(["docker", "logs", HOST[side]], stdout=subprocess.PIPE,
                             stderr=subprocess.STDOUT, text=True, encoding="utf-8",
                             errors="replace").stdout
        return re.sub(r"\x1b\[[0-9;]*m", "", out)

    def last_word(self, side: str) -> str:
        said = [line for line in self.host_log(side).splitlines() if line.startswith("fleet: ")]
        return said[-1] if said else "the fleet said nothing"

    def end_agent(self, side: str) -> None:
        """Ends the agent of `side` alone; the host starts it again."""
        docker("exec", HOST[side], "sh", "-c", "kill -9 $(cat /host/agent.pid)")
        self.note(f"the agent of {side} ended; its host starts it again")

    def answers(self, side: str, does: bool) -> None:
        """Holds the agent of `side` still, so that it neither answers nor reports, or lets it go
        on. Its fleet runs on either way."""
        docker("exec", HOST[side], "sh", "-c",
               f"kill -{'CONT' if does else 'STOP'} $(cat /host/agent.pid)")
        self.note(f"the agent of {side} {'goes on' if does else 'is held still: its fleet runs on'}")

    # Orders

    def submit(self, side: str, name: str, place: str, timeout: float) -> str:
        """Sends order `name` to the fleet of `side`: `taken`, `refused` or `unanswered`. The same
        name sent again is the same order to the fleet."""
        order = {"order_source": "MES", "kind": "ORDER_KIND_MOVE", "dest_zone_id": place,
                 "envelope": {"message_id": str(uuid.uuid4()), "correlation_id": name}}
        answer = self.order_service(side, "SubmitOrder", order, timeout)
        return "unanswered" if answer is None else "taken" if answer.get("success") else "refused"

    def order_service(self, side: str, method: str, body: dict, timeout: float) -> dict | None:
        """Calls the order service of `side`; None when it gave no answer."""
        try:
            out = subprocess.run(
                ["grpcurl", "-plaintext", "-max-time", f"{max(timeout, 1):.0f}", "-import-path",
                 str(REPO / "proto"), "-proto", "order.proto", "-d", "@",
                 f"127.0.0.1:{PORTS[side]['grpc']}", f"probe.order.OrderService/{method}"],
                input=json.dumps(body), capture_output=True, text=True, encoding="utf-8",
                errors="replace", timeout=timeout + 5)
            return json.loads(out.stdout) if out.returncode == 0 else None
        except (subprocess.TimeoutExpired, ValueError):
            return None

    def place(self, side: str, place: str, within: float = TAKEN_LIMIT) -> str | None:
        """Sends one order until the fleet of `side` takes it, as an upstream does; its name, or
        None when it was not taken within `within` seconds."""
        name, ends = f"pair-{uuid.uuid4().hex[:12]}", time.monotonic() + within
        while (left := ends - time.monotonic()) > 0:
            if self.submit(side, name, place, min(left, 10)) == "taken":
                self.note(f"order {name} to {place} taken by {side}")
                return name
            time.sleep(0.5)
        return None

    def ended(self, side: str, name: str) -> str:
        """The state order `name` is in once it completed, or after `ENDED_LIMIT`."""
        state = "unknown"

        def completed() -> bool:
            nonlocal state
            answer = self.order_service(side, "GetOrderStatus", {"order_id": name}, 5)
            state = (answer or {}).get("state", state)
            return state == "ORDER_COMPLETED"
        self.wait(completed, ENDED_LIMIT, 1)
        return state

    def orders_on(self, side: str) -> set[str] | None:
        """The orders in the ledger of `side`, by the names they were sent under."""
        said = self.db.try_sql(side, "SELECT external_id FROM ledger.orders")
        return None if said is None else set(said.split())

    def list_of(self, side: str) -> str | None:
        """The standbys the commits of `side` wait for, as its database has them."""
        return self.db.try_sql(side, "SHOW synchronous_standby_names")

    def alarms(self, side: str) -> set[str] | None:
        try:
            frame = fleet_frame(PORTS[side]["http"], token(self.key, self.user, "fleet_access"))
            return {alarm["code"] for alarm in frame["alarms"]}
        except (OSError, ValueError, KeyError):
            return None

    def says(self, side: str, code: str, within: float = 30) -> tuple[str, str]:
        self.wait(lambda: code in (self.alarms(side) or ()), within, 1)
        return judge_says(code, self.alarms(side))

    def alarms_until(self, over: threading.Event, side: str, reads: list[set[str] | None]) -> None:
        while not over.is_set():
            reads.append(self.alarms(side))
            over.wait(1)

    def history(self, side: str) -> list[dict] | None:
        """The latest of the fleet's own history, where an alarm told once is found by its code."""
        bearer = token(self.key, self.user, "fleet_access")
        request = urllib.request.Request(
            f"http://127.0.0.1:{PORTS[side]['http']}/timeline/list?limit=500",
            headers={"Authorization": f"Bearer {bearer}"})
        try:
            with urllib.request.urlopen(request, timeout=5) as answer:
                return json.loads(answer.read())["rows"]
        except (OSError, ValueError, KeyError):
            return None

    def host_clock(self, side: str) -> int:
        """The time on the host of `side`, ms: the containers' clock is not this machine's."""
        return int(docker("exec", HOST[side], "date", "+%s%3N"))

    def moved(self, side: str, since_ms: int, there: str) -> tuple[str, str]:
        def judged() -> tuple[str, str]:
            return judge_moved(self.history(side), since_ms, HOST[side], HOST[there])
        self.wait(lambda: judged()[0] == PASS, 30, 1)
        return judged()

    def drives(self, side: str, within: float = 90) -> bool:
        return bool(self.wait(lambda: self.watch.now()[side] == "active", within))

    def killed(self, side: str) -> str | None:
        """Kills the fleet's process on `side`, which its agent starts again; the run it was."""
        run = self.watch.run_of(side)
        docker("exec", HOST[side], "sh", "-c", KILL_FLEET)
        self.note(f"the fleet's process on {side} killed; its agent answers")
        return run

    def drives_again(self, side: str, before: str | None) -> tuple[str, str]:
        self.wait(lambda: self.watch.now()[side] == "active"
                  and self.watch.run_of(side) not in (None, before), 90)
        return judge_again(before, self.watch.run_of(side), self.watch.now()[side])

    # Hosts

    @staticmethod
    def source(at: str, side: str) -> str:
        """How the database of `side` follows the one of `at`."""
        return (f"host={ON_LINK[at]} user=probe password=probe "
                f"application_name=fleet_{side.lower()}")

    def run_db(self, side: str) -> None:
        other = "B" if side == "A" else "A"
        docker("run", "-d", "--init", "--name", owned(NODE[side]), "--label", f"{LABEL}=1",
               "--network", SITE, "-e", "POSTGRES_USER=probe", "-e", "POSTGRES_PASSWORD=probe",
               "-e", f"POSTGRES_DB={LEDGER}",
               "-e", f"FROM={self.source(other, side)} dbname={LEDGER}",
               "-v", f"{NODE[side]}:{PGDATA}", "-v", f"{SHARED[side]}:/shared",
               DB_IMAGE, "sh", "-c", DB_SCRIPT)
        docker("network", "connect", "--alias", ON_LINK[side], LINK, NODE[side])

    def run_host(self, side: str, public_key: str) -> None:
        ports = PORTS[side]
        publish = [f"127.0.0.1:{ports[n]}:{ports[n]}" for n in ("control", "grpc", "http")]
        publish.append(f"127.0.0.1:{ports['discovery']}:{ports['discovery']}/udp")
        env = {"PROBE_AGENT_DATA_DIR": "/host/agent",
               "PROBE_AGENT_CONTROL_ADDR": f"0.0.0.0:{ports['control']}",
               "PROBE_AGENT_DISCOVERY_PORT": str(ports["discovery"]),
               "PROBE_AGENT_REPORT_URL": f"http://host.docker.internal:{SOLUTION_AGENTS}",
               "OTA_PUBLIC_KEY": public_key, "RUST_LOG": "info"}
        docker("volume", "create", "--label", f"{LABEL}=1", HOST[side])
        self.watch.powered[side] = True
        docker("run", "-d", "--init", "--name", owned(HOST[side]), "--hostname", HOST[side],
               "--label", f"{LABEL}=1", "--network", SITE,
               "--add-host", "host.docker.internal:host-gateway",
               *[a for p in publish for a in ("-p", p)],
               *[a for k, v in env.items() for a in ("-e", f"{k}={v}")],
               "-v", f"{HOST[side]}:/host", "-v", f"{SHARED[side]}:/shared",
               "-v", f"{BIN_DIR}:/drill-bin:ro",
               HOST_IMAGE, "sh", "-c", HOST_SCRIPT)

    def power_off(self, *sides: str) -> None:
        docker("kill", *[owned(n) for side in sides for n in (HOST[side], NODE[side])])
        for side in sides:
            self.watch.powered[side] = False
        self.note(f"power cut (docker kill): {' and '.join(sides)}, each with its database")

    def power_on(self, *sides: str) -> None:
        for side in sides:
            docker("start", NODE[side])
            self.watch.powered[side] = True
            docker("start", HOST[side])
            self.note(f"power back on {side}; the boot is simulated by its boot mark")

    def link(self, up: bool) -> None:
        """Joins or parts the two databases; each host still reaches its own."""
        if up == self.linked:
            return
        if up:
            docker("network", "connect", "--alias", ON_LINK["B"], LINK, NODE["B"])
        else:
            docker("network", "disconnect", "-f", LINK, NODE["B"])
        self.linked = up
        self.note(f"the link between the databases is {'up' if up else 'cut'}")

    def streams(self, side: str = "B") -> bool:
        """Whether the database of `side` follows the other one."""
        return f"fleet_{side.lower()}" in (self.db.try_sql(
            "A" if side == "B" else "B", "SELECT string_agg(application_name, ',') FROM "
            "pg_stat_replication WHERE state = 'streaming'") or "")

    def copy_a_to_b(self) -> None:
        """Makes B's database a streaming copy of A's, whatever it held."""
        source = self.source("A", "B")
        remove("container", NODE["B"])
        remove("volume", NODE["B"])
        docker("volume", "create", "--label", f"{LABEL}=1", NODE["B"])
        script = (f"chown postgres:postgres {PGDATA} && chmod 700 {PGDATA} && "
                  f"su-exec postgres pg_basebackup -d '{source}' -D {PGDATA} -R -X stream "
                  f"--checkpoint=fast && echo \"primary_conninfo = '{source}'\" "
                  f">> {PGDATA}/postgresql.auto.conf")
        docker("run", "--rm", "--name", f"{PREFIX}copy", "--label", f"{LABEL}=1", "--network",
               LINK, "-v", f"{NODE['B']}:{PGDATA}", DB_IMAGE, "sh", "-c", script)
        self.run_db("B")
        if not self.wait(self.streams, 60, 0.5):
            raise RuntimeError("B's database does not stream from A's")
        self.note("B's database is a streaming copy of A's")

    # Setting up

    def check_ground(self) -> list[str]:
        """What keeps the drill from starting, looked at before anything is made."""
        problems = [why for why in [stale()] if why]
        if not shutil.which("grpcurl"):
            problems.append("grpcurl is not on PATH")
        try:
            problems += [f"left from an earlier run: {kind} {name} (--clean removes it)"
                         for kind, name in left_over()]
            problems += [f"no image {image}" for image in (HOST_IMAGE, DB_IMAGE)
                         if not docker("image", "ls", "-q", image)]
        except (RuntimeError, OSError) as e:
            problems.append(f"the data tier does not answer: {e}")
        wanted = [(p, socket.SOCK_STREAM) for p in (SOLUTION_HTTP, SOLUTION_AGENTS, SOLUTION_FLEETS)]
        wanted += [(port, socket.SOCK_STREAM) for port in RELAYED.values()]
        for ports in PORTS.values():
            wanted += [(port, socket.SOCK_DGRAM if name == "discovery" else socket.SOCK_STREAM)
                       for name, port in ports.items()]
        for port, kind in wanted:
            with socket.socket(socket.AF_INET, kind) as s:
                try:
                    s.bind(("127.0.0.1", port))
                except OSError as e:
                    problems.append(f"port {port} cannot be used: {e}")
        return problems

    def tell_guard(self, order: str) -> None:
        if self.guard and self.guard.stdin:
            try:
                self.guard.stdin.write(order + "\n")
                self.guard.stdin.flush()
            except OSError:
                self.note("the guard is gone: --clean is needed if this run is killed")

    def signing(self, *args: str) -> str:
        return subprocess.run([str(BIN_DIR / "solution-sign-package.exe"), *args], check=True,
                              capture_output=True, text=True).stdout.strip()

    def start_solution(self, public_key: str) -> None:
        admin_sql(f'CREATE DATABASE "{owned_db(SOLUTION_DB)}"')
        self.public_key = public_key
        self.launch_solution()
        self.user = self.sql("SELECT id FROM users WHERE role = 'Developer' LIMIT 1")
        if not self.user:
            raise RuntimeError("Solution seeded no developer account")

    def launch_solution(self) -> None:
        env = {"DATABASE_URL": f"postgresql://probe:probe@127.0.0.1:5432/{SOLUTION_DB}",
               "BIND_ADDR": f"{self.bind}:{SOLUTION_HTTP}",
               "SOLUTION_AGENT_GRPC_ADDR": f"{self.bind}:{SOLUTION_AGENTS}",
               "SOLUTION_FLEET_GRPC_ADDR": f"{self.bind}:{SOLUTION_FLEETS}",
               "OTA_PUBLIC_KEY": self.public_key, "OTA_STORAGE_ROOT": str(self.work / "ota"),
               "MAP_STORAGE_ROOT": str(self.work / "map"), "JWT_SECRET": self.key,
               "PROBE_AGENT_DISCOVERY_MDNS": "0", "RUST_LOG": "info"}
        if (REPO / "client" / "dist" / "index.html").is_file():
            env["PROBE_CONSOLE_DIR"] = str(REPO / "client" / "dist")
        mark = self.h.mark("solution")
        self.h.launch("solution", BIN_DIR / "solution-serve.exe", env)
        self.tell_guard(f"solution {self.h.procs['solution'].pid}")
        if not self.wait(lambda: self.h.saw("solution", "Solution server listening", mark), 90, 0.5):
            raise RuntimeError("Solution did not come up: see solution.log")

    def release(self, name: str, entries: dict[str, bytes]) -> tuple[str, str, str]:
        """Registers a Linux build of a new package: its package, release and artifact ids."""
        artifact = zipped(entries)
        path = self.work / "artifact.zip"
        path.write_bytes(artifact)
        said = self.signing("sign", "--key", str(self.signing_key), str(path))
        signature = next(line.split(":", 1)[1].strip() for line in said.splitlines()
                         if line.startswith("signature:"))
        package = self.must("POST", "/sw-packages", {"name": name, "target_device_type": "server"})
        body, kind = multipart({"package_id": package["id"], "version": self.version, "os": "linux",
                                "signature": signature}, artifact)
        made = self.must("POST", "/sw-releases", raw=body, kind=kind, timeout=300)
        self.note(f"release {name} {self.version} registered ({len(artifact) // 2**20} MiB)")
        return package["id"], made["id"], made["artifacts"][0]["id"]

    def fleet_values(self, side: str) -> dict[str, str]:
        """The values a site gives its fleet with the first install; none is of a pair's
        settings, which only Solution sends."""
        other = "B" if side == "A" else "A"
        return {
            "JWT_SECRET": self.key,
            "FLEET_PACKAGE_NAME": FLEET_PACKAGE,
            "FLEET_SOLUTION_SIGNAL_ADDR": f"host.docker.internal:{SOLUTION_FLEETS}",
            "FLEET_LEDGER_DATABASE_URL": f"postgresql://probe:probe@{NODE[side]}:5432/{LEDGER}",
            "FLEET_GRPC_ADDR": f"0.0.0.0:{PORTS[side]['grpc']}",
            "FLEET_HTTP_ADDR": f"0.0.0.0:{PORTS[side]['http']}",
            "FLEET_PEER_ADDR": f"127.0.0.1:{PEER_PORT}",
            "FLEET_PAIR_ADDR": f"0.0.0.0:{BEAT_PORT}",
            "FLEET_PAIR_PEERS": f"{HOST[other]}:{BEAT_PORT}",
            "FLEET_NEW_PLACE_WAIT_S": "3",
            # A path within the release, which is what the agent starts the fleet in.
            "WORLD_IR_PATH": WORLD.name,
            "FLEET_STUB_ROBOTS": "1",
            "FLEET_DB_DATA_DIR": PGDATA,
            **{f"FLEET_DB_{name}": json.dumps(["sh", "-c", ASK_DB, "ask-db", verb]) for name, verb in (
                ("STOP", "stop"), ("START", "start"), ("REWIND", "rewind"), ("BASEBACKUP", "copy"))},
            "REWIND_DIR": "/host/rewind",
            "RUST_LOG": "info",
        }

    def enrol(self, side: str, agent_release: str) -> str:
        """Has Solution discover and approve the agent of `side`: its row."""
        def found() -> dict | None:
            status, seen = self.api("POST", "/agent-discovery/scan", {
                "targets": ["127.0.0.1"], "port": PORTS[side]["discovery"], "mdns": False,
                "window_ms": 1000})
            if status != 200:
                return None
            return next((c for c in seen if c["control_port"] == PORTS[side]["control"]), None)
        candidate = self.wait(found, 40, 1)
        if not candidate:
            raise RuntimeError(f"Solution did not discover the agent of {side} over UDP")
        if candidate["host_name"] != HOST[side]:
            raise RuntimeError(f"the agent of {side} calls its host {candidate['host_name']}")
        row = self.must("POST", f"/agent-discovery/candidates/{candidate['agent_id']}/approve",
                        {"release_id": agent_release, "host_kind": "Server"})["id"]
        self.owner[side] = self.sql(f"SELECT agent_owner_token FROM sw_instances WHERE id = '{row}'")
        if not self.owner[side]:
            raise RuntimeError(f"the agent of {side} did not enrol with Solution")
        self.hidden.append(self.owner[side])
        return row

    def first_install(self, side: str, artifact: str, agent_row: str) -> None:
        """The site's first install, which gives the host its values: no screen does that."""
        failed = [f["errorMessage"] for f in self.agent(side, "Stage", {"release_id": artifact}, 300)
                  if f.get("errorMessage")]
        frames = [] if failed else self.agent(side, "Install", {
            "release_id": artifact, "instance_config": self.fleet_values(side),
            "safety_basis": "SAFETY_BASIS_HUMAN_AT_SITE"}, 180)
        last = frames[-1] if frames else {}
        if last.get("state") != "INSTALL_COMPLETED":
            raise RuntimeError(f"the first install on {side}: {failed or json.dumps(last)}")
        self.install[side] = self.must("POST", "/sw-instances", {
            "artifact_id": artifact, "host_name": HOST[side], "agent_instance_id": agent_row,
            "source": "Manual", "state": "Running",
            "service_url": f"http://127.0.0.1:{RELAYED[side]}",
            "console_url": f"ws://127.0.0.1:{PORTS[side]['http']}/ws"})["id"]
        self.note(f"fleet installed on {side} ({self.install[side]})")

    def set_up(self) -> None:
        """Brings both hosts to where a site is before it turns redundancy on: A's fleet runs
        alone, B's is stopped, and a draft solution names the two."""
        self.work.mkdir(parents=True)
        self.guard = start_guard(self.run_dir / "guard.log")
        self.version = time.strftime("0.%Y%m%d.%H%M%S")
        # The development stack's key, if there is one: it signs only what this drill registers
        # with a Solution of its own.
        if not self.signing_key.exists():
            self.signing_key = self.work / "signing.key"
            self.signing("keygen", "--out", str(self.signing_key))
        public_key = self.signing("public", "--key", str(self.signing_key))

        for network in (SITE, LINK):
            docker("network", "create", "--label", f"{LABEL}=1", owned(network))
        for side in SIDES:
            for volume in (NODE[side], SHARED[side]):
                docker("volume", "create", "--label", f"{LABEL}=1", owned(volume))
            self.run_db(side)
        if not self.wait(lambda: all(self.db.tcp_ready(side) for side in SIDES), 90, 0.5):
            raise RuntimeError("the databases did not come up")
        docker("exec", NODE["A"], "sh", "-c",
               f"echo 'host replication all all scram-sha-256' >> {PGDATA}/pg_hba.conf")
        self.db.sql("A", "SELECT pg_reload_conf()")
        self.db.sql("A", "CREATE TABLE drill (tag text PRIMARY KEY)")

        self.start_solution(public_key)
        for side in SIDES:
            self.run_host(side, public_key)
        self.watch.start()
        for relay in self.relays:
            relay.start()
        for port in (SOLUTION_AGENTS, SOLUTION_FLEETS):
            reach = ["docker", "exec", HOST["A"], "timeout", "3", "bash", "-c",
                     f"</dev/tcp/host.docker.internal/{port}"]
            if not self.wait(lambda cmd=reach: subprocess.run(
                    cmd, capture_output=True).returncode == 0, 15, 1):
                raise RuntimeError(f"a container does not reach Solution's port {port}, which "
                                   f"listens on {self.bind} (try --bind 0.0.0.0)")

        _, agent_release, agent_build = self.release(AGENT_PACKAGE, {"readme.txt": b"the drill's agent\n"})
        manifest = {"schema_version": 1, "package_name": FLEET_PACKAGE,
                    "executable": "fleet-serve", "peer_port": PEER_PORT, "stop_grace_secs": 10}
        self.package, _, artifact = self.release(FLEET_PACKAGE, {
            "probe-manifest.json": json.dumps(manifest).encode(),
            WORLD.name: WORLD.read_bytes(),
            "fleet-serve": (BIN_DIR / "fleet-serve").read_bytes()})
        for side in SIDES:
            self.first_install(side, artifact, self.enrol(side, agent_release))
        # Each fleet has run alone on a database of its own until now; from here B's is a copy.
        self.stop_fleet("B")
        self.copy_a_to_b()
        world = self.must("POST", "/maps", {"name": "pair drill"})
        # A solution started as a simulation names two simulators. Nothing runs behind these.
        simulator = self.must("POST", "/sw-instances", {
            "artifact_id": agent_build, "host_name": f"{PREFIX}simulators"})["id"]
        self.solution = self.must("POST", "/solutions", {
            "name": "pair drill", "map_id": world["id"], "environment_profile": "SIMULATION",
            "sim_order_sw_instance_id": simulator, "sim_robot_sw_instance_id": simulator,
            "fleet_sw_instance_id": self.install["A"],
            "fleet_backup_sw_instance_id": self.install["B"]})["id"]
        self.pair_id = self.sql("SELECT id FROM fleet_pairs "
                                f"WHERE main_install_id = '{self.install['A']}'")
        for side in SIDES:
            self.must("PUT", f"/sw-instances/{self.install[side]}/autostart", {"enabled": True})
        self.until("A", "active", 60)
        self.until("B", "absent", 15)
        self.note(f"set up: pair {self.pair_id}, {HOST['A']} runs alone, {HOST['B']} is stopped")

    # Bringing the pair to where a scene begins

    def until(self, side: str, stand: str, within: float) -> None:
        if not self.wait(lambda: self.watch.now()[side] == stand, within):
            raise RuntimeError(f"the fleet on {side} is {self.watch.now()[side]}, "
                               f"not {stand}, after {within:.0f} s")

    def stop_fleet(self, side: str) -> None:
        """Stops the fleet of `side`; one that waits to be started is told to stay down."""
        def down() -> bool:
            said = self.managed(side)
            return bool(said) and not said.get("awaitsStart") and not said.get("busyWith") \
                and said.get("state") != "SOFTWARE_RUNNING" and self.watch.now()[side] == "absent"
        for _ in range(3):
            if down():
                return
            self.control(side, "Stop")
            self.wait(down, 20, 0.5)
        if not down():
            # Work under way holds an ordinary stop, and here nothing hangs on that work.
            self.note(f"force-stop the fleet on {side}")
            self.api("POST", f"/sw-instances/{self.install[side]}/force-stop")
            if not self.wait(down, 20, 0.5):
                raise RuntimeError(f"the fleet on {side} does not stop: {self.managed(side)}")

    def start_again(self) -> None:
        """Both hosts up, both fleets stopped, B's database a copy of A's and the pair's lease
        as of a new pair, no solution running and no order left. The lease, the solution and the
        orders are put back in the drill's databases, not by the product: a scene must not
        begin with what the one before it left."""
        self.link(True)
        down = [side for side in SIDES if not self.watch.powered[side]]
        if down:
            self.power_on(*down)
        docker("start", *NODE.values())
        if not self.wait(lambda: all(self.managed(side) is not None for side in SIDES)
                         and all(self.db.tcp_ready(side) for side in SIDES), 60, 1):
            raise RuntimeError("the two hosts do not answer")
        self.stop_fleet("B")
        self.stop_fleet("A")
        if self.db.sql("A", "SELECT pg_is_in_recovery()") == "t":
            self.note("A's database followed B's: made the primary by the drill")
            self.db.sql("A", "SELECT pg_promote()")
        self.db.sql("A", "ALTER SYSTEM RESET synchronous_standby_names")
        self.db.sql("A", "SELECT pg_reload_conf()")
        self.db.sql("A", "TRUNCATE ledger.orders, ledger.fleet_state CASCADE")
        self.sql("UPDATE solutions SET state = 'Stopped'")
        if self.db.try_sql("B", "SELECT pg_is_in_recovery()") != "t" \
                or not self.wait(self.streams, 10, 0.5):
            self.copy_a_to_b()
        self.sql("UPDATE fleet_pairs SET holder_epoch = NULL, holder_host = NULL, generation = 0, "
                 "standby_db = 'unknown', lease_db = 'pending', lease_timeline = NULL")
        # A generation counted again would find the events of the one that had its number.
        self.sql("DELETE FROM fleet_pair_events")
        if self.sql("SELECT count(*) FROM information_schema.columns WHERE table_name = "
                    "'fleet_pairs' AND column_name = 'alone_install_id'") == "1":
            self.sql("UPDATE fleet_pairs SET alone_install_id = NULL")
        main = self.sql(f"SELECT main_install_id FROM fleet_pairs WHERE id = '{self.pair_id}'")
        if main != self.install["A"]:
            self.set_installs("A", None)
            self.set_installs("A", "B")
        # Where a database is rejoined from and to; a pair made again has forgotten it.
        self.must("PUT", f"/fleet-pairs/{self.pair_id}/databases", {
            name: {"url": f"postgresql://probe:probe@{NODE[side]}:5432/{LEDGER}"}
            for name, side in (("main", "A"), ("backup", "B"))})

    def turned_on(self) -> None:
        """Failover on, A driving and B standing by on a synchronous database."""
        self.start_again()
        self.save(ON)
        for side in SIDES:
            self.done(f"the install on {side}", self.put(side))
        self.until("A", "active", 60)
        self.until("B", "standby", 30)
        if not self.wait(lambda: self.pair()["standby_db"] == "synchronous", 45, 1):
            raise RuntimeError(f"Solution hears B's database {self.pair()['standby_db']}")

    def turned_off(self) -> None:
        """Failover off by the screen's order: A drives alone, B stopped and never given it."""
        self.turned_on()
        self.save(OFF)
        self.stop_fleet("B")
        self.done("the install on A", self.put("A"))
        self.until("A", "active", 60)

    def never_set(self) -> None:
        """As a site that has not turned failover on: A drives alone, and the ledger holds no
        settings and none sent. Put so in the drill's database, as the product undoes no save."""
        self.turned_off()
        self.sql("UPDATE sw_instances SET fleet_pair_sent = NULL, fleet_pair_left = NULL")
        self.sql("UPDATE fleet_pairs SET ha = NULL, ha_db = NULL, lease_ttl_secs = NULL, "
                 "holder_epoch = NULL, holder_host = NULL, generation = 0, "
                 "standby_db = 'unknown', lease_db = 'pending', lease_timeline = NULL")

    def served(self) -> None:
        """The solution started on A's fleet, which has ended an order. Started after the fleet:
        the draft brings no world, so the fleet keeps the one it took when none was running."""
        self.must("POST", f"/solutions/{self.solution}/start")
        if not self.wait(lambda: (self.watch.status["A"] or {}).get("serving_solution")
                         == self.solution, 30):
            raise RuntimeError("A's fleet does not serve the solution")
        name = self.place("A", PLACES[0], 30)
        state = self.ended("A", name) if name else "not taken"
        if state != "ORDER_COMPLETED":
            raise RuntimeError(f"an order on a sound pair ended {state}: orders show nothing here")

    def heard_running(self, side: str) -> None:
        """Waits for a fresh report that the fleet runs, so that what follows has a minute."""
        fresh = ("SELECT heard_running AND heard_running_at > now() - interval '3 seconds' "
                 f"FROM sw_instances WHERE id = '{self.install[side]}'")
        if not self.wait(lambda: self.sql(fresh) == "t", 40, 0.5):
            raise RuntimeError(f"no report that the fleet on {side} runs")

    def left_to_solution(self, side: str, mark: int) -> None:
        """Waits until the returned host's agent left its fleet to Solution. The agent says that the
        fleet waits as soon as it does, and prints it once the wait is over or a minute long."""
        if not self.wait(lambda: self.awaits(side)
                         or "left to Solution to start" in self.host_log(side)[mark:], 60, 1):
            raise NotReached(f"the agent of {side} did not leave its fleet to Solution: no boot "
                             "was read, or the option did not reach it")

    # Scenes

    def scene(self, name: str) -> str:
        """Plays scene `name`; its verdict."""
        s = Scene(name, self.note)
        self.scenes.append(s)
        began = time.monotonic()
        self.note(f"── scene {name}: {SCENES[name].title}")
        try:
            SCENES[name].play(self, s)
        except NotReached as e:
            s.judge("the situation", (UNREACHED, str(e)))
        except (RuntimeError, OSError, ValueError, KeyError, subprocess.SubprocessError) as e:
            s.judge("the rest", (UNREACHED, f"broke off: {type(e).__name__}: {e}"))
        s.judge(APART, judge_tally(tally(s.apart(self.watch.since(began)))))
        verdict = self.verdicts[name] = verdict_of(s.steps)
        self.note(f"{verdict} scene {name} ({time.monotonic() - began:.0f} s)")
        return verdict

    def ready(self, *steps) -> None:
        """Brings the pair to where the scene begins; failing that is no fault of the scene's."""
        try:
            for step in steps:
                step()
        except (RuntimeError, OSError, ValueError, KeyError, subprocess.SubprocessError) as e:
            raise NotReached(f"the scene could not begin: {e}") from e

    def went(self, s: Scene, step: str, answered: tuple[int, dict]) -> None:
        status, body = answered
        s.expect(step, status == 200, f"{status} {'' if status == 200 else json.dumps(body)[:400]}")

    def applied(self, s: Scene, what: str) -> None:
        def judged() -> tuple[str, str]:
            return judge_applied(self.pair(), self.watch.now(), self.watch.running())
        self.wait(lambda: judged()[0] == PASS, 60, 0.5)
        s.judge(what, judged())

    def settings(self, s: Scene) -> None:
        # A run that begins with this scene finds a site as it is before the first save.
        if self.pair()["settings"]:
            self.ready(self.never_set)
        saves = "SELECT count(*) FROM audit_log WHERE action = 'fleet_pair.settings'"
        before = int(self.sql(saves))
        self.save(ON)
        pair = self.pair()
        s.expect("both wait for an install",
                 pair["main_awaits_install"] and pair["backup_awaits_install"],
                 f"main {pair['main_awaits_install']}, backup {pair['backup_awaits_install']}")
        s.judge("an install beside a running fleet is refused",
                judge_refusal(*self.put("B"), RUNNING, other=HOST["A"], confirmable="false"))
        self.stop_fleet("A")
        self.went(s, "the main is installed", self.put("A"))
        early = self.wait(lambda: self.watch.now()["A"] == "active", 2 * TTL_SECS)
        s.expect("the main does not drive before the backup has the settings", not early,
                 str(self.watch.now()))
        self.went(s, "the backup is installed", self.put("B"))
        self.applied(s, "turned on")
        self.save(OFF)
        s.judge("the active one is not installed beside the standby",
                judge_refusal(*self.put("A"), RUNNING, other=HOST["B"]))
        self.stop_fleet("B")
        self.went(s, "the active one is installed", self.put("A"))
        self.applied(s, "turned off")
        s.judge("the one left stopped is not started beside it",
                judge_refusal(*self.control("B", "Start"), RUNNING, other=HOST["A"]))
        now = int(self.sql(saves))
        s.expect("both saves are on record", now - before == 2, f"{now - before} rows")
        shared = [side for side in SIDES if "fleet_ledger_shared" in self.host_log(side)]
        s.expect("no fleet says that its ledger is shared", not shared, f"said on: {shared}")
        self.note("the order was sent to the API: this shows nothing of the screen (--hold does)")

    def orders_until(self, cut: threading.Event, sent: list[tuple[float, str, str]],
                     side: str = "A") -> None:
        """Sends orders to `side` one after another until `cut`; `sent` = when each was over, its
        name and how it went."""
        while not cut.is_set():
            name = f"pair-{uuid.uuid4().hex[:12]}"
            went = self.submit(side, name, PLACES[len(sent) % 2], 5)
            sent.append((time.monotonic(), name, went))
            cut.wait(0.1)

    def left(self, s: Scene) -> None:
        self.ready(self.turned_off, self.served, lambda: self.heard_running("A"))
        words = "audit_log WHERE action = 'sw_instance.other_seen_stopped'"
        before = int(self.sql(f"SELECT count(*) FROM {words}"))
        gone, sent = threading.Event(), []
        sender = threading.Thread(target=self.orders_until, args=(gone, sent), daemon=True)
        sender.start()
        time.sleep(8)
        # Taken before the kill: a yes that came while it was under way counts all the same.
        cutting = time.monotonic()
        self.power_off("A")
        cut = time.monotonic()
        gone.set()
        s.judge("a person's word does not count against a report of just now", judge_refusal(
            *self.control("B", "Start", "A"), RUNNING, by_report="true", confirmable="false"))
        sender.join(15)
        yes = {name: at for at, name, went in sent if went == "taken"}
        held = self.wait(lambda: (got := self.orders_on("B")) and yes.keys() <= got and got, 10, 0.5)
        s.judge(KEPT, judge_on_backup(
            set(yes), len(sent) - len(yes), held or self.orders_on("B"),
            max(0.0, cutting - max(yes.values())) if yes else None))
        # A report on its way when the power went may have come in after it.
        time.sleep(max(0.0, HEARD_SECS + 5 - (time.monotonic() - cut)))
        s.judge("nothing takes over by itself", judge_never_ran(self.watch.since(cut), "B"))
        s.judge("the start asks whether the other one was seen stopped", judge_refusal(
            *self.control("B", "Start"), UNKNOWN, confirmable="true", takes_over="true",
            last_records="other", other_install=self.install["A"]))
        started = self.host_clock("B")
        moved, again = "it says that the fleet moved", "it drives again after its process died"
        if self.taken_over(s, (moved, again)):
            s.judge(moved, self.moved("B", started, "A"))
            s.judge(again, self.drives_again("B", self.killed("B")))
        rows = json.loads(self.sql(
            "SELECT coalesce(json_agg(json_build_object('user_id', user_id, 'detail', detail)), "
            f"'[]') FROM (SELECT * FROM {words} ORDER BY id OFFSET {before}) said"))
        s.judge("the word is on record", judge_word(rows, self.install["A"]))
        back, mark = time.monotonic(), len(self.host_log("A"))
        self.power_on("A")
        self.left_to_solution("A", mark)
        time.sleep(20 if self.short else 60)
        s.judge("the main stays down when its host returns",
                judge_never_ran(self.watch.since(back), "A"))
        s.expect("and waits for nothing any more", self.wait(lambda: self.wait_over("A"), 30, 2),
                 str(self.managed("A")))

    def taken_over(self, s: Scene, later: tuple[str, ...]) -> bool:
        """Starts B in A's place on a person's word and judges that it goes on from there; `later` =
        the scene's steps that nothing can be seen of when it does not."""
        mark = len(self.host_log("B"))
        self.went(s, "on a person's word it starts", self.control("B", "Start", "A"))
        drives = self.drives("B")
        s.expect("it drives", drives, f"{self.watch.now()['B']} · phase "
                 f"{(self.watch.status['B'] or {}).get('phase')} · {self.last_word('B')}")
        takes = "it takes an order into its ledger"
        if not drives:
            s.skip("the backup did not drive", "its database is the primary", takes, *later)
            return False
        s.judge("its database is the primary", judge_promoted(self.host_log("B")[mark:]))
        # A fleet whose database takes no write says that it is active all the same.
        name = self.place("B", PLACES[0])
        s.expect(takes, name and name in (self.orders_on("B") or ()), f"order {name}")
        return True

    def one_back(self, s: Scene) -> None:
        self.ready(self.turned_off)
        mark = len(self.host_log("A"))
        self.power_off("A")
        time.sleep(5)
        back = time.monotonic()
        self.power_on("A")
        self.left_to_solution("A", mark)
        drives = self.wait(lambda: self.watch.now()["A"] == "active", 90)
        s.expect("the one that ran drives again", drives,
                 f"{self.watch.now()['A']} {time.monotonic() - back:.0f} s after its host returned")
        s.judge("the other one is not started", judge_never_ran(self.watch.since(back), "B"))

    def other_back(self, s: Scene) -> None:
        self.ready(self.turned_off, lambda: self.heard_running("A"))
        mark = len(self.host_log("B"))
        self.power_off("A", "B")
        time.sleep(5)
        back = time.monotonic()
        self.power_on("B")
        self.left_to_solution("B", mark)
        over = self.wait(lambda: self.wait_over("B"), 60, 1)
        s.expect("it waits for no start, as the other one had the last records", over,
                 f"{time.monotonic() - back:.0f} s after its host returned: {self.managed('B')}")
        time.sleep(20 if self.short else 45)
        s.judge("it was never started", judge_never_ran(self.watch.since(back), "B"))

    def both_back(self, s: Scene) -> None:
        self.ready(self.turned_off, lambda: self.heard_running("A"))
        mark = {side: len(self.host_log(side)) for side in SIDES}
        self.power_off("A", "B")
        time.sleep(5)
        back = time.monotonic()
        self.power_on("B")
        self.left_to_solution("B", mark["B"])
        time.sleep(15)
        self.power_on("A")
        self.left_to_solution("A", mark["A"])
        drives = self.wait(lambda: self.watch.now()["A"] == "active", 90)
        s.expect("the one that ran last drives", drives, str(self.watch.now()))
        s.expect("the other one's wait ends", self.wait(lambda: self.wait_over("B"), 60, 2),
                 str(self.managed("B")))
        time.sleep(30)
        s.judge("the other one is not started", judge_never_ran(self.watch.since(back), "B"))

    def both_back_on(self, s: Scene) -> None:
        self.ready(self.turned_on, lambda: self.stop_fleet("B"))
        time.sleep(HEARD_SECS + 10)
        self.ready(lambda: self.heard_running("A"))
        mark = len(self.host_log("B"))
        self.power_off("A", "B")
        time.sleep(5)
        back = time.monotonic()
        self.power_on("B")
        self.left_to_solution("B", mark)
        if not self.wait(lambda: self.awaits("B"), 30, 1):
            raise NotReached(f"B does not wait: {self.managed('B')}")
        mark = len(self.host_log("B"))
        self.end_agent("B")
        s.expect("the wait outlives the agent", self.wait(
            lambda: "still left to Solution to start" in self.host_log("B")[mark:]
            and self.awaits("B"), 30, 1), str(self.managed("B")))
        time.sleep(20)
        s.judge("it is not started before the other one",
                judge_never_ran(self.watch.since(back), "B"))
        self.power_on("A")
        settled = self.wait(lambda: self.watch.now() == {"A": "active", "B": "standby"}, 120)
        s.expect("one drives and the other stands by", settled, str(self.watch.now()))
        s.judge("the one that ran last starts first",
                judge_start_order(self.watch.since(back), "A", "B"))

    def both_ran(self, s: Scene) -> None:
        self.ready(self.turned_on, lambda: self.heard_running("B"))
        mark = {side: len(self.host_log(side)) for side in SIDES}
        self.power_off("A", "B")
        time.sleep(5)
        self.power_on("B", "A")
        for side in SIDES:
            self.left_to_solution(side, mark[side])
        settled = self.wait(
            lambda: sorted(self.watch.now().values()) == ["active", "standby"], 120)
        s.expect("both start and one drives", settled, str(self.watch.now()))

    def made_again(self, s: Scene) -> None:
        self.ready(self.turned_on)
        late = f"after B fell behind {uuid.uuid4().hex[:8]}"
        docker("kill", owned(NODE["B"]))
        self.note("B's database killed")
        if not self.wait(lambda: self.pair()["standby_db"] == "behind", 60, 1):
            raise NotReached(f"Solution hears B's database {self.pair()['standby_db']}, not behind")
        self.db.sql("A", f"INSERT INTO drill(tag) VALUES ('{late}')")
        self.ready(lambda: self.stop_fleet("B"), lambda: self.stop_fleet("A"),
                   lambda: self.link(False))
        before = self.pair()
        if before["held"]:
            raise NotReached("A's fleet stopped without letting the lease go")
        self.set_installs("A", None)
        status, _ = self.api("GET", f"/fleet-pairs/{self.pair_id}")
        s.expect("the pair is undone", status == 404, f"GET answers {status}")
        self.set_installs("B", "A")
        made = self.sql(f"SELECT id FROM fleet_pairs WHERE main_install_id = '{self.install['B']}'")
        s.judge("made again, it is the same pair with B as its main",
                judge_made_again(before, self.must("GET", f"/fleet-pairs/{made}"), HOST["B"]))
        docker("start", NODE["B"])
        if not self.wait(lambda: self.db.tcp_ready("B"), 60, 0.5):
            raise NotReached("B's database did not come back")
        if late in self.db.rows("B"):
            raise NotReached("B's database has the later record: it is not behind")
        mark, began = len(self.host_log("B")), time.monotonic()
        self.ready(lambda: self.done("the start of B", self.control("B", "Start")))
        time.sleep(4 * TTL_SECS + 5)
        alone = self.watch.since(began)
        if first_up(alone, "B") is None:
            raise NotReached("the fleet on B was started and never seen")
        s.expect("the one behind does not take over", "active" not in {x.stand["B"] for x in alone},
                 str(self.watch.now()))
        said = [line for line in self.host_log("B")[mark:].splitlines()
                if "STANDBY CANNOT TAKE OVER ON ITS OWN" in line]
        s.expect("and says that its database was last behind",
                 any("database behind" in line for line in said),
                 said[-1] if said else self.last_word("B"))
        self.went(s, "the other one starts", self.control("A", "Start"))
        drives = self.wait(lambda: self.watch.now()["A"] == "active", 60)
        pair = self.must("GET", f"/fleet-pairs/{made}")
        s.expect("it takes the first lease", drives and pair["holder_host"] == HOST["A"]
                 and pair["generation"] == before["generation"] + 1,
                 f"{self.watch.now()} · generation {pair['generation']} · {pair['holder_host']}")
        s.expect("with the later record", late in self.db.rows("A"), "read from A's database")

    def backup_gone(self, s: Scene) -> None:
        self.ready(self.turned_off, self.served)
        listed = self.list_of("A")
        if not self.streams():
            raise NotReached("B's database does not follow A's before it goes down")
        timeout = self.db.sql("A", "SELECT setting FROM pg_settings WHERE name = 'wal_sender_timeout'")
        allowed = allowed_stall(int(timeout))
        limit = max(COMMIT_LIMIT, allowed or 0)
        commits = Commits(NODE["A"])
        try:
            if not self.wait(lambda: commits.ended, 10):
                raise NotReached("no commit ended on A's database while B's was up")
            going = time.monotonic()
            self.power_off("B")
            cut = time.monotonic()
            orders: dict[str, str | None] = {}
            for i in range(3):
                name = self.place("A", PLACES[(i + 1) % 2], max(TAKEN_LIMIT, limit))
                if name is None:
                    orders[f"order {i + 1}"] = None
                    break
                if i == 0:
                    self.note(f"the first order was taken {time.monotonic() - cut:.1f} s after the "
                              "backup went down")
                orders[name] = self.ended("A", name)
            # Past the time a stall may last, and not on a commit that still stands.
            self.wait(lambda: time.monotonic() - cut > (allowed or 0) + 3
                      and (commits.under_way is None or time.monotonic() - commits.under_way < 1),
                      max(0.5, cut + limit - time.monotonic()))
            s.judge("commits go on in time", judge_stall(commits.longest(going), allowed))
        finally:
            commits.stop()
        s.judge("new orders are taken and completed", judge_ended(orders))
        s.judge("the main says that its records are in one place", self.says("A", SAYS_ONE_COPY))
        written = {name for name in orders if orders[name] is not None}
        if name := self.started_past_the_list(s):
            written.add(name)
        was_up = self.says("A", SAYS_ONE_COPY)[0] == PASS
        self.power_on("B")
        back = time.monotonic()
        self.wait(lambda: self.streams() and written <= (self.orders_on("B") or set()), 90, 1)
        s.judge("the backup catches up", judge_caught_up(written, self.orders_on("B"), self.streams()))
        self.note(f"looked at the backup's ledger {time.monotonic() - back:.0f} s after its return")
        self.wait(lambda: self.list_of("A") == listed, 30, 1)
        s.judge("commits wait for the backup again", judge_waits_again(listed, self.list_of("A")))
        self.wait(lambda: judge_lowered(SAYS_ONE_COPY, True, self.alarms("A"))[0] == PASS, 30, 1)
        s.judge("the alarm is gone", judge_lowered(SAYS_ONE_COPY, was_up, self.alarms("A")))
        s.judge("the backup's fleet stays down", judge_never_ran(self.watch.since(cut), "B"))

    def started_past_the_list(self, s: Scene) -> str | None:
        """Has A's fleet start on a database that waits for the standby that is gone, as after a
        main that died before it ended that wait; an order it took then. The running fleet has
        ended it already, so the drill puts it back between the two runs."""
        mark, before = len(self.host_log("A")), self.killed("A")
        docker("exec", NODE["A"], "psql", "-U", "probe", "-d", LEDGER, "-q",
               "-c", "ALTER SYSTEM SET synchronous_standby_names = '*'", "-c", "SELECT pg_reload_conf()")
        again = self.drives_again("A", before)
        s.judge("the main starts though its database waits for a standby", judge_boot_past_list(
            again, PRINTS_RELEASED in self.host_log("A")[mark:]))
        step = "started again, it takes an order"
        if again[0] != PASS:
            s.skip("the main did not start again", step)
            return None
        name = self.place("A", PLACES[0])
        s.expect(step, name, f"order {name}")
        return name

    def handed_back(self, s: Scene) -> None:
        later = ("the main's start asks, as the backup had the last records",
                 "the main's restart is refused",
                 "the main does not start after both hosts booted",
                 "the main waits for no start any more",
                 "the main does not start when the backup is stopped", "the main is installed",
                 "the main stands by", "the main's database follows the backup's",
                 "the backup drives all along", NONE_LOST,
                 "the backup never says that both drive")
        self.ready(self.turned_off, self.served, lambda: self.stop_fleet("A"))
        answered = self.control("B", "Start")
        if not s.judge("the start asks first though the main's agent says it is stopped",
                       judge_refusal(*answered, TAKES_OVER, takes_over="true",
                                     last_records="other", other_install=self.install["A"])):
            self.note("what follows does not depend on it: the backup is started all the same")
        if not self.taken_over(s, later):
            return
        gone, sent = threading.Event(), []
        sender = threading.Thread(target=self.orders_until, args=(gone, sent, "B"), daemon=True)
        sender.start()
        time.sleep(3)
        gone.set()
        sender.join(15)

        self.stop_fleet("B")
        status, body = self.control("A", "Start")
        if not s.judge(later[0], judge_refusal(
                status, body, TAKES_OVER, takes_over="true", confirmable="true",
                last_records="other", other_install=self.install["B"])) and status == 200:
            s.skip("the main was started on older records", *later[1:])
            return
        status, body = self.control("A", "Restart")
        if not s.judge(later[1], judge_refusal(
                status, body, HELD_LAST, confirmable="false", last_records="other")) and status == 200:
            s.skip("the main was started on older records", *later[2:])
            return
        mark = {side: len(self.host_log(side)) for side in SIDES}
        self.power_off("A", "B")
        time.sleep(5)
        back = time.monotonic()
        self.power_on("A")
        self.left_to_solution("A", mark["A"])
        time.sleep(15)
        self.power_on("B")
        self.left_to_solution("B", mark["B"])
        time.sleep(20 if self.short else 45)
        refused = s.judge(later[2], judge_never_ran(self.watch.since(back), "A"))
        if not refused and self.watch.now()["A"] != "absent":
            s.skip("the main was started on older records", *later[3:])
            return
        if not self.drives("B", 30):
            self.note("the backup did not start by itself after the boot")
            self.control("B", "Start", "A")
        if not self.drives("B"):
            s.skip("the backup does not drive after the boot", *later[3:])
            return
        s.expect(later[3], self.wait(lambda: self.wait_over("A"), 30, 2), str(self.managed("A")))
        self.stop_fleet("B")
        stopped = time.monotonic()
        time.sleep(15 if self.short else HEARD_SECS + 5)
        if not s.judge(later[4], judge_never_ran(self.watch.since(stopped), "A")) \
                and self.watch.now()["A"] != "absent":
            s.skip("the main was started on older records", *later[5:])
            return
        self.control("B", "Start", "A")
        if not self.drives("B"):
            s.skip("the backup does not drive again after its stop", *later[5:])
            return

        run, began = self.watch.run_of("B"), time.monotonic()
        gone = threading.Event()
        sender = threading.Thread(target=self.orders_until, args=(gone, sent, "B"), daemon=True)
        sender.start()
        reads: list[set[str] | None] = []
        listener = threading.Thread(target=self.alarms_until, args=(gone, "B", reads), daemon=True)
        listener.start()
        try:
            self.save(ON)
            self.went(s, later[5], self.put("A"))
            stands = self.wait(lambda: self.watch.now()["A"] == "standby", 60)
            s.expect(later[6], stands, f"{self.watch.now()['A']} · {self.last_word('A')}")
            follows = self.wait(lambda: self.db.try_sql("A", "SELECT pg_is_in_recovery()") == "t"
                                and self.streams("A"), 180, 1)
            s.expect(later[7], follows, "in recovery: "
                     f"{self.db.try_sql('A', 'SELECT pg_is_in_recovery()')}, streaming: "
                     f"{self.streams('A')} · " + self.sql(
                         "SELECT coalesce(string_agg(kind || ' ' || how, ', '), 'no event') "
                         "FROM fleet_pair_events"))
            time.sleep(10)
        finally:
            gone.set()
            sender.join(15)
            listener.join(15)
        s.judge(later[8], judge_kept_driving(self.watch.since(began), "B", run, self.watch.run_of("B")))
        yes = {name for _, name, went in sent if went == "taken"}

        def held() -> dict[str, set[str] | None]:
            return {side: self.orders_on(side) for side in ("B", "A")}
        self.wait(lambda: judge_nothing_lost(yes, held())[0] == PASS, 30, 1)
        s.judge(later[9], judge_nothing_lost(yes, held()))
        s.judge(later[10], judge_never_said(SAYS_BOTH_DRIVE, reads))

    def one_drives_again(self, s: Scene) -> None:
        """Stops the main, which ends the time the scene has both drive. A main not seen to stop
        ends the run, whether or not the watch saw both drive since."""
        try:
            self.stop_fleet("A")
        except Exception as e:
            s.judge(APART, (FAIL, f"the main was not seen to stop: {type(e).__name__}: {e}"))
            raise
        finally:
            s.both_to = time.monotonic()

    def both_drive(self, s: Scene, says: str, killed: str, returned: str) -> bool | None:
        """The backup started beside the main; whether its alarm was up throughout, `None` when
        it did not drive again after its process died."""
        self.note("both are to drive from here: the person who says that A is stopped is wrong")
        try:
            self.went(s, "on a person's word it starts", self.control("B", "Start", "A"))
            both = self.wait(lambda: self.watch.now() == {"A": "active", "B": "active"}, 90)
        finally:
            self.answers("A", True)
        if not both:
            raise NotReached(f"the two do not both drive: {self.watch.now()} · {self.last_word('B')}")
        heard = s.judge(says, self.says("B", SAYS_BOTH_DRIVE, 90))
        if not s.judge(killed, self.drives_again("B", self.killed("B"))):
            s.skip("the backup did not drive again", returned)
            return None
        s.judge("and says so again", self.says("B", SAYS_BOTH_DRIVE, 90))
        run = self.watch.run_of("B")
        self.h.stop("solution")
        self.note("Solution is gone")
        time.sleep(OUTLASTS_LEASE)
        self.launch_solution()
        again = s.judge(returned, self.drives_again("B", run))
        up = self.says("B", SAYS_BOTH_DRIVE, 90)[0] == PASS
        return heard and again and up

    def driven_by_both(self, s: Scene) -> None:
        says = "the backup says that both drive"
        killed = "the backup drives again after its process died, the main heard to run"
        returned = "it drives again after Solution was gone"
        gone, on = "the main stopped, the alarm is gone", "the backup drives on"
        self.ready(self.turned_off, lambda: self.heard_running("A"))
        self.answers("A", False)
        try:
            time.sleep(HEARD_SECS + 5)
            s.judge("the start asks whether the other one was seen stopped", judge_refusal(
                *self.control("B", "Start"), UNKNOWN, confirmable="true", takes_over="true",
                last_records="other"))
            if self.watch.now()["A"] != "active":
                raise NotReached(f"the main is {self.watch.now()['A']}, and was to drive on")
            s.both_from = time.monotonic()
            try:
                came = self.both_drive(s, says, killed, returned)
            finally:
                # However it went: past here nothing but a fault has both drive.
                self.one_drives_again(s)
        finally:
            self.answers("A", True)
        if came is None:
            s.skip("the backup did not drive again", gone, on)
            return
        self.wait(lambda: judge_lowered(SAYS_BOTH_DRIVE, True, self.alarms("B"))[0] == PASS, 60, 1)
        s.judge(gone, judge_lowered(SAYS_BOTH_DRIVE, came, self.alarms("B")))
        s.expect(on, self.watch.now() == {"A": "absent", "B": "active"}, str(self.watch.now()))

    # A person at the screens

    def hold(self, minutes: float) -> None:
        """Leaves the stack to a person, watches, and judges what was brought about."""
        s = Scene("1 by hand", self.note)
        self.scenes.append(s)
        began, seen = time.monotonic(), {}
        release = self.run_dir / "release"
        if (REPO / "client" / "dist" / "index.html").is_file():
            self.note(f"the console: http://127.0.0.1:{SOLUTION_HTTP}/fleet-pairs")
        else:
            self.note("client/dist is not built. In client/, start the console with "
                      f"VITE_API_PROXY_TARGET=http://127.0.0.1:{SOLUTION_HTTP} npm run dev")
        self.note(f"sign in with Solution's bootstrap account; {FLEET_PACKAGE} {self.version} is "
                  f"the version to install. Held for {minutes:.0f} min, or until {release} exists")
        while time.monotonic() - began < minutes * 60 and not release.exists():
            try:
                for name in milestones(self.pair(), self.watch.now(), self.watch.running(), seen):
                    if name not in seen:
                        seen[name] = time.monotonic() - began
                        self.note(f"seen: {name}")
            except (RuntimeError, OSError) as e:
                self.note(f"not read: {e}")
            time.sleep(0.5)
        s.judge("the order of the screen", judge_order(seen))
        s.judge(APART, judge_tally(tally(self.watch.since(began))))
        self.verdicts[s.name] = verdict_of(s.steps)

    # Ending

    def report(self) -> None:
        lines = ["Pair drill" + (" — REHEARSAL, no verdict on the product" if self.short else ""),
                 "Simulated: power cuts (docker kill), host boots (the boot mark), the robot (a "
                 "stand-in within the fleet), and in every scene but the one by hand the person "
                 "at the screen (API calls).", ""]
        played = {s.name: s for s in self.scenes}
        for name, verdict in self.verdicts.items():
            lines.append(f"{verdict} scene {name}" + ("" if name in played else " — not played"))
            lines += [f"    {v} {step} — {detail}"
                      for step, v, detail in (played[name].steps if name in played else [])]
        text = redacted("\n".join(lines) + "\n", self.hidden)
        (self.run_dir / "report.txt").write_text(text, encoding="utf-8")
        print(text)

    def keep_evidence(self) -> None:
        for name in [*HOST.values(), *NODE.values()]:
            out = subprocess.run(["docker", "logs", "--timestamps", name], stdout=subprocess.PIPE,
                                 stderr=subprocess.STDOUT)
            if out.returncode == 0:
                text = redacted(out.stdout.decode("utf-8", "replace"), self.hidden)
                (self.run_dir / f"{name}.log").write_text(text, encoding="utf-8")
        with open(self.run_dir / "samples.jsonl", "w", encoding="utf-8") as f:
            for x in list(self.watch.samples):
                f.write(json.dumps({"at": round(x.at - self.h.t0, 2), "stand": x.stand,
                                    "procs": x.procs}) + "\n")
        solution = self.run_dir / "solution.log"
        if solution.exists():
            text = solution.read_text(encoding="utf-8", errors="replace")
            solution.write_text(redacted(text, self.hidden), encoding="utf-8")

    def tear_down(self) -> bool:
        """Takes down all the run made; whether nothing is left."""
        self.watch.stop()
        for relay in self.relays:
            relay.ended.set()
        for name in list(self.h.procs):
            self.h.stop(name)
        try:
            self.keep_evidence()
        except (OSError, subprocess.SubprocessError) as e:
            self.note(f"the evidence is not whole: {e}")
        failed = clean()
        if self.work.exists():
            shutil.rmtree(owned_dir(self.work), ignore_errors=True)
        for failure in failed:
            self.note(f"NOT REMOVED {failure}")
        if not failed:
            self.tell_guard("done")
        # Without that word the end of the pipe has the guard try once more.
        if self.guard and self.guard.stdin:
            try:
                self.guard.stdin.close()
            except OSError:
                pass
        return not failed


@dataclass(frozen=True)
class Play:
    title: str
    play: object
    # Expected minutes, counted from the waits it holds and never measured.
    minutes: float


SCENES = {
    "1": Play("the settings turned on and off", Drill.settings, 2.5),
    "2": Play("failover off, the one that is left", Drill.left, 6.5),
    "3a": Play("failover off, the running host returns", Drill.one_back, 2.5),
    "3b": Play("failover off, only the other host returns", Drill.other_back, 3.5),
    "3c": Play("failover off, both return", Drill.both_back, 4),
    "3d": Play("failover on, both return, one ran last", Drill.both_back_on, 5),
    "3e": Play("failover on, both return, both ran", Drill.both_ran, 3),
    "4": Play("the pair undone and made again", Drill.made_again, 4),
    "5": Play("failover off, the backup's host gone", Drill.backup_gone, 5.5),
    "6": Play("failover off, taken over and handed back", Drill.handed_back, 7),
    "7": Play("failover off, both drive on a wrong word", Drill.driven_by_both, 6.5),
}
# The one that goes through most of what a scene is made of; the ten minutes take no other beside
# it, and each other one by itself.
REHEARSED = ["5"]
SETUP_MINUTES = 3


def chosen(text: str | None, rehearse: bool) -> list[str]:
    names = text.split(",") if text else REHEARSED if rehearse else list(SCENES)
    unknown = [n for n in names if n not in SCENES]
    if unknown or len(set(names)) != len(names):
        raise SystemExit(f"--scenes takes each of {', '.join(SCENES)} once; got {text}")
    return names


def plan(names: list[str], rehearse: bool) -> str:
    """What a run would do, in words; looks at nothing and touches nothing."""
    ports = [SOLUTION_HTTP, SOLUTION_AGENTS, SOLUTION_FLEETS,
             *RELAYED.values(), *(p for ports in PORTS.values() for p in ports.values())]
    return "\n".join([
        "build (--build), before any run and by itself:",
        f"  {' '.join(WINDOWS_BUILD)}",
        f"  {LINUX_CARGO}",
        f"    in {HOST_IMAGE}, into the volume {BUILD_TARGET}, which --clean leaves",
        "",
        f"set up, about {SETUP_MINUTES} min (every time here is counted, none was measured):",
        f"  containers {', '.join([*HOST.values(), *NODE.values()])}",
        f"  volumes of the same names and {', '.join(SHARED.values())}; networks {SITE}, {LINK}",
        f"  database {SOLUTION_DB} in {SOLUTION_PG}, for a Solution of the drill's own",
        f"  ports on 127.0.0.1: {', '.join(map(str, ports))}",
        "  releases registered, both agents discovered and approved, a first install on each,",
        "  B's database made a copy of A's, a draft solution that names the two; the one robot is",
        "  a stand-in within the fleet",
        "",
        "scenes:",
        *(f"  {name:<3} {SCENES[name].title}, about {SCENES[name].minutes:g} min" for name in names),
        "",
        f"about {SETUP_MINUTES + sum(SCENES[n].minutes for n in names):g} min in all"
        + (f"; a scene that would end past {REHEARSAL_SECS // 60} min is not begun"
           if rehearse else ""),
        f"taken down at the end: all of the above. Evidence stays in {ROOT}",
    ])


def interrupted(signum: int, _frame: object) -> None:
    raise KeyboardInterrupt(f"signal {signum}")


def on_signals(handler) -> None:
    for name in ("SIGINT", "SIGTERM", "SIGBREAK"):
        if hasattr(signal, name):
            signal.signal(getattr(signal, name), handler)


def build_guarded() -> int:
    BIN_DIR.mkdir(parents=True, exist_ok=True)
    if docker("ps", "-aq", "--filter", f"name=^{PREFIX}"):
        print("not started: containers of the drill are there (a run under way, or --clean)")
        return 2
    watcher = start_guard(BIN_DIR / "guard.log")
    try:
        build()
    finally:
        on_signals(signal.SIG_IGN)
        if docker("ps", "-aq", "--filter", f"name=^{BUILDER}$", check_rc=False):
            remove("container", BUILDER)
        watcher.communicate("done\n")
    return 0


def play(args: argparse.Namespace, names: list[str]) -> int:
    drill = Drill(args.rehearse, args.bind)
    if problems := drill.check_ground():
        print("not started:\n" + "\n".join(f"  {p}" for p in problems))
        return 2
    drill.run_dir.mkdir(parents=True)
    came = nothing_left = False
    try:
        drill.set_up()
        came = True
        if args.hold:
            drill.hold(args.hold)
        elif not args.prepare:
            for name in names:
                ends = drill.h.now() + SCENES[name].minutes * 60
                if args.rehearse and ends > REHEARSAL_SECS:
                    drill.note(f"NOT REACHED scene {name}: it would end past the rehearsal's time")
                    continue
                drill.scene(name)
                if grave := drill.scenes[-1].ends_the_run():
                    drill.note(f"no further scene is played: {', '.join(grave)}")
                    break
    except KeyboardInterrupt:
        drill.note("interrupted: what was not played to its end is NOT REACHED")
    except Exception as e:  # noqa: BLE001 - whatever stopped it, what was made is taken down
        drill.note(f"stopped: {type(e).__name__}: {e}")
    finally:
        # A second interrupt must not cut the removal short.
        on_signals(signal.SIG_IGN)
        nothing_left = drill.tear_down()
    if args.prepare:
        print("the hosts were set up" if came else "the hosts could NOT be set up: see events.log")
        return 0 if came and nothing_left else 1
    for name in ["1 by hand"] if args.hold else names:
        drill.verdicts.setdefault(name, UNREACHED)
    drill.report()
    print("  ".join(f"{name}={verdict}" for name, verdict in drill.verdicts.items()))
    return exit_code(drill.verdicts) if nothing_left else 1


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    what = parser.add_mutually_exclusive_group()
    what.add_argument("--plan", action="store_true", help="print what would be done")
    what.add_argument("--build", action="store_true", help="build the binaries")
    what.add_argument("--prepare", action="store_true", help="set up and take down, no scene")
    what.add_argument("--clean", action="store_true", help="remove what a killed run left")
    what.add_argument("--hold", type=float, metavar="MIN", help="leave the screens to a person")
    what.add_argument("--guard", action="store_true", help=argparse.SUPPRESS)
    parser.add_argument("--scenes", metavar="1,2,3a")
    parser.add_argument("--rehearse", action="store_true", help="short waits, under ten minutes")
    parser.add_argument("--bind", default="127.0.0.1", help="the address Solution listens on")
    args = parser.parse_args()
    for stream in (sys.stdout, sys.stderr):
        stream.reconfigure(encoding="utf-8", errors="replace")
    names = chosen(args.scenes, args.rehearse)
    if args.plan:
        print(plan(names, args.rehearse))
        return 0
    if args.guard:
        guard(sys.stdin)
        return 0
    if args.clean:
        failed = clean()
        print("\n".join(f"NOT REMOVED {f}" for f in failed) or "nothing of the drill is left")
        return 1 if failed else 0
    on_signals(interrupted)
    return build_guarded() if args.build else play(args, names)


if __name__ == "__main__":
    sys.exit(main())
