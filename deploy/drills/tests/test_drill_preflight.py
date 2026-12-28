"""Checks the drill preflight's reading of the solutions table, offline.

    python deploy/drills/tests/test_drill_preflight.py

Every redraw retires the solution it replaces under the same name, so the table
holds many of one name. The preflight must point at the one in use: told to
start a retired one, the Solution refuses it (409). One name may also be live on
two backgrounds at once, for a solution is live per background: then the
preflight names no start until told which one the drill runs, and checks only
that one.
"""

import importlib.util
import pathlib
import tempfile
import unittest
import unittest.mock

HERE = pathlib.Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("drill_preflight", HERE.parent / "drill_preflight.py")
preflight = importlib.util.module_from_spec(spec)
spec.loader.exec_module(preflight)

INSTALL = "inst-1"


def row(sid: str, name: str, state: str, lifecycle: str, install: str = INSTALL) -> list[str]:
    return [sid, name, state, install, lifecycle]


class Recorded(preflight.Report):
    def __init__(self):
        super().__init__()
        self.lines: list[tuple[str, str, str]] = []

    def ok(self, what: str) -> None:
        self.lines.append(("ok", what, ""))

    def warn(self, what: str, fix: str) -> None:
        super().warn(what, fix)
        self.lines.append(("warn", what, fix))

    def stop(self, what: str, fix: str) -> None:
        super().stop(what, fix)
        self.lines.append(("stop", what, fix))


def check(rows: list[list[str]], solution_id: str | None = None) -> Recorded:
    report = Recorded()
    with unittest.mock.patch.object(preflight, "sql", return_value=rows):
        preflight.solutions(report, "dev-robot-cells", solution_id=solution_id)
    return report


class Robots(unittest.TestCase):
    def check(self, recorded: str | None, rows: list[list[str]]) -> Recorded:
        report = Recorded()
        with tempfile.TemporaryDirectory() as folder:
            path = pathlib.Path(folder) / "stack.robots"
            if recorded is not None:
                path.write_text(recorded, encoding="utf-8")
            with unittest.mock.patch.object(preflight, "sql", return_value=rows), \
                    unittest.mock.patch.object(preflight, "STACK_ROBOTS", path):
                preflight.robots(report)
        return report

    def test_the_stack_must_run_each_robot_under_its_instance_id(self):
        rows = [["CONDUIT-02", "b"], ["CONDUIT-01", "a"]]
        self.assertEqual([kind for kind, _, _ in self.check("a\nb\n", rows).lines], ["ok"])
        for running, known in (("x\nb\n", rows), ("b\na\n", rows), ("a\nb\n", rows[:1])):
            report = self.check(running, known)
            self.assertEqual(report.stops, 1, (running, known))
            self.assertIn("CONDUIT-01", report.lines[0][1])

    def test_a_stack_of_an_outside_roster_is_not_judged(self):
        self.assertEqual(self.check("", []).lines, [])
        self.assertEqual(self.check(None, []).lines, [])


class Solutions(unittest.TestCase):
    def test_the_live_one_is_named_past_retired_ones_of_its_name(self):
        report = check([
            row("retired-a", "dev-robot-cells", "Stopped", "retired"),
            row("live-b", "dev-robot-cells", "Stopped", "live"),
            row("retired-c", "dev-robot-cells", "Stopped", "retired"),
        ])
        warned = [fix for kind, _, fix in report.lines if kind == "warn"]
        self.assertEqual(len(warned), 1, report.lines)
        self.assertIn("/solutions/live-b/start", warned[0])

    def test_a_running_live_one_passes(self):
        report = check([
            row("retired-a", "dev-robot-cells", "Stopped", "retired"),
            row("live-b", "dev-robot-cells", "Running(Live)", "live"),
        ])
        self.assertEqual(report.stops + report.warnings, 0, report.lines)

    def test_every_one_retired_asks_for_a_seed_not_a_start(self):
        report = check([
            row("retired-a", "dev-robot-cells", "Stopped", "retired"),
            row("retired-b", "dev-robot-cells", "Stopped", "retired"),
        ])
        self.assertEqual(report.stops, 1, report.lines)
        fixes = " ".join(fix for _, _, fix in report.lines)
        self.assertIn("seed-protocol-port.ps1", fixes)
        self.assertNotIn("/start", fixes)

    def test_a_draft_left_by_a_redraw_is_named_when_none_is_live(self):
        report = check([
            row("retired-a", "dev-robot-cells", "Stopped", "retired"),
            row("draft-b", "dev-robot-cells", "Stopped", "draft"),
        ])
        fixes = " ".join(fix for _, _, fix in report.lines)
        self.assertNotIn("retired-a", fixes)
        self.assertIn("seed-protocol-port.ps1", fixes)


class SameNameLiveTwice(unittest.TestCase):
    STOPPED = row("live-a", "dev-robot-cells", "Stopped", "live", "inst-1")
    RUNNING = row("live-b", "dev-robot-cells", "Running(Live)", "live", "inst-2")

    def test_two_live_of_the_name_stop_with_no_start_named_either_way_round(self):
        for rows in ([self.STOPPED, self.RUNNING], [self.RUNNING, self.STOPPED]):
            report = check(rows)
            self.assertGreater(report.stops, 0, report.lines)
            self.assertFalse(any("/start" in fix for _, _, fix in report.lines), report.lines)
            fixes = " ".join(fix for _, _, fix in report.lines)
            self.assertIn("--solution-id", fixes)

    def test_the_running_one_named_by_id_passes(self):
        for rows in ([self.STOPPED, self.RUNNING], [self.RUNNING, self.STOPPED]):
            report = check(rows, "live-b")
            self.assertEqual(report.stops, 0, report.lines)
            self.assertFalse(any("/start" in fix for _, _, fix in report.lines), report.lines)
            self.assertIn(("ok", "dev-robot-cells is Running(Live)", ""), report.lines)

    def test_the_stopped_one_named_by_id_is_kept_from_starting_by_the_running_one(self):
        report = check([self.RUNNING, self.STOPPED], "live-a")
        stopped = [fix for kind, _, fix in report.lines if kind == "stop"]
        self.assertEqual(len(stopped), 1, report.lines)
        self.assertIn("/solutions/live-b/stop", stopped[0])

    def test_an_id_not_of_the_name_stops(self):
        report = check([self.STOPPED, self.RUNNING], "live-z")
        self.assertEqual(report.stops, 1, report.lines)
        self.assertFalse(any("/start" in fix for _, _, fix in report.lines), report.lines)


if __name__ == "__main__":
    unittest.main()
