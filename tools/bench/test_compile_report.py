import unittest

from bench import compile_report
from bench.results import Report, Result
from bench.stats import Stat


def stat(value):
    return Stat.of([value])


def timed(wall):
    return Result(wall=stat(wall), cpu=stat(wall), rss_mib=stat(50.0),
                  info={'category': 'startup', 'source': {'lines': 2000}})


class RenderTests(unittest.TestCase):
    def report(self):
        results = {
            'hello/check/jaic': timed(0.5),
            'hello/check/old': timed(1.0),
            'big/build/jaic': timed(2.0),
            'big/build/old': Result.skipped('old: exit 1: unknown directive'),
        }
        return Report('compile', {'repeat': 3, 'warmup': 1},
                      {'jaic': {'path': '/j'}, 'old': {'path': '/o'}},
                      results, machine={'cpus': 10})

    def test_compilers_get_columns_and_a_ratio_to_the_first(self):
        text = compile_report.render(self.report())
        self.assertIn('old / jaic', text)
        self.assertIn('| hello | check | 2000 |', text)
        self.assertIn('2.00x', text)

    def test_jaic_timings_get_their_own_table_without_ratios(self):
        report = self.report()
        report.results['hello/check/jaic'].detail = {'front end': stat(0.3), 'total': stat(0.5)}
        text = compile_report.render(report)
        detail = text.split('## Compiler-reported stages')[1].split('\n## ')[0]
        self.assertIn('| hello/check | jaic | 0.300 |', detail)
        self.assertNotIn('| old', detail)
        self.assertNotIn('Compiler-reported', compile_report.render(self.report()))

    def test_skipped_workloads_say_why(self):
        text = compile_report.render(self.report())
        self.assertIn('`big/build/old`: skipped: old: exit 1: unknown directive', text)

    def test_split_key(self):
        self.assertEqual(compile_report.split_key('gen-10k/run-build/jaic'), ('gen-10k', 'run-build', 'jaic'))


if __name__ == '__main__':
    unittest.main()
