"""The cargo test workflow supplies the real formatter that LSP integration tests drive."""
import types
import unittest
from pathlib import Path
from unittest.mock import patch

import dev


class TestToolsTests(unittest.TestCase):
    def test_formatter_is_ready_before_cargo_tests_start(self):
        events = []
        args = types.SimpleNamespace(
            suite="cargo", crate="jai-language-server", filter=[], jobs="4",
            partition="slice:3/6", expr=None,
        )
        with patch.object(dev.shutil, "which", return_value="nextest"), \
             patch.object(dev, "ensure_jaifmt", side_effect=lambda jobs: events.append(("formatter", jobs))), \
             patch.object(dev, "run", side_effect=lambda cmd, env=None: events.append(("run", cmd)) or 0):
            self.assertEqual(dev.cmd_test(args), 0)
        nextest = next(i for i, (_, cmd) in enumerate(events) if cmd[:3] == ["cargo", "nextest", "run"])
        self.assertIn(("formatter", "4"), events[:nextest])

    def test_the_formatter_tests_do_not_rebuild_the_jaic_the_run_built(self):
        # `ensure-jaifmt` runs from inside the suite, and its `cargo build -p jaic-cli` replaced
        # target/debug/jaic while other tests were starting it.
        for declared, builds in (("1", 0), ("", 1)):
            with self.subTest(declared=declared):
                with patch.dict(dev.os.environ, {"JAIC_TEST_BINARIES_BUILT": declared}), \
                     patch.object(dev, "cargo_binary", return_value=Path(__file__)), \
                     patch.object(dev, "cargo_build", return_value=0) as cargo_build, \
                     patch.object(dev, "rebuild_jaifmt", return_value=True):
                    dev.ensure_jaifmt("4")
                self.assertEqual(cargo_build.call_count, builds)


if __name__ == "__main__":
    unittest.main()
