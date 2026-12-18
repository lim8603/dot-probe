"""Reads a robot's lifetime counters store and checks its report chain, read only (ADR-091).

The store is the robot server's `robot.sqlite` in its data folder. Each row of the
report chain is hashed again from its body and must name the row before it, the
first one naming none unless it is a restored row, which goes on from a copy kept
elsewhere. The body of each row is read without the generated protobuf code, so
the checker runs on any host with Python 3 alone, the RT PC included:

  python deploy/drills/counters_store.py <robot.sqlite> [--robot-id ID] [--json OUT]

It prints the chain's head, the values its newest row carries, the parts, the
commands kept and the reports a restore set aside. Exit 1 when the chain does not
check.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import sqlite3
import struct
import sys
from dataclasses import dataclass, field

ZERO_HASH = bytes(32)
RESTORED = "restored"


def _varint(buf: bytes, i: int) -> tuple[int, int]:
    shift = value = 0
    while True:
        b = buf[i]
        i += 1
        value |= (b & 0x7F) << shift
        if not b & 0x80:
            return value, i
        shift += 7


def fields(message: bytes) -> dict[int, list]:
    """The fields of a protobuf `message` by number, each a list of its values: an
    int for a varint, the raw 8 bytes for a fixed64, bytes for a length-delimited
    field. Unknown wire types end the read."""
    out: dict[int, list] = {}
    i = 0
    while i < len(message):
        key, i = _varint(message, i)
        number, wire = key >> 3, key & 7
        if wire == 0:
            value, i = _varint(message, i)
        elif wire == 1:
            value, i = message[i:i + 8], i + 8
        elif wire == 2:
            length, i = _varint(message, i)
            value, i = message[i:i + length], i + length
        elif wire == 5:
            value, i = message[i:i + 4], i + 4
        else:
            raise ValueError(f"wire type {wire} at byte {i}")
        out.setdefault(number, []).append(value)
    return out


def _text(f: dict[int, list], number: int) -> str:
    return f.get(number, [b""])[-1].decode("utf-8")


def _values(raws: list[bytes]) -> dict[str, float]:
    values = {}
    for raw in raws:
        f = fields(raw)
        value = struct.unpack("<d", f[2][-1])[0] if 2 in f else 0.0
        values[_text(f, 1)] = value
    return values


@dataclass
class Body:
    """What one chain row's body carries (the `CountersBody` of conduit.proto)."""

    seq: int
    prev_hash: bytes
    robot_id: str
    taken_ms: int
    robot: dict[str, float]
    parts: dict[str, tuple[str | None, dict[str, float]]]
    request_id: str
    # Empty from a build that does not know chain identities.
    chain_id: str = ""
    # The hardware value of the computer that wrote the row; empty when it read
    # none or the build does not know it.
    host_id: str = ""


def body_of(raw: bytes) -> Body:
    f = fields(raw)
    parts = {}
    for part in f.get(6, []):
        p = fields(part)
        serial = _text(p, 2) if 2 in p else None
        parts[_text(p, 1)] = (serial, _values(p.get(3, [])))
    return Body(
        seq=f.get(1, [0])[-1],
        prev_hash=f.get(2, [b""])[-1],
        robot_id=_text(f, 3),
        taken_ms=f.get(4, [0])[-1],
        robot=_values(f.get(5, [])),
        parts=parts,
        request_id=_text(f, 7),
        chain_id=_text(f, 8),
        host_id=_text(f, 9),
    )


@dataclass
class Row:
    seq: int
    kind: str
    prev_hash: bytes
    hash: bytes
    body: bytes
    at_ms: int


@dataclass
class Store:
    """What a store holds that the drill judges by."""

    schema: int
    chain: list[Row]
    set_aside: list[Row] = field(default_factory=list)
    parts: list[tuple] = field(default_factory=list)
    commands: list[tuple] = field(default_factory=list)
    baseline_values: int = 0


def _rows(conn: sqlite3.Connection, table: str) -> list[Row]:
    query = f"SELECT seq, kind, prev_hash, hash, body, at_ms FROM {table} ORDER BY seq"
    return [Row(*r) for r in conn.execute(query)]


def _tables(conn: sqlite3.Connection) -> set[str]:
    return {r[0] for r in conn.execute("SELECT name FROM sqlite_master WHERE type = 'table'")}


def read(path: str) -> Store:
    """The store at `path`, opened read only: a store of an older schema reads
    without the tables it did not have."""
    conn = sqlite3.connect(f"file:{path}?mode=ro", uri=True)
    try:
        tables = _tables(conn)
        schema = conn.execute("SELECT value FROM meta WHERE key = 'schema_version'").fetchone()
        store = Store(schema=schema[0] if schema else 0, chain=_rows(conn, "chain"))
        if "chain_before_restore" in tables:
            store.set_aside = _rows(conn, "chain_before_restore")
        store.parts = list(conn.execute(
            "SELECT name, serial, installed_ms, retired_ms, retired_seq FROM part ORDER BY id"))
        if "command" in tables:
            shape = "shape" if "shape" in {r[1] for r in conn.execute("PRAGMA table_info(command)")} else "NULL"
            store.commands = list(conn.execute(
                f"SELECT request_id, first_seq, seq, {shape} FROM command ORDER BY seq"))
        store.baseline_values = conn.execute("SELECT count(*) FROM baseline_value").fetchone()[0]
        return store
    finally:
        conn.close()


