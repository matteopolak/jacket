import os
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from bench import library_compare
from bench.library_compare import LOOPBACK, libpq_directory, report, scaled


def result(name: str, estimate: float, items: int = 0) -> dict:
    return {
        'name': name,
        'time_ns': {'estimate': estimate, 'low': estimate * 0.9, 'high': estimate * 1.1},
        'items_per_iteration': items,
    }


class LibpqDirectoryTests(unittest.TestCase):
    def test_libpq_dir_must_be_set(self):
        with mock.patch.dict(os.environ):
            os.environ.pop('LIBPQ_DIR', None)
            with self.assertRaisesRegex(SystemExit, 'LIBPQ_DIR'):
                libpq_directory()

    def test_libpq_dir_must_hold_libpq(self):
        with tempfile.TemporaryDirectory() as tmp, mock.patch.dict(os.environ, {'LIBPQ_DIR': tmp}):
            with self.assertRaisesRegex(SystemExit, 'LIBPQ_DIR'):
                libpq_directory()
            (Path(tmp) / 'libpq.so').write_text('', encoding='utf-8')
            self.assertEqual(libpq_directory(), tmp)


class LibraryCompareTests(unittest.TestCase):
    def test_a_row_only_the_first_library_has_is_left_out_of_a_comparison_with_others(self):
        document = {'results': [result('parse__jacket', 100.0), result('parse__rust', 50.0),
                                result('own__jacket', 100.0), result('own__jacket_static', 90.0)]}

        text = library_compare.ratio_table([document], ['jacket', 'jacket_static', 'rust'])

        self.assertIn('| parse |', text)
        self.assertNotIn('| own |', text)

    def test_every_row_stays_when_only_variants_of_the_first_library_run(self):
        document = {'results': [result('own__jacket', 100.0), result('own__jacket_static', 90.0)]}

        text = library_compare.ratio_table([document], ['jacket', 'jacket_static'])

        self.assertIn('| own |', text)

    def test_scaled_picks_a_unit(self):
        self.assertEqual(scaled(12.0), '12 ns')
        self.assertEqual(scaled(2500.0), '2.5 us')
        self.assertEqual(scaled(3.0e6), '3 ms')
        self.assertEqual(scaled(2.0e9), '2 s')

    def test_report_groups_by_workload_and_gives_ratios_to_the_first_library(self):
        document = {'results': [
            result('decode__ours', 100.0),
            result('decode__theirs', 250.0),
            result('encode__ours', 10.0),
        ]}
        lines = report(document, ['ours', 'theirs']).splitlines()
        self.assertEqual(lines[0], '| Workload | ours | theirs |')
        self.assertIn('2.50x', lines[2])
        self.assertTrue(lines[3].endswith('| n/a |'))

    def test_report_without_interval_keeps_the_estimate_and_ratio(self):
        document = {'results': [result('decode__ours', 100.0), result('decode__theirs', 250.0)]}
        self.assertEqual(report(document, ['ours', 'theirs'], interval=False).splitlines()[2],
                         '| decode | 100 ns | 250 ns 2.50x |')

    def test_report_per_item_divides_by_the_item_count(self):
        document = {'results': [result('insert__ours', 1000.0, items=10)]}
        self.assertIn('100 ns', report(document, ['ours'], per_item=True))

    def test_only_postgres_and_http_may_use_the_loopback_interface(self):
        self.assertEqual(LOOPBACK, {'postgres', 'http'})


if __name__ == '__main__':
    unittest.main()


class RelaxedUnicodeTests(unittest.TestCase):
    def test_the_copy_is_the_stdlib_module_without_the_capacity_asserts(self):
        with tempfile.TemporaryDirectory() as tmp:
            folder = Path(tmp)
            library_compare.relaxed_unicode(folder)
            written = {path.name: path.read_text(encoding='utf-8') for path in (folder / 'Unicode').glob('*.jai')}
        original = {path.name for path in (library_compare.ROOT / 'stdlib' / 'Unicode').glob('*.jai')}
        self.assertEqual(set(written), original | {'utf8-limits.jai'})
        self.assertNotIn('internal/codecs', ''.join(written.values()))
        self.assertIn('character_utf32_to_utf8', ''.join(written.values()))
        self.assertNotIn('preallocated_string.count >=', ''.join(written.values()))


