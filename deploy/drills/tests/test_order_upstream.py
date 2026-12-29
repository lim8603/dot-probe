"""Offline tests of the drills' upstream: python deploy/drills/tests/test_order_upstream.py"""

import json
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import order_upstream as drill  # noqa: E402

END = {"externalId": "a", "state": "ORDER_FAILED", "endReason": "END_REASON_EMERGENCY_STOP",
       "payloadLocation": {"kind": "PAYLOAD_PLACE_ORIGIN", "target": "N6"}, "seq": "7"}


class Told(unittest.TestCase):
    def test_only_the_ends_of_the_order_asked_for_count(self):
        under_way = {"externalId": "a", "state": "ORDER_PROCESSING"}
        self.assertEqual(drill.ends_told([under_way, END], "a"), ["ORDER_FAILED"])
        for never in ([], [under_way], [{**END, "externalId": "b"}], [{"externalId": "a"}]):
            self.assertEqual(drill.ends_told(never, "a"), [], never)


class Stream(unittest.TestCase):
    def test_objects_come_whole_whatever_the_reads_cut(self):
        text = json.dumps(END, indent=2) + "\n" + json.dumps({"seq": "8"}, indent=2) + "\n"
        for cut in range(len(text)):
            first, rest = drill.objects(text[:cut])
            then, left = drill.objects(rest + text[cut:])
            self.assertEqual((first + then, left.strip()), ([END, {"seq": "8"}], ""), cut)

    def test_the_stream_goes_on_from_the_last_status_it_had(self):
        upstream = drill.Upstream()
        for status in (END, {"externalId": "b", "seq": "5"}, {"externalId": "c"}):
            upstream._take(status)
        self.assertEqual(upstream.cursor, 7)
        self.assertEqual(len(upstream.statuses), 3)


if __name__ == "__main__":
    unittest.main()
