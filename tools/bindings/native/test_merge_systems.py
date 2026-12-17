import unittest

import merge_systems


class Pieces(unittest.TestCase):
    def test_a_piece_is_a_declaration_with_its_comment_and_the_blank_lines_after_it(self):
        text = 'A :: 1;\n// B\nB :: struct {\n\n    x: s32;\n}\n\nC :: 3;\n'
        self.assertEqual(merge_systems.pieces(text), ['A :: 1;\n', '// B\nB :: struct {\n\n    x: s32;\n}\n\n', 'C :: 3;\n'])

    def test_each_layout_assertion_is_a_piece(self):
        text = '#scope_file\n#assert(size_of(A) == 4);\n#assert(align_of(A) == 4);\n'
        self.assertEqual(merge_systems.pieces(text), ['#scope_file\n', '#assert(size_of(A) == 4);\n', '#assert(align_of(A) == 4);\n'])


class Merge(unittest.TestCase):
    def test_what_every_system_declares_alike_is_written_once(self):
        text = 'A :: 1;\nB :: 2;\n'
        self.assertEqual(merge_systems.merge({'linux': text, 'macos': text, 'windows': text}), text)

    def test_a_difference_is_one_block_with_the_largest_group_as_the_else(self):
        merged = merge_systems.merge({
            'linux': 'A :: 1;\nT :: s64;\nC :: 3;\n',
            'macos': 'A :: 1;\nT :: s64;\nC :: 3;\n',
            'windows': 'A :: 1;\nT :: s32;\nC :: 3;\n',
        })
        self.assertEqual(merged, 'A :: 1;\n#if OS == .WINDOWS {\n    T :: s32;\n} else {\n    T :: s64;\n}\n\nC :: 3;\n')

    def test_a_declaration_one_system_has_is_in_a_block_of_its_own(self):
        merged = merge_systems.merge({
            'linux': 'A :: 1;\nC :: 3;\n',
            'macos': 'A :: 1;\nC :: 3;\n',
            'windows': 'A :: 1;\nW :: 2;\nC :: 3;\n',
        })
        self.assertEqual(merged, 'A :: 1;\n#if OS == .WINDOWS {\n    W :: 2;\n}\n\nC :: 3;\n')

    def test_a_declaration_one_system_lacks_is_in_a_negated_block(self):
        merged = merge_systems.merge({
            'linux': 'A :: 1;\nB :: 2;\n',
            'macos': 'A :: 1;\nB :: 2;\n',
            'windows': 'A :: 1;\n',
        })
        self.assertEqual(merged, 'A :: 1;\n#if !(OS == .WINDOWS) {\n    B :: 2;\n}\n')

    def test_three_different_readings_are_a_chain_of_conditions(self):
        merged = merge_systems.merge({'linux': 'A :: 1;\n', 'macos': 'A :: 2;\n', 'windows': 'A :: 3;\n'})
        self.assertEqual(merged, '#if OS == .LINUX {\n    A :: 1;\n} else #if OS == .MACOS {\n    A :: 2;\n} else {\n    A :: 3;\n}\n')

    def test_assertions_around_a_difference_are_matched_one_by_one(self):
        head = '#scope_file\n#assert(size_of(A) == 4);\n'
        merged = merge_systems.merge({
            'linux': head + '#assert(size_of(B) == 8);\n#assert(size_of(C) == 4);\n',
            'macos': head + '#assert(size_of(B) == 8);\n#assert(size_of(C) == 4);\n',
            'windows': head + '#assert(size_of(B) == 4);\n#assert(size_of(C) == 4);\n',
        })
        self.assertEqual(merged, head + '#if OS == .WINDOWS {\n    #assert(size_of(B) == 4);\n} else {\n'
                         '    #assert(size_of(B) == 8);\n}\n\n#assert(size_of(C) == 4);\n')

    def test_c_source_is_selected_with_the_preprocessor(self):
        merged = merge_systems.merge({
            'linux': 'int a(void);\nint b(void);\n',
            'macos': 'int a(void);\nint b(void);\n',
            'windows': 'int a(void);\nint c(void);\n',
        }, conditions=merge_systems.C_CONDITIONS)
        self.assertEqual(merged, 'int a(void);\n#if defined(_WIN32)\nint c(void);\n#else\nint b(void);\n#endif\n')

    def test_a_c_branch_for_no_system_is_a_negated_condition(self):
        merged = merge_systems.merge({
            'linux': 'int a(void);\nint b(void);\n',
            'macos': 'int a(void);\nint b(void);\n',
            'windows': 'int a(void);\n',
        }, conditions=merge_systems.C_CONDITIONS)
        self.assertEqual(merged, 'int a(void);\n#if !(defined(_WIN32))\nint b(void);\n#endif\n')