def chain_problems(rows: list[Row], robot_id: str | None = None) -> list[str]:
    """What does not check in a chain, oldest row first: a body that does not hash
    to the row's hash, or does not read, or names another row or robot; a number
    that does not follow; a row that does not name the one before it; a row of
    another chain identity than the rows before it, an empty one aside (a build that
    does not know them). The first row names no row before it, unless it is a
    restored row."""
    problems = []
    before: Row | None = None
    identity = ""
    for row in rows:
        at = f"row {row.seq} ({row.kind})"
        if hashlib.sha256(row.body).digest() != bytes(row.hash):
            problems.append(f"{at}: its body does not hash to its hash")
        try:
            body = body_of(bytes(row.body))
        except (ValueError, IndexError, struct.error) as e:
            problems.append(f"{at}: its body does not read: {e}")
            body = None
        if body is not None:
            if body.seq != row.seq:
                problems.append(f"{at}: its body is row {body.seq}")
            if bytes(body.prev_hash) != bytes(row.prev_hash):
                problems.append(f"{at}: its body names another row before it than the row does")
            if robot_id is not None and body.robot_id != robot_id:
                problems.append(f"{at}: its body is robot {body.robot_id}'s")
            if body.chain_id and identity and body.chain_id != identity:
                problems.append(f"{at}: its body is of chain {body.chain_id}, not {identity}")
            identity = body.chain_id or identity
        if before is None:
            if row.kind != RESTORED and bytes(row.prev_hash) != ZERO_HASH:
                problems.append(f"{at}: the first row names a row before it")
        else:
            if row.seq != before.seq + 1:
                problems.append(f"{at}: follows row {before.seq}")
            if bytes(row.prev_hash) != bytes(before.hash):
                problems.append(f"{at}: does not name row {before.seq}'s hash")
        before = row
    return problems


def summary(store: Store, robot_id: str | None = None) -> dict:
    """The store as the drill keeps and judges it: plain values only."""
    head = store.chain[-1] if store.chain else None
    body = body_of(bytes(head.body)) if head else None
    return {
        "schema": store.schema,
        "chain": [{"seq": r.seq, "kind": r.kind, "hash": bytes(r.hash).hex()} for r in store.chain],
        "head": None if head is None else {
            "seq": head.seq,
            "kind": head.kind,
            "hash": bytes(head.hash).hex(),
            "request_id": body.request_id,
            "chain_id": body.chain_id,
            "host_id": body.host_id,
            "robot": body.robot,
            "parts": {name: {"serial": s, "values": v} for name, (s, v) in body.parts.items()},
        },
        "set_aside": [{"seq": r.seq, "kind": r.kind} for r in store.set_aside],
        "parts": [{"name": p[0], "serial": p[1], "retired_seq": p[4]} for p in store.parts],
        "commands": [{"request_id": c[0], "first_seq": c[1], "seq": c[2], "shape": c[3]}
                     for c in store.commands],
        "baseline_values": store.baseline_values,
        "problems": chain_problems(store.chain, robot_id),
    }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("store", help="the robot's robot.sqlite")
    parser.add_argument("--robot-id", help="the robot every row's body must name")
    parser.add_argument("--json", help="also write the summary to this file")
    args = parser.parse_args()
    s = summary(read(args.store), args.robot_id)
    if args.json:
        with open(args.json, "w", encoding="utf-8") as out:
            json.dump(s, out, indent=2)
    head = s["head"]
    print(f"schema {s['schema']} · {len(s['chain'])} chain rows · {len(s['set_aside'])} set aside "
          f"· {len(s['commands'])} commands · {s['baseline_values']} baseline values")
    if head:
        print(f"head = row {head['seq']} ({head['kind']}) {head['hash'][:16]}…")
        for item, value in sorted(head["robot"].items()):
            print(f"  {item:24} {value:g}")
        for name, part in sorted(head["parts"].items()):
            values = " · ".join(f"{i} {v:g}" for i, v in sorted(part["values"].items()))
            print(f"  part {name} [{part['serial']}] {values}")
    for p in s["parts"]:
        print(f"part row {p['name']} [{p['serial']}] retired at {p['retired_seq']}")
    for problem in s["problems"]:
        print(f"PROBLEM: {problem}")
    print("chain checks" if not s["problems"] else f"{len(s['problems'])} problems")
    return 1 if s["problems"] else 0


if __name__ == "__main__":
    sys.exit(main())
