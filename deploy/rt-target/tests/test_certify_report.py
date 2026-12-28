"""Checks certify-report.py's reading of rtla timerlat's auto analysis.

    python deploy/rt-target/tests/test_certify_report.py

The samples follow the format strings of rtla's timerlat_aa.c (Linux 7.0); samples/ holds
what rtla wrote on the real-time target PC.
"""

import importlib.util
import pathlib
import unittest

HERE = pathlib.Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("certify_report", HERE.parent / "certify-report.py")
certify_report = importlib.util.module_from_spec(spec)
spec.loader.exec_module(certify_report)
trace_cause = certify_report.trace_cause

THREAD = """\
## CPU 7 hit stop tracing, analyzing it ##
  IRQ handler delay:                                        1.00 us (0.25 %)
  IRQ latency:                                              2.00 us
  Timerlat IRQ duration:                                    3.00 us (0.75 %)
  Blocking thread:                                        390.00 us (97.50 %)
                         worker:42                        390.00 us
  IRQ interference                                          5.00 us (1.25 %)
------------------------------------------------------------------------
  Thread latency:                                         400.00 us (100%)

"""

IRQ = """\
## CPU 6 hit stop tracing, analyzing it ##
  IRQ handler delay:                                        4.00 us (1.30 %)
  IRQ latency:                                              2.00 us
  Blocking thread:
                           idle:0
  NMI interference                                          1.00 us (0.30 %)
------------------------------------------------------------------------
     IRQ latency:                                         310.00 us (100%)

"""

TAIL = """\
Max timerlat IRQ latency from idle: 12.00 us in cpu 3

Printing CPU tasks:
    [000]                swapper:0
"""


class TraceCause(unittest.TestCase):
    def test_a_thread_latency_is_read_from_below_the_line(self):
        self.assertEqual(
            trace_cause(THREAD + TAIL),
            "CPU 7, Thread latency 400.00 us, blocked by worker:42 390.00 us",
        )

    def test_an_irq_latency_is_the_total_not_the_part_above_the_line(self):
        self.assertEqual(
            trace_cause(IRQ + TAIL),
            "CPU 6, IRQ latency 310.00 us, blocked by idle:0",
        )

    def test_the_next_cpu_analysis_does_not_lend_its_total(self):
        cut = THREAD.split("-----")[0]
        self.assertEqual(
            trace_cause(cut + IRQ + TAIL),
            "CPU 7, blocked by worker:42 390.00 us",
        )

    def test_the_real_target_pcs_output_gives_the_total(self):
        # rtla 7.0 on the real-time target PC, under load, with a 20 us threshold.
        text = (HERE / "samples" / "cause-thread-latency.txt").read_text()
        self.assertEqual(
            trace_cause(text),
            "CPU 2, Thread latency 22.06 us, blocked by stress-ng-vm:6034 1.55 us",
        )

    def test_a_phase_with_none_past_the_threshold_reads_the_summary(self):
        summary = "  6  1 2 3 4 5 6 7 8 9 30\nALL  1 2 3 4 5 6 7 8 9 41\n"
        self.assertEqual(
            trace_cause(summary),
            "none past the threshold (worst wake-up 41 us)",
        )


if __name__ == "__main__":
    unittest.main()
