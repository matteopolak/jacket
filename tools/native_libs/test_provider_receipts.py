"""NEW receipt/protocol unit tests. These are not native SDK/device evidence."""

import importlib.util
import os
import json
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest import mock
from toolkit.repo import ROOT, cargo_target_dir

spec = importlib.util.spec_from_file_location("audio_builder", ROOT / "tools/native_libs/audio_build_native.py")
builder = importlib.util.module_from_spec(spec)
spec.loader.exec_module(builder)


def builder_complete_line():
    return "native-device-opened: SDK pause/resume, fresh discovery and controlled reopen passed"


class ObjectiveCFlagTests(unittest.TestCase):
    def test_the_focus_query_is_compiled_without_selector_stubs(self):
        # Selector stubs make Apple's linker give `objc_msgSend` a second slot, and which one the program's own code
        # reads then differs from one link of the same objects to the next.
        compiled = {}

        def record(arguments, owned=True):
            if "-c" not in arguments:
                raise InterruptedError
            compiled[str(arguments[arguments.index("-c") + 1]).rsplit("/", 1)[-1]] = arguments

        target = next(name for name, entry in builder.PLAN["platforms"].items() if entry["os"] == "macos")
        with tempfile.TemporaryDirectory() as folder, \
                mock.patch.object(builder, "command", record), mock.patch.object(builder, "verify_object"), \
                self.assertRaises(InterruptedError):
            builder.build(target, Path(folder), ["cc"], ["ar"])
        self.assertIn("-fno-objc-msgsend-selector-stubs", compiled["focus.m"])
        self.assertNotIn("-fno-objc-msgsend-selector-stubs", compiled["output.c"])


class ReceiptTests(unittest.TestCase):
    def setUp(self):
        target = tempfile.TemporaryDirectory()
        self.addCleanup(target.cleanup)
        patched = mock.patch.dict(os.environ, {"CARGO_TARGET_DIR": target.name})
        patched.start()
        self.addCleanup(patched.stop)

    def test_child_scratch_uses_configured_build_root(self):
        environment = builder.native_environment()
        scratch = builder.build_root() / "audio-native/tmp"
        for name in ("TMPDIR", "TMP", "TEMP"):
            self.assertEqual(environment[name], str(scratch))

    def test_a_cached_decoder_of_an_older_pin_is_fetched_again(self):
        text = b"the pinned text"
        pin = {"repository": "owner/name", "revision": "abc",
               "files": {name: builder.sha256_bytes(text) for name in ("stb_vorbis.c", "LICENSE")}}
        out = builder.build_root() / "out"
        cached = builder.build_root() / "audio-native/official-c-dependencies/stb_vorbis.c"
        cached.parent.mkdir(parents=True)
        cached.write_bytes(b"the text of an older pin")

        with mock.patch.object(builder, "Manifest") as manifest, \
                mock.patch.dict(os.environ, {"XDG_CACHE_HOME": str(builder.build_root() / "cache")}), \
                mock.patch("toolkit.download.fetch", return_value=text) as fetch:
            manifest.return_value.pin.return_value = pin
            self.assertEqual(builder.opaque_decoder(out).read_bytes(), text)
            # Both files have one text, so one download gives both.
            self.assertEqual(fetch.call_count, 1)
            builder.opaque_decoder(out)
            self.assertEqual(fetch.call_count, 1)

    def test_failure_is_written_before_it_is_raised(self):
        scratch = cargo_target_dir() / "audio-provider-proof/receipt-tests"
        scratch.mkdir(parents=True, exist_ok=True)
        record = {"kind": "receipt unit test (not native evidence)", "exit_code": 0,
                  "failure_reasons": ["stderr_nonempty"], "stderr": "unclassified diagnostic\n"}
        with tempfile.TemporaryDirectory(dir=scratch) as directory:
            out = Path(directory)
            with self.assertRaisesRegex(RuntimeError, "stderr_nonempty"):
                builder.write_runtime_receipt(out, "proof.json", record)
            self.assertEqual(json.loads((out / "proof.json").read_text(encoding="utf-8")), record)

    def test_exit_zero_diagnostic_is_preserved_and_fails(self):
        result = subprocess.CompletedProcess([], 0, "", "unclassified SDK diagnostic\n")
        receipt = builder.sdk_runtime_receipt(result, "linux-x64", False, {})
        self.assertEqual(receipt["stderr"], result.stderr)
        self.assertIn("stderr_nonempty", receipt["failure_reasons"])
        self.assertFalse(receipt["runtime_passed"])
        self.assertEqual(receipt["outcome"], "failed")

    def test_optional_unavailable_is_not_native_success(self):
        result = subprocess.CompletedProcess([], 0, "native-device-unavailable (-2)\n", "")
        receipt = builder.sdk_runtime_receipt(result, "linux-x64", False, {})
        self.assertFalse(receipt["device_opened"])
        self.assertFalse(receipt["runtime_passed"])
        self.assertEqual(receipt["outcome"], "unavailable")

    def test_diagnostics_of_a_host_with_no_device_do_not_fail(self):
        alsa = "ALSA lib pcm.c:2664:(snd_pcm_open_noupdate) Unknown PCM default\n"
        result = subprocess.CompletedProcess([], 0, "native-device-unavailable (-2)\n", alsa)
        receipt = builder.sdk_runtime_receipt(result, "linux-x64", False, {})
        self.assertEqual(receipt["stderr"], alsa)
        self.assertEqual(receipt["failure_reasons"], [])
        self.assertEqual(receipt["outcome"], "unavailable")
        required = builder.sdk_runtime_receipt(result, "linux-x64", True, {})
        self.assertEqual(required["outcome"], "failed")

    def test_diagnostics_of_a_stream_that_opened_still_fail(self):
        stdout = "native-device-acquired\nnative-device-acquired\n" + builder_complete_line() + "\n"
        result = subprocess.CompletedProcess([], 0, stdout, "ALSA lib pcm.c: underrun\n")
        receipt = builder.sdk_runtime_receipt(result, "linux-x64", False, {})
        self.assertIn("stderr_nonempty", receipt["failure_reasons"])
        self.assertEqual(receipt["outcome"], "failed")

    def test_required_device_is_enforced_independently(self):
        result = subprocess.CompletedProcess([], 0, "native-device-unavailable (-2)\n", "")
        receipt = builder.sdk_runtime_receipt(result, "linux-x64", True, {})
        self.assertIn("required_device_protocol_incomplete", receipt["failure_reasons"])
        self.assertEqual(receipt["outcome"], "failed")

    def test_unknown_output_is_not_a_success(self):
        result = subprocess.CompletedProcess([], 0, "unexpected output\n", "")
        receipt = builder.sdk_runtime_receipt(result, "linux-x64", False, {})
        self.assertIn("unexpected_stdout", receipt["failure_reasons"])
        self.assertFalse(receipt["runtime_passed"])


if __name__ == "__main__":
    unittest.main()
