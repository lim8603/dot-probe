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

    def test_nothing_of_the_development_stack_is_named(self):
        text = (DEPLOY / "docker-compose.demo.yml").read_text(encoding="utf-8")
        self.assertNotIn("container_name", text)
        theirs = set(re.findall(r":-(\d+)\}", " ".join(published("docker-compose.yml"))))
        self.assertTrue(theirs)
        self.assertFalse(theirs & {mapping.split(":")[1] for mapping in published("docker-compose.demo.yml")})
        script = (DEPLOY / "demo.py").read_text(encoding="utf-8")
        for word in ("DROP DATABASE", "FLUSHDB", "probe-postgres", "probe-timescale", "probe-redis"):
            self.assertNotIn(word, script)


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
