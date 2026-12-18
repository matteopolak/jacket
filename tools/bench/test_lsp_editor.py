# Ours: the editor session waits for the server's background work before it counts what a request did.
import unittest
from unittest import mock

from bench import lsp_editor


class FakeEditor:
    """A server whose stats move for a few asks, as bodies replaced after an edit do, then stop."""

    def __init__(self, moves):
        self.moves = list(moves)
        self.stats = {'compiles': 0, 'bodies': 0}

    def request(self, method, params):
        if self.moves:
            compiles, bodies = self.moves.pop(0)
            self.stats = {'compiles': self.stats['compiles'] + compiles, 'bodies': self.stats['bodies'] + bodies}
        return 0.0, dict(self.stats)


class SettleTests(unittest.TestCase):
    def test_settle_waits_for_bodies_replaced_after_the_last_compile(self):
        # Compiles stop after the first ask; a body is still replaced on the second.
        editor = FakeEditor([(1, 0), (0, 1)])
        with mock.patch('time.sleep'):
            settled = lsp_editor.settle(editor)
        self.assertEqual(settled, lsp_editor.work(editor))
        self.assertEqual(settled, (1, 1))

    def test_settle_can_require_several_steady_checks(self):
        # A body is replaced after one check that saw nothing move: one steady check is fooled, two are not.
        with mock.patch('time.sleep'):
            self.assertEqual(lsp_editor.settle(FakeEditor([(1, 0), (0, 0), (0, 1)])), (1, 0))
            self.assertEqual(lsp_editor.settle(FakeEditor([(1, 0), (0, 0), (0, 1)]), steady=2), (1, 1))


if __name__ == '__main__':
    unittest.main()