class UpdateDocsTests(unittest.TestCase):
    def test_a_failed_benchmark_leaves_the_docs_page_alone(self):
        document = {'results': [result('decode__jacket', 100)]}
        with mock.patch.object(library_compare, 'run_repeatedly', return_value=([document], True)), \
                mock.patch.object(library_compare, 'update_docs') as update, \
                mock.patch('builtins.print'):
            with self.assertRaisesRegex(SystemExit, 'docs page was left'):
                library_compare.main(['json', '--update-docs', '--runs', '10'])
        update.assert_not_called()


class RatioTableTests(unittest.TestCase):
    def documents(self):
        runs = ((100, 50), (100, 80), (200, 120))
        return [{'results': [result('find__jacket', base), result('find__other', other)]} for base, other in runs]

    def test_the_cells_are_the_median_ratio_within_each_run_and_its_range_and_hold_no_times(self):
        table = library_compare.ratio_table(self.documents(), ['jacket', 'other'])

        self.assertEqual(table.splitlines()[-1], '| find | 1x | 0.6x (0.5 to 0.8) |')

    def test_a_library_that_lacks_a_workload_or_a_baseline_is_marked(self):
        documents = [{'results': [result('compile__other', 10)]}]

        self.assertIn('| compile | n/a | n/a |', library_compare.ratio_table(documents, ['jacket', 'other']))

    def test_per_item_compares_the_time_of_one_item(self):
        documents = [{'results': [result('get__a', 100, items=10), result('get__b', 100, items=20)]}]

        self.assertIn('| get | 1x | 0.5x |', library_compare.ratio_table(documents, ['a', 'b'], per_item=True))

    def test_the_docs_take_a_table_only_after_ten_runs(self):
        with mock.patch.object(library_compare, 'run_repeatedly') as run, mock.patch('builtins.print'):
            with self.assertRaisesRegex(SystemExit, '--runs 10'):
                library_compare.main(['json', '--update-docs'])
        run.assert_not_called()


class NativeLibrariesTests(unittest.TestCase):
    def project(self, tmp: str, names: list[str]) -> Path:
        project = Path(tmp)
        (project / 'benches').mkdir()
        for name in names:
            (project / 'benches' / name).write_text('', encoding='utf-8')
        return project

    def test_only_the_native_files_of_the_libraries_asked_for_stay(self):
        with tempfile.TemporaryDirectory() as tmp:
            project = self.project(tmp, ['regex.jai', 'native-common.jai', 'native-re2.jai', 'native-rust_dfa.jai', 'native-ctre.jai'])
            wanted = library_compare.native_engines(project, ['jacket', 're2', 'rust_dfa'])
            kept = sorted(path.name for path in (project / 'benches').glob('*.jai'))
        self.assertEqual(wanted, ['re2', 'rust_dfa'])
        self.assertEqual(kept, ['native-common.jai', 'native-re2.jai', 'native-rust_dfa.jai', 'regex.jai'])

    def test_no_native_library_leaves_the_shared_file_alone(self):
        with tempfile.TemporaryDirectory() as tmp:
            project = self.project(tmp, ['regex.jai', 'native-common.jai', 'native-re2.jai'])
            self.assertEqual(library_compare.native_engines(project, ['jacket']), [])
            kept = sorted(path.name for path in (project / 'benches').glob('*.jai'))
        self.assertEqual(kept, ['native-common.jai', 'regex.jai'])

    def test_a_failed_shim_build_stops_the_run(self):
        failed = mock.Mock(returncode=1)
        with mock.patch.object(library_compare.subprocess, 'run', return_value=failed) as run, \
                self.assertRaisesRegex(SystemExit, 'native shims for re2, rust did not build'):
            library_compare.build_natives(Path('source'), ['rust', 'rust_dfa', 're2'], Path('out'))
        self.assertIn('re2,rust', run.call_args.args[0])

    def test_the_shims_are_linked_with_an_rpath(self):
        with mock.patch.object(library_compare.subprocess, 'run', return_value=mock.Mock(returncode=0)):
            flags = library_compare.build_natives(Path('source'), ['re2'], Path('out'))
        self.assertEqual(flags, ['-link_arg', '-Lout', '-link_arg', '-Wl,-rpath,out'])
