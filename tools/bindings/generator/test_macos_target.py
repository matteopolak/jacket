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


class IosTarget(unittest.TestCase):
    def minimum(self):
        return generate.MANIFEST.host('ios_sdk')['minimum_version']

    def test_the_posix_readings_are_the_device_and_the_intel_simulator(self):
        _, targets = generate.TARGETS['POSIX_ios']
        self.assertEqual([arguments for _, arguments in targets],
                         [[f'--target=arm64-apple-ios{self.minimum()}'],
                          [f'--target=x86_64-apple-ios{self.minimum()}-simulator']])

    def test_the_comment_of_an_ios_file_names_the_iphoneos_sdk(self):
        comment = generate.header_comment([], ios=True)
        self.assertIn('iPhoneOS SDK', comment)
        self.assertNotIn('macOS', comment)
        self.assertIn('iPhoneSimulator', generate.header_comment([], ios=True, simulator=True))

    def test_the_macos_comment_stays_the_macos_one(self):
        self.assertIn('macOS SDK', generate.header_comment([]))

    def test_the_manifest_pins_both_sdks(self):
        for pin in ('ios_sdk', 'ios_simulator_sdk'):
            self.assertRegex(generate.MANIFEST.host(pin)['headers_sha256'], '^[0-9a-f]{64}$')

    def test_the_posix_headers_of_ios_leave_out_those_its_sdk_lacks(self):
        text = (generate.ROOT / 'tools/bindings/generator/generate.jai').read_text(encoding='utf-8')
        ios = text.split('POSIX_IOS_HEADERS :: string.[', 1)[1].split('];', 1)[0]
        self.assertNotIn('libproc.h', ios)
        self.assertIn('libproc.h', text.split('POSIX_MACOS_HEADERS :: string.[', 1)[1].split('];', 1)[0])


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
