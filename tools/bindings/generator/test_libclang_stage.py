import os
import tempfile
import unittest
from pathlib import Path

import libclang_stage


class FromLlvm(unittest.TestCase):
    def setUp(self):
        self.root = Path(tempfile.mkdtemp())

    def link(self, at, to):
        at.parent.mkdir(parents=True, exist_ok=True)
        os.symlink(to, at)
        return at

    def test_apt_chain_into_a_shared_folder(self):
        shared = self.root / 'usr/lib/x86_64-linux-gnu'
        shared.mkdir(parents=True)
        (shared / 'libclang-23.so.23').write_text('', encoding='utf-8')
        lib = self.root / 'usr/lib/llvm-23/lib'
        (lib / 'clang/23').mkdir(parents=True)
        self.link(lib / 'libclang-23.so.1', shared / 'libclang-23.so.23')
        self.link(lib / 'libclang.so', 'libclang-23.so.1')
        staged = self.link(self.root / 'stage/libclang.so', lib / 'libclang.so')
        self.assertEqual(libclang_stage.from_llvm(staged, '23'), lib / 'libclang.so')

    def test_another_version_is_refused(self):
        lib = self.root / 'llvm-18/lib'
        (lib / 'clang/18').mkdir(parents=True)
        (lib / 'libclang.so').write_text('', encoding='utf-8')
        staged = self.link(self.root / 'stage/libclang.so', lib / 'libclang.so')
        self.assertIsNone(libclang_stage.from_llvm(staged, '23'))

    def test_a_link_loop_ends(self):
        a = self.root / 'a.so'
        self.link(a, 'b.so')
        self.link(self.root / 'b.so', 'a.so')
        self.assertIsNone(libclang_stage.from_llvm(a, '23'))


if __name__ == '__main__':
    unittest.main()
