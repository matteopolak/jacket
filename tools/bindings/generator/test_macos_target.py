import unittest

import generate


class MacosTarget(unittest.TestCase):
    def minimum(self):
        return generate.MANIFEST.host('macos_sdk')['minimum_version']

    def test_the_target_names_the_deployment_minimum_the_manifest_pins(self):
        self.assertEqual(generate.macos_target(), f'--target=arm64-apple-macos{self.minimum()}')
        self.assertEqual(generate.macos_target('x86_64'), f'--target=x86_64-apple-macos{self.minimum()}')

    def test_every_macos_reading_names_the_minimum_so_the_host_system_does_not_pick_it(self):
        _, targets = generate.TARGETS['POSIX_macos']
        self.assertEqual([arguments for _, arguments in targets],
                         [[generate.macos_target('arm64')], [generate.macos_target('x86_64')]])

    def test_the_syswm_reading_uses_it_too(self):
        self.assertIn(generate.macos_target(), generate.SYSWM_MACOS_ARGUMENTS)


class UnpinnedSdk(unittest.TestCase):
    def test_a_development_sdk_is_taken_without_the_pin_and_marks_the_output(self):
        from pathlib import Path
        generate.UNPINNED_SDK = Path('/somewhere/MacOSX.sdk')
        try:
            self.assertEqual(generate.macos_sdk(), '/somewhere/MacOSX.sdk')
        finally:
            generate.UNPINNED_SDK = None
        self.assertIn('never commit', generate.UNPINNED_NOTE)

    def test_the_manifest_pins_the_headers_of_the_sdk(self):
        digest = generate.MANIFEST.host('macos_sdk')['headers_sha256']
        self.assertRegex(digest, '^[0-9a-f]{64}$')


if __name__ == '__main__':
    unittest.main()
