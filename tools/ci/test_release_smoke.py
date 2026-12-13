import unittest

import release_smoke as smoke


class Sums(unittest.TestCase):
    def test_sha256sum_lines_are_read_by_asset_name(self):
        text = f"{'a' * 64}  jacket-linux-x64.tar.gz\n{'B' * 64} *jacket-windows-x64.zip\nnot a line\n"
        self.assertEqual(
            smoke.parse_sums(text),
            {"jacket-linux-x64.tar.gz": "a" * 64, "jacket-windows-x64.zip": "b" * 64},
        )


class Names(unittest.TestCase):
    def test_archive_names_follow_the_platform(self):
        self.assertEqual(smoke.asset_name("windows-arm64"), "jacket-windows-arm64.zip")
        self.assertEqual(smoke.asset_name("macos-x64"), "jacket-macos-x64.tar.gz")


class Published(unittest.TestCase):
    def test_a_successful_publish_job_means_a_release_exists(self):
        jobs = [
            {"name": "build (linux-x64)", "conclusion": "success"},
            {"name": "publish", "conclusion": "success"},
        ]
        self.assertTrue(smoke.run_published(jobs))

    def test_a_run_whose_publish_was_skipped_has_no_release(self):
        # A forced tag update: the build jobs ran, `publish` did not.
        jobs = [
            {"name": "build (linux-x64)", "conclusion": "success"},
            {"name": "publish", "conclusion": "skipped"},
        ]
        self.assertFalse(smoke.run_published(jobs))
        self.assertFalse(smoke.run_published([]))


class Tpde(unittest.TestCase):
    def test_a_jaic_without_tpde_is_recognised(self):
        self.assertTrue(smoke.tpde_missing("error: this jaic was built without TPDE\nhelp: build"))
        self.assertTrue(smoke.tpde_missing("error: `-backend` takes llvm or cranelift, not `tpde`"))
        self.assertFalse(smoke.tpde_missing("error: TPDE could not compile this build: boom"))
        self.assertFalse(smoke.tpde_missing(""))


if __name__ == "__main__":
    unittest.main()
