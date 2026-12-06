"""Protocol-parser tests only; these synthetic bytes are not native execution evidence."""

import subprocess
import unittest

from check_platform_io import fault_failures, nullguard_failures


class FaultDiagnosticTests(unittest.TestCase):
    def result(self, text=b"", status=0xC0000005, stdout=b""):
        return subprocess.CompletedProcess(
            ["original-fixture.exe"], status, stdout, text
        )

    def test_status_and_output_fail_independently(self):
        failed = fault_failures(self.result(b"unexpected", 0, b"unexpected"), False)
        self.assertEqual(
            failed, ["exception_status", "unexpected_stdout", "disabled_handler_stderr"]
        )
        self.assertEqual(fault_failures(self.result(), False), [])

    def test_single_frame_remains_failure(self):
        text = b"Windows exception 0x00000000c0000005\nnative stack:\n  0x0000000000000001\n"
        self.assertEqual(fault_failures(self.result(text), True), ["frame_count=1"])

    def test_named_frames_are_required_when_requested(self):
        text = (
            b"Windows exception 0x00000000c0000005\nnative stack:\n"
            b"  0x0000000000000001 fault_leaf + 0x0000000000000001\n"
            b"  0x0000000000000002 fault_middle + 0x0000000000000001\n"
        )
        self.assertEqual(
            fault_failures(self.result(text), True, ("fault_leaf", "fault_middle")), []
        )
        self.assertIn(
            "missing_symbol=absent",
            fault_failures(self.result(text), True, ("absent",)),
        )

    def test_symbol_substrings_do_not_count_as_named_frames(self):
        text = (
            b"Windows exception 0x00000000c0000005\nnative stack:\n"
            b"  0x0000000000000001 unrelated_fault_leaf + 0x0000000000000001\n"
            b"  0x0000000000000002 fault_middle + 0x0000000000000001\n"
        )
        self.assertIn(
            "missing_symbol=fault_leaf",
            fault_failures(self.result(text), True, ("fault_leaf",)),
        )

    def test_nullguard_is_not_native_seh(self):
        text = (
            b"tests\\platform-io\\windows-nullguard.jai:5: error: null pointer dereference: "
            b"write at address 0x1, just past null (a member of a null struct pointer?)\n"
        )
        result = self.result(text, 1)
        self.assertEqual(nullguard_failures(result), [])
        self.assertIn("exception_status", fault_failures(result, True))
        self.assertIn("nullguard_status", nullguard_failures(self.result(text)))
        self.assertIn(
            "nullguard_diagnostic", nullguard_failures(self.result(b"other error", 1))
        )

    def test_failure_notice_cannot_be_hidden_by_frames(self):
        text = (
            b"Windows exception 0x00000000c0000005\nnative stack:\n"
            b"  0x0000000000000001\n  0x0000000000000002\nnative unwind failed\n"
        )
        self.assertIn("unwind failed", fault_failures(self.result(text), True))
        self.assertIn(
            "stack truncated",
            fault_failures(
                self.result(
                    text.replace(
                        b"native unwind failed", b"native stack truncated at 64 frames"
                    )
                ),
                True,
            ),
        )

    def test_overflow_stack_may_be_truncated_but_other_faults_may_not(self):
        text = (
            b"stack overflow\nnative stack:\n  0x0000000000000001\n  0x0000000000000002\n"
            b"native stack truncated at 64 frames\n"
        )
        result = self.result(text, 0xC00000FD)
        self.assertEqual(fault_failures(result, True, overflow=True), [])
        self.assertIn("unwind failed", fault_failures(
            self.result(text.replace(b"truncated at 64 frames", b"unwind failed"), 0xC00000FD),
            True,
            overflow=True,
        ))


if __name__ == "__main__":
    unittest.main()


class PlaceFileTests(unittest.TestCase):
    def test_a_file_already_linked_to_the_source_is_left_alone(self):
        import os
        import tempfile
        from pathlib import Path

        from check_platform_io import place_file

        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "source.dll").write_bytes(b"library")
            os.link(root / "source.dll", root / "linked.dll")
            place_file(root / "source.dll", root / "linked.dll")
            place_file(root / "source.dll", root / "copied.dll")
            self.assertEqual((root / "linked.dll").read_bytes(), b"library")
            self.assertEqual((root / "copied.dll").read_bytes(), b"library")