CPUS = {'x64': 'CPU == .X64', 'arm64': 'CPU == .ARM64', 'x86': 'ARCHITECTURE == .X86'}


def resolve(merged, cpu, conditions=CPUS):
    """The text `merged` stands for on `cpu`: the branches of its top-level `#if` blocks on a condition of `conditions`
    that hold, without blank lines. An `#if` on anything else is part of the declarations and is kept as it is."""
    def known(condition):
        condition = condition.strip()
        if condition.startswith('!(') and condition.endswith(')'):
            return known(condition[2:-1])
        return all(part.strip() in conditions.values() for part in condition.split('||'))

    def holds(condition):
        condition = condition.strip()
        if condition.startswith('!(') and condition.endswith(')'):
            return not holds(condition[2:-1])
        return any(conditions[cpu] == part.strip() for part in condition.split('||'))

    lines, taken, chosen = [], False, True
    inside = False
    verbatim = False
    for line in merged.splitlines():
        if verbatim:
            lines.append(line)
            verbatim = line != '}'
        elif line.startswith('#if ') and not known(line[len('#if '):-len(' {')]):
            lines.append(line)
            verbatim = True
        elif line.startswith('#if '):
            inside = True
            chosen = holds(line[len('#if '):-len(' {')])
            taken = chosen
        elif line.startswith('} else #if '):
            chosen = not taken and holds(line[len('} else #if '):-len(' {')])
            taken = taken or chosen
        elif line.startswith('} else {'):
            chosen = not taken
        elif line == '}' and inside:
            inside, chosen = False, True
        elif chosen:
            lines.append(line[4:] if inside and line.startswith('    ') else line)
    return [line for line in lines if line.strip()]


class ManyCpus(unittest.TestCase):
    TEXTS = {
        'x64': 'A :: 1;\nL :: s64;\nW :: s32;\nC :: 3;\n',
        'arm64': 'A :: 1;\nL :: s64;\nW :: u32;\nC :: 3;\n',
        'x86': 'A :: 1;\nL :: s32;\nW :: s32;\nC :: 3;\nX :: 9;\n',
    }

    def test_each_cpu_gets_back_the_declarations_it_was_read_with(self):
        merged = merge_systems.merge(self.TEXTS, order=['x64', 'arm64', 'x86'], conditions=CPUS)
        for cpu, text in self.TEXTS.items():
            self.assertEqual(resolve(merged, cpu), [line for line in text.splitlines() if line.strip()], cpu)

    def test_what_all_cpus_share_is_written_once(self):
        merged = merge_systems.merge(self.TEXTS, order=['x64', 'arm64', 'x86'], conditions=CPUS)
        self.assertEqual(merged.count('A :: 1;'), 1)
        self.assertEqual(merged.count('C :: 3;'), 1)

    def test_identical_readings_are_the_text_itself(self):
        text = 'A :: 1;\nB :: 2;\n'
        self.assertEqual(merge_systems.merge({'x64': text, 'arm64': text, 'x86': text}, order=['x64', 'arm64', 'x86'], conditions=CPUS), text)


class Fold(unittest.TestCase):
    @staticmethod
    def classify(name):
        stem, _, cpu = name[:-len('.jai')].rpartition('-')
        return (stem + '.jai', cpu) if cpu in CPUS else None

    def test_the_readings_of_a_file_become_one_and_other_files_stay(self):
        produced = {'d/linux-x64.jai': 'A :: 1;\n', 'd/linux-arm64.jai': 'A :: 2;\n', 'd/other.jai': 'B :: 1;\n'}
        merged, replaced = merge_systems.fold(produced, self.classify, ['x64', 'arm64'], CPUS)
        self.assertEqual(list(merged), ['d/linux.jai'])
        self.assertEqual(resolve(merged['d/linux.jai'], 'arm64'), ['A :: 2;'])
        self.assertEqual(replaced, ['d/linux-x64.jai', 'd/linux-arm64.jai'])

    def test_groups_of_a_module_are_folded_each_on_its_own(self):
        produced = {'d-x64.jai': 'A :: 1;\n', 'd-arm64.jai': 'A :: 1;\n',
                    'e-x64.jai': 'B :: 1;\n', 'e-arm64.jai': 'B :: 2;\n'}
        merged, _ = merge_systems.fold(produced, self.classify, ['x64', 'arm64'], CPUS)
        self.assertEqual(merged['d.jai'], 'A :: 1;\n')
        self.assertEqual(resolve(merged['e.jai'], 'arm64'), ['B :: 2;'])


if __name__ == '__main__':
    unittest.main()
