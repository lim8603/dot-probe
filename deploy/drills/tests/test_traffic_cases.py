"""Checks what traffic_cases.py counts off a run's frames and route-change notes.

    python deploy/drills/tests/test_traffic_cases.py
"""

import importlib.util
import json
import pathlib
import unittest

HERE = pathlib.Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("traffic_cases", HERE.parent / "traffic_cases.py")
cases = importlib.util.module_from_spec(spec)
spec.loader.exec_module(cases)


def stall(source, raised, **params):
    return {"source": source, "code": "robot_drive_stalled", "raised_at_ms": raised, "params": params}


def frame(wall, *alarms):
    return {"wall_time_ms": wall, "alarms": list(alarms)}


def changed(**params):
    return {"type": "AlarmRaised", "alarm_code": "robot_route_changed", "params": params}


class Count(unittest.TestCase):
    def count(self, frames=(), events=()):
        counter = cases.Counter()
        for f in frames:
            counter.frame(f)
        for e in events:
            counter.event(e)
        return counter

    def test_a_stall_is_counted_once_however_many_frames_show_it(self):
        node = stall("a", 1, variant="traffic_node", nodes="N4")
        counter = self.count([frame(1000, node), frame(1200, node), frame(1400, node)])
        by_case, by_place = counter.tables()
        self.assertEqual([(n, dict(r)) for n, r in by_case], [("(unnamed)", {"total": 1, "stall": 1})])
        self.assertEqual([n for n, _ in by_place], ["node N4"])

    def test_the_robots_of_one_ring_are_one_stall(self):
        ring = dict(variant="traffic_ring", ring="R-1, R-2", nodes="E1, E2", case="TC-12")
        frames = [frame(1000, stall("a", 1, **ring)), frame(1200, stall("a", 1, **ring), stall("b", 2, **ring))]
        by_case, by_place = self.count(frames).tables()
        self.assertEqual([(n, r["total"]) for n, r in by_case], [("TC-12", 1)])
        self.assertEqual([(n, r["total"]) for n, r in by_place], [("node E1", 1), ("node E2", 1)])

    def test_a_ring_that_forms_again_later_counts_again(self):
        ring = dict(variant="traffic_ring", ring="R-1, R-2", nodes="E1", case="TC-12")
        frames = [frame(1000, stall("a", 1, **ring)), frame(60_000, stall("a", 59_000, **ring))]
        by_case, _ = self.count(frames).tables()
        self.assertEqual(by_case[0][1]["total"], 2)

    def test_a_wait_that_turns_into_a_ring_is_counted_as_the_ring(self):
        frames = [frame(1000, stall("a", 1, variant="traffic_node", nodes="N1")),
                  frame(1200, stall("a", 1, variant="traffic_ring", ring="R-1", nodes="N1, N2", case="TC-14"))]
        by_case, by_place = self.count(frames).tables()
        self.assertEqual([(n, r["total"]) for n, r in by_case], [("TC-14", 1)])
        self.assertEqual([n for n, _ in by_place], ["node N1", "node N2"])

    def test_a_stall_named_by_a_case_alone_counts_and_one_off_traffic_does_not(self):
        frames = [frame(1000, stall("a", 1, case="TC-30", link="A → M"),
                        stall("b", 1, variant="restored"), stall("c", 1, limit_s="30"))]
        by_case, by_place = self.count(frames).tables()
        self.assertEqual([n for n, _ in by_case], ["TC-30"])
        self.assertEqual([n for n, _ in by_place], ["link A → M"])

    def test_a_link_stands_for_the_node_it_ends_at(self):
        self.assertEqual(cases.places({"nodes": "N2, N9", "link": "N1 → N2", "zones": "Z"}),
                         ["link N1 → N2", "node N9", "zone Z"])

    def test_route_changes_of_traffic_are_counted_as_resolved_and_the_others_left_out(self):
        events = [changed(variant="robots", nodes="N4", case="TC-14"),
                  changed(variant="gives_way", node="W1", nodes="N4", protective_stop="true"),
                  changed(variant="stopped", zones="Z"),
                  changed(variant="door", door="D-1"),
                  changed(variant="link", nodes="N4"),
                  {"type": "AlarmCleared", "alarm_code": "robot_route_changed"}]
        by_case, by_place = self.count(events=events).tables()
        self.assertEqual({n: r["total"] for n, r in by_case}, {"TC-14": 1, "(unnamed)": 2})
        self.assertEqual([(n, dict(r)) for n, r in by_place],
                         [("node N4", {"total": 2, "resolved": 2, "field": 1}),
                          ("zone Z", {"total": 1, "resolved": 1})])

    def test_a_robot_that_comes_no_nearer_is_told_once_and_is_no_wait(self):
        lost = stall("a", 1, variant="no_nearer", holders="b")
        counter = self.count([frame(1000, lost), frame(1200, lost)],
                             [changed(variant="robots") | {"source": "a"}] * 3)
        self.assertEqual(counter.no_nearer, {("a", 1): "b"})
        self.assertEqual(counter.stalls, {})
        self.assertIn("robots whose work came no nearer: 1", counter.report())
        self.assertIn("sent round most often: a, 3 times", counter.report())

    def test_tables_put_the_most_first(self):
        events = [changed(variant="robots", nodes="B", case="TC-25"),
                  changed(variant="robots", nodes="A", case="TC-14"),
                  changed(variant="robots", nodes="A", case="TC-14")]
        by_case, by_place = self.count(events=events).tables()
        self.assertEqual([n for n, _ in by_case], ["TC-14", "TC-25"])
        self.assertEqual([n for n, _ in by_place], ["node A", "node B"])

    def test_a_dump_is_read_entry_by_entry(self):
        def quoted(text):
            return '"' + text.replace("\\", "\\\\").replace('"', '\\"') + '"'

        entry = [("Frame", json.dumps(frame(1000, stall("a", 1, variant="traffic_node", nodes="N4")))),
                 ("AlarmRaised", json.dumps(changed(variant="robots", nodes="N4")))]
        lines = []
        for i, (kind, payload) in enumerate(entry, 1):
            lines += [f' {i}) 1) "{i}-0"', '    2) 1) "kind"', f"       2) {quoted(kind)}",
                      '       3) "payload"', f"       4) {quoted(payload)}"]
        by_case, by_place = cases.read([line.encode() for line in lines]).tables()
        self.assertEqual([(n, dict(r)) for n, r in by_place],
                         [("node N4", {"total": 2, "stall": 1, "resolved": 1})])
        self.assertIn("node N4", cases.read([line.encode() for line in lines]).report())


if __name__ == "__main__":
    unittest.main()
