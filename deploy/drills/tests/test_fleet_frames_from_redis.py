"""Checks that fleet_frames_from_redis.py reads every entry of a `redis-cli XRANGE` dump.

    python deploy/drills/tests/test_fleet_frames_from_redis.py

Each entry is printed as its stream id and then its field/value pairs, so an entry has an
odd number of quoted values; a reader that pairs values across entries loses every other one.
"""

import contextlib
import importlib.util
import io
import json
import pathlib
import sys
import tempfile
import unittest
from unittest import mock

HERE = pathlib.Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("fleet_frames_from_redis", HERE.parent / "fleet_frames_from_redis.py")
extractor = importlib.util.module_from_spec(spec)
spec.loader.exec_module(extractor)

# Multi-byte UTF-8, a quote and a backslash: redis-cli prints all three escaped.
LABEL = "café → \"A\"\\"


def quoted(text: str) -> str:
    """`text` as redis-cli prints a bulk string: quoted, escaped, non-ASCII as `\\xHH`."""
    out = []
    for byte in text.encode("utf-8"):
        ch = chr(byte)
        if ch in '"\\':
            out.append("\\" + ch)
        elif ch == "\n":
            out.append("\\n")
        elif 0x20 <= byte < 0x7F:
            out.append(ch)
        else:
            out.append(f"\\x{byte:02x}")
    return '"' + "".join(out) + '"'


def entry(n: int, stream_id: str, fields: list[tuple[str, str]]) -> list[str]:
    """One XRANGE entry as redis-cli prints it at position `n`."""
    lines = [f"{n:4d}) 1) {quoted(stream_id)}"]
    flat = [s for pair in fields for s in pair]
    for i, value in enumerate(flat, start=1):
        head = "      2) " if i == 1 else "         "
        lines.append(f"{head}{i}) {quoted(value)}")
    return lines


def frame(sim: int, robots: int = 0) -> dict:
    return {"sim_time_ms": sim, "robots": [{"robot_id": f"r{i}", "label": LABEL} for i in range(robots)]}


def dump(entries: list[tuple[str, list[tuple[str, str]]]]) -> bytes:
    lines = []
    for n, (stream_id, fields) in enumerate(entries, start=1):
        lines += entry(n, stream_id, fields)
    return ("\n".join(lines) + "\n").encode("utf-8")


def frame_entry(i: int, sim: int, seq: bool = False, robots: int = 0):
    fields = [("kind", "Frame"), ("payload", json.dumps(frame(sim, robots), ensure_ascii=False)), ("sim", str(sim))]
    if seq:
        fields.append(("seq", str(i)))
    return (f"1794233345388-{i}", fields)


def event_entry(i: int, sim: int, kind: str = "AlarmRaised"):
    payload = json.dumps({"type": kind, "envelope": {"sim_time": sim}, "alarm_code": "X"})
    return (f"1794233345388-{i}", [("kind", kind), ("payload", payload), ("sim", str(sim))])


def run_main(raw: bytes, *extra: str) -> tuple[int, list[dict]]:
    with tempfile.TemporaryDirectory() as directory:
        source = pathlib.Path(directory) / "dump.txt"
        output = pathlib.Path(directory) / "frames.jsonl"
        source.write_bytes(raw)
        argv = ["extract", str(source), str(output), *extra]
        with mock.patch.object(sys, "argv", argv), contextlib.redirect_stdout(io.StringIO()):
            code = extractor.main()
        frames = [json.loads(line) for line in output.read_text(encoding="utf-8").splitlines()]
    return code, frames


class Entries(unittest.TestCase):
    def test_every_entry_is_read_with_its_fields(self):
        raw = dump([frame_entry(0, 200), event_entry(1, 200), frame_entry(2, 400, seq=True), event_entry(3, 400, "AlarmCleared")])
        got = list(extractor.entries(io.BytesIO(raw)))
        self.assertEqual([sid for sid, _ in got], [b"1794233345388-0", b"1794233345388-1", b"1794233345388-2", b"1794233345388-3"])
        self.assertEqual([f[b"kind"] for _, f in got], [b"Frame", b"AlarmRaised", b"Frame", b"AlarmCleared"])
        self.assertEqual(got[2][1][b"seq"], b"2")
        self.assertEqual(json.loads(got[1][1][b"payload"])["type"], "AlarmRaised")

    def test_payload_escapes_and_utf8_come_back_intact(self):
        raw = dump([frame_entry(0, 200, robots=2)])
        (_, fields), = extractor.entries(io.BytesIO(raw))
        self.assertEqual(json.loads(fields[b"payload"]), frame(200, 2))


class Main(unittest.TestCase):
    def test_two_frames_in_a_row_are_both_kept(self):
        code, frames = run_main(dump([frame_entry(0, 200), frame_entry(1, 400)]))
        self.assertEqual(code, 0)
        self.assertEqual([f["sim_time_ms"] for f in frames], [200, 400])

    def test_frames_between_events_are_all_kept_in_order(self):
        entries = []
        n = 0
        for i in range(10):
            entries.append(frame_entry(n, 200 * (i + 1), seq=i % 3 == 0))
            n += 1
            for _ in range(i % 3):
                entries.append(event_entry(n, 200 * (i + 1)))
                n += 1
        code, frames = run_main(dump(entries))
        self.assertEqual(code, 0)
        self.assertEqual([f["sim_time_ms"] for f in frames], [200 * (i + 1) for i in range(10)])

    def test_sim_window_filters_frames(self):
        raw = dump([frame_entry(i, 200 * (i + 1)) for i in range(10)])
        code, frames = run_main(raw, "--from-sim-ms", "600", "--seconds", "0.6")
        self.assertEqual(code, 0)
        self.assertEqual([f["sim_time_ms"] for f in frames], [600, 800, 1000, 1200])

    def test_no_frame_is_a_failure(self):
        code, frames = run_main(dump([event_entry(0, 200)]))
        self.assertEqual(code, 1)
        self.assertEqual(frames, [])


if __name__ == "__main__":
    unittest.main()
