"""The upstream of a drill's orders: takes the fleet's order status stream as a host system
does and keeps every status it was sent (See ADR-077).

The fleet's own record of a status sent shows that it was put on the stream, not that anybody
had it. This listens on the stream itself, and after a restart of the fleet goes on from the
last status it had, so what it holds is what an upstream was told.

    python deploy/drills/order_upstream.py <out.jsonl>     until it is stopped (Ctrl-C)
"""

import json
import subprocess
import sys
import threading
import time

from robot_sim_orders import FLEET, REPO

AGAIN_S = 0.5


def objects(text: str) -> tuple[list[dict], str]:
    """The whole JSON objects at the start of `text`, and what is left of it."""
    found, decoder = [], json.JSONDecoder()
    while text := text.lstrip():
        try:
            one, end = decoder.raw_decode(text)
        except ValueError:
            break
        found.append(one)
        text = text[end:]
    return found, text


def judge_told_of_stop(statuses: list[dict], order: str) -> list[str]:
    """What failed of the upstream being told how `order` ended, stopped before its payload was
    aboard: that it ended, that a stop did it, and that the payload is where it was."""
    ends = [s for s in statuses if s.get("externalId") == order and s.get("state") == "ORDER_FAILED"]
    if not ends:
        return ["the upstream was never told that the order whose payload was not aboard ended"]
    end, failed = ends[-1], []
    if end.get("endReason") != "END_REASON_EMERGENCY_STOP":
        failed.append(f"the upstream was told that it ended by {end.get('endReason')}, not by the stop")
    place = end.get("payloadLocation") or {}
    if place.get("kind") != "PAYLOAD_PLACE_ORIGIN":
        failed.append(f"the upstream was told that its payload is {place or 'nowhere'}, not where it was")
    return failed


class Upstream:
    """Listens from `start` to `stop`; `statuses` = all it was sent, in order."""

    def __init__(self, out=None):
        self.statuses: list[dict] = []
        self.out, self.cursor = out, 0
        self.ended = threading.Event()
        self.stream: subprocess.Popen | None = None

    def start(self) -> None:
        threading.Thread(target=self._run, daemon=True).start()

    def stop(self) -> None:
        self.ended.set()
        if self.stream:
            self.stream.kill()

    def _run(self) -> None:
        while not self.ended.is_set():
            self.stream = subprocess.Popen(
                ["grpcurl", "-plaintext", "-import-path", str(REPO / "proto"), "-proto", "order.proto",
                 "-d", json.dumps({"after_seq": self.cursor}), FLEET,
                 "probe.order.OrderService/StreamOrderStatus"],
                stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True, encoding="utf-8",
                errors="replace")
            rest = ""
            for line in self.stream.stdout:
                rest += line
                # An object ends with a brace of its own at the start of a line.
                if line.startswith("}"):
                    found, rest = objects(rest)
                    for status in found:
                        self._take(status)
            self.stream.wait()
            self.ended.wait(AGAIN_S)

    def _take(self, status: dict) -> None:
        self.cursor = max(self.cursor, int(status.get("seq") or 0))
        self.statuses.append(status)
        if self.out:
            self.out.write(json.dumps({"heard_at": time.time(), **status}) + "\n")
            self.out.flush()


def main() -> None:
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    with open(sys.argv[1], "x", encoding="utf-8") as out:
        upstream = Upstream(out)
        upstream.start()
        try:
            while True:
                time.sleep(1)
        except KeyboardInterrupt:
            pass
        finally:
            upstream.stop()


if __name__ == "__main__":
    main()
