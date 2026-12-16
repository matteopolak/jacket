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


if __name__ == '__main__':
    unittest.main()
