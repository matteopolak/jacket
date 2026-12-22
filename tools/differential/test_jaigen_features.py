"""The feature generator is deterministic, and keeping one block keeps that block's program."""
import re
import unittest

from differential import jaigen_features


def block(text, name):
    return re.search(rf"^run_{name} :: \(\) \{{\n.*?^\}}", text, re.MULTILINE | re.DOTALL).group()


class FeatureGeneratorTests(unittest.TestCase):
    def test_a_seed_always_gives_the_same_program(self):
        self.assertEqual(jaigen_features.generate(11), jaigen_features.generate(11))

    def test_one_block_alone_is_the_same_block(self):
        whole = jaigen_features.generate(11)
        name = re.search(r"^run_(\w+) ::", whole, re.MULTILINE).group(1)
        self.assertEqual(block(jaigen_features.generate(11, [name]), name), block(whole, name))

    def test_every_block_generates(self):
        for f in jaigen_features.BLOCKS:
            self.assertIn(f"run_{f.__name__}();", jaigen_features.generate(3, [f.__name__]))
