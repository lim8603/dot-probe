"""Checks that demo.py keeps its databases to this machine and to itself, and that it stops the
programs it started and no other.

    python deploy/tests/test_demo.py
"""

import contextlib
import importlib.util
import io
import json
import pathlib
import re
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

HERE = pathlib.Path(__file__).resolve().parent
DEPLOY = HERE.parent
spec = importlib.util.spec_from_file_location("demo", DEPLOY / "demo.py")
demo = importlib.util.module_from_spec(spec)
spec.loader.exec_module(demo)


def published(name: str) -> list[str]:
    """The port mappings of a compose file, as they are written."""
    return re.findall(r'^\s+- "([^"]*:\d+)"$', (DEPLOY / name).read_text(encoding="utf-8"), re.MULTILINE)


class DataTier(unittest.TestCase):
    def test_its_ports_are_this_machines_alone_and_checked_before_a_start(self):
        ports = published("docker-compose.demo.yml")
        self.assertEqual(len(ports), 3)
        for mapping in ports:
            address, host, _ = mapping.split(":")
            self.assertEqual(address, "127.0.0.1")
            self.assertIn(int(host), demo.PORTS)

    def test_every_database_asks_for_the_password_of_its_start(self):
        text = (DEPLOY / "docker-compose.demo.yml").read_text(encoding="utf-8")
        self.assertEqual(text.count("POSTGRES_PASSWORD: ${DEMO_PASSWORD-}"), 2)
        self.assertIn('"--requirepass", "${DEMO_PASSWORD-}"', text)
        with mock.patch.object(demo, "run") as run, contextlib.redirect_stdout(io.StringIO()):
            made = {demo.start_data_tier() for _ in range(2)}
        self.assertEqual(len(made), 2)
        self.assertIn(run.call_args.kwargs["env"]["DEMO_PASSWORD"], made)

    def test_no_answer_from_docker_is_not_that_nothing_runs(self):
        failed = subprocess.CompletedProcess([], 1, "", "cannot connect")
        with mock.patch.object(demo.shutil, "which", return_value="docker"), \
                mock.patch.object(demo.subprocess, "run", return_value=failed), \
                contextlib.redirect_stderr(io.StringIO()), self.assertRaises(SystemExit):
            demo.stop_data_tier()

    def test_a_start_that_fails_takes_down_what_it_started(self):
        for left in (None, SystemExit("still running")):
            with mock.patch.multiple(demo, check_tools=mock.DEFAULT, check_ports=mock.DEFAULT,
                                     start_data_tier=mock.DEFAULT, start=mock.DEFAULT, stop=mock.DEFAULT) as part, \
                    mock.patch.object(sys, "argv", ["demo.py", "--no-build"]), \
                    contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()), \
                    self.assertRaises(SystemExit) as ended:
                part["start"].side_effect = SystemExit("the seed failed")
                part["stop"].side_effect = [False, left]
                demo.main()
            self.assertEqual(part["stop"].call_count, 2)
            self.assertEqual(str(ended.exception), "the seed failed")

    def test_nothing_of_the_development_stack_is_named(self):
        text = (DEPLOY / "docker-compose.demo.yml").read_text(encoding="utf-8")
        self.assertNotIn("container_name", text)
        theirs = set(re.findall(r":-(\d+)\}", " ".join(published("docker-compose.yml"))))
        self.assertTrue(theirs)
        self.assertFalse(theirs & {mapping.split(":")[1] for mapping in published("docker-compose.demo.yml")})
        script = (DEPLOY / "demo.py").read_text(encoding="utf-8")
        for word in ("DROP DATABASE", "FLUSHDB", "probe-postgres", "probe-timescale", "probe-redis"):
            self.assertNotIn(word, script)


class Build(unittest.TestCase):
    def test_it_builds_to_where_the_programs_are_looked_for(self):
        # A person may have set another place for all their builds.
        with mock.patch.object(demo, "run") as run, contextlib.redirect_stdout(io.StringIO()):
            demo.build()
        command = [str(part) for part in run.call_args_list[0].args]
        self.assertIn("--target-dir", command)
        target = pathlib.Path(command[command.index("--target-dir") + 1])
        self.assertEqual(pathlib.Path(demo.binary("fleet-serve")).parent, target / "release")


class Programs(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.pids = pathlib.Path(folder.name) / "pids.json"
        patched = mock.patch.object(demo, "PIDS", self.pids)
        patched.start()
        self.addCleanup(patched.stop)
        apart = ({"creationflags": subprocess.CREATE_NEW_PROCESS_GROUP} if demo.WINDOWS
                 else {"start_new_session": True})
        self.process = subprocess.Popen([sys.executable, "-c", "import time; time.sleep(120)"], **apart)
        self.addCleanup(self.process.wait)
        self.addCleanup(self.process.kill)

    def keep(self, began):
        self.one = {"name": "x", "pid": self.process.pid, "began": began}
        self.pids.write_text(json.dumps([self.one]), encoding="utf-8")

    def stop(self) -> bool:
        with contextlib.redirect_stdout(io.StringIO()):
            return demo.stop_programs()

    def test_one_that_was_started_is_stopped_and_forgotten(self):
        self.keep(demo.began(self.process.pid))
        self.assertTrue(self.stop())
        self.assertIsNotNone(self.process.wait(5))
        self.assertIsNone(demo.began(self.process.pid))
        self.assertFalse(self.pids.exists())
        self.assertFalse(self.stop())

    def test_a_later_one_with_the_same_id_is_left_alone(self):
        for began in ("another time", None):
            self.keep(began)
            self.assertTrue(self.stop())
            self.assertIsNone(self.process.poll())
            self.assertFalse(self.pids.exists())

    def test_a_record_that_tells_nothing_holds_up_neither_stop_nor_start(self):
        old = json.dumps([{"name": "x", "pid": self.process.pid, "program": sys.executable}])
        for record in (old, old[:20], ""):
            self.pids.write_text(record, encoding="utf-8")
            self.assertTrue(self.stop())
            self.assertIsNone(self.process.poll())
            self.assertFalse(self.pids.exists())

    def test_one_that_does_not_stop_stays_on_record(self):
        self.keep(demo.began(self.process.pid))
        with mock.patch.object(demo, "end"), \
                mock.patch.object(demo.time, "monotonic", side_effect=range(0, 1000, 10)), \
                self.assertRaises(SystemExit) as ended:
            self.stop()
        self.assertIn(str(self.process.pid), str(ended.exception))
        self.assertEqual(json.loads(self.pids.read_text(encoding="utf-8")), [self.one])


if __name__ == "__main__":
    unittest.main()
