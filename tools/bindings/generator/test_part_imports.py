import unittest

import part_imports

TYPES = "pid_t :: s32;\nsigset_t :: struct {\n    bits: [4] u64;\n}\n"
SIGNALS = (
    "sigprocmask :: (how: s32, set: *sigset_t, old: *sigset_t) -> s32 #foreign libc;\n"
    "SIG_BLOCK :: 0;\n"
)
PROCESS = (
    "waitpid :: (pid: pid_t, status: *s32, options: s32) -> pid_t #foreign libc;\n"
    "mask :: (set: *sigset_t) -> s32 { return sigprocmask(SIG_BLOCK, set, null); }\n"
)


class Definitions(unittest.TestCase):
    def test_names_declared_at_file_scope_are_found_inside_conditions_too(self):
        text = "#if OS == .LINUX {\n    A :: 1;\n}\nB :: struct {\n    C :: 2;\n    d: s32;\n}\n"
        self.assertEqual(part_imports.definitions(text), {"A", "B"})

    def test_a_variable_is_declared_at_file_scope_but_a_member_is_not(self):
        text = "environ: **u8 #elsewhere libc;\nA :: struct {\n    b: s32;\n}\n#if OS == .LINUX {\n    c: s32 #elsewhere libc;\n}\n"
        self.assertEqual(part_imports.definitions(text), {"environ", "A", "c"})

    def test_an_else_branch_of_a_condition_is_file_scope_too(self):
        text = "#if OS == .LINUX {\n    A :: 1;\n} else {\n    B :: 2;\n}\nC :: struct {\n    D :: 3;\n}\n"
        self.assertEqual(part_imports.definitions(text), {"A", "B", "C"})

    def test_a_name_after_scope_file_is_private_to_the_file(self):
        text = "#scope_file\nlibc :: #library,system \"c\";\n#scope_export\nA :: 1;\n"
        self.assertEqual(part_imports.definitions(text), {"A"})

    def test_a_name_in_a_comment_or_a_string_is_not_declared(self):
        self.assertEqual(part_imports.definitions('// A :: 1;\nB :: "C :: 2";\n'), {"B"})


class Dependencies(unittest.TestCase):
    parts = {"types": TYPES, "signals": SIGNALS, "process": PROCESS}

    def test_a_part_imports_the_parts_that_declare_the_names_it_uses(self):
        self.assertEqual(
            part_imports.dependencies(self.parts),
            {"types": [], "signals": ["types"], "process": ["signals", "types"]},
        )

    def test_a_part_also_declares_what_is_written_by_hand_beside_it(self):
        parts = {"types": "pid_t :: s32;\n", "files": "f :: (n: size_t) {}\n"}
        self.assertEqual(part_imports.dependencies(parts, {"types": "size_t :: u64;\n"})["files"], ["types"])

    def test_a_member_or_a_parameter_named_like_a_declaration_is_not_a_use(self):
        parts = {"types": "pid_t :: s32;\n", "files": "stat_t :: struct {\n    pid_t: s32;\n}\nf :: (pid_t: s32) {}\n"}
        self.assertEqual(part_imports.dependencies(parts)["files"], [])

    def test_a_name_a_part_declares_inside_a_record_or_enum_is_not_a_use_of_another_part_s(self):
        parts = {"types": "POLL :: enum u32 {\n}\n", "files": "c :: enum u32 {\n    POLL :: 58;\n    _SC_POLL :: POLL;\n}\n"}
        self.assertEqual(part_imports.dependencies(parts)["files"], [])

    def test_what_is_written_by_hand_beside_a_part_counts_as_part_of_it(self):
        parts = {"types": "mode_t :: u32;\n", "files": "stat_t :: struct {\n}\n"}
        self.assertEqual(part_imports.dependencies(parts, {"files": "S_ISDIR :: (m: mode_t) {}\n"})["files"], ["types"])

    def test_a_name_behind_a_dot_is_not_a_use(self):
        parts = {"types": "pid_t :: s32;\n", "files": "g :: () { x.pid_t = 1; }\n"}
        self.assertEqual(part_imports.dependencies(parts)["files"], [])

    def test_a_private_name_does_not_make_a_part_depend_on_the_part_that_has_it_too(self):
        parts = {"types": "#scope_file\nlibc :: 1;\n#scope_export\nA :: 1;\n", "files": "#scope_file\nlibc :: 1;\n#scope_export\nf :: () -> libc;\n"}
        self.assertEqual(part_imports.dependencies(parts)["files"], [])

    def test_a_name_two_parts_declare_is_an_error(self):
        with self.assertRaisesRegex(ValueError, "pid_t.*types.*files"):
            part_imports.dependencies({"types": "pid_t :: s32;\n", "files": "pid_t :: s64;\n"})


class Cycles(unittest.TestCase):
    def test_parts_that_name_each_other_are_an_error_that_shows_the_cycle(self):
        parts = {"time": "timer_t :: s32;\nf :: (s: *sigevent_t) {}\n", "signals": "sigevent_t :: s32;\ng :: (t: timer_t) {}\n"}
        with self.assertRaisesRegex(ValueError, "signals -> time -> signals|time -> signals -> time"):
            part_imports.dependencies(parts)


class SeparateEnumNames(unittest.TestCase):
    def test_an_enum_two_parts_declare_is_renamed_in_the_later_part_only(self):
        parts = {
            "sockets": "anon_enum_1 :: enum u32 {\n    A :: 1;\n}\n",
            "dynamic-loading": "anon_enum_1 :: enum_flags u32 {\n    B :: 1;\n}\nf :: (a: anon_enum_1) {}\n",
            "text": "anon_enum_2 :: enum u32 {\n}\n",
        }
        self.assertEqual(
            part_imports.separate_enum_names(parts),
            {
                "sockets": parts["sockets"],
                "dynamic-loading": "anon_enum_1_dynamic_loading :: enum_flags u32 {\n    B :: 1;\n}\n"
                "f :: (a: anon_enum_1_dynamic_loading) {}\n",
                "text": parts["text"],
            },
        )

    def test_a_name_that_only_starts_like_the_enum_is_kept(self):
        parts = {"a": "IN :: enum u32 {\n}\n", "b": "IN :: enum u32 {\n    IN_X :: 1;\n}\n"}
        self.assertEqual(part_imports.separate_enum_names(parts)["b"], "IN_b :: enum u32 {\n    IN_X :: 1;\n}\n")

    def test_a_name_declared_twice_that_is_not_an_enum_is_an_error(self):
        with self.assertRaisesRegex(ValueError, "stat_t"):
            part_imports.separate_enum_names({"a": "stat_t :: struct {\n}\n", "b": "stat_t :: struct {\n}\n"})


PREAMBLE = (
    "// head\n\n#scope_file\n\n#import \"Math\";\n\n"
    "// The variadic list.\n#if CPU == .X64 {\n    __va_list_tag :: struct {\n        gp: u32;\n    }\n\n"
    "    __gnuc_va_list :: [1] __va_list_tag;\n} else {\n    __gnuc_va_list :: *void;\n}\n\n"
    "libc :: #library,system \"c\"; @native(external)\nlibdl :: #library,system \"dl\"; @native(external)\n\n"
)


class DropUnusedPrivate(unittest.TestCase):
    def test_a_private_definition_nothing_names_goes_with_its_condition_and_comment(self):
        text = PREAMBLE + "#scope_export\n\nf :: () #foreign libc;\n"
        self.assertEqual(
            part_imports.drop_unused_private(text),
            "// head\n\n#scope_file\n\n#import \"Math\";\n\n"
            "libc :: #library,system \"c\"; @native(external)\n\n#scope_export\n\nf :: () #foreign libc;\n",
        )

    def test_a_definition_the_exported_section_names_stays(self):
        text = PREAMBLE + "#scope_export\n\nf :: (list: __gnuc_va_list) #foreign libdl;\n"
        kept = part_imports.drop_unused_private(text)
        self.assertIn("__va_list_tag :: struct", kept)
        self.assertIn("libdl ::", kept)
        self.assertNotIn("libc ::", kept)

    def test_a_definition_only_another_private_one_names_stays(self):
        text = "#scope_file\nA :: 1;\nB :: A;\n#scope_export\nf :: () -> s32 { return B; }\n"
        self.assertEqual(part_imports.drop_unused_private(text), text)

    def test_text_without_a_private_section_is_unchanged(self):
        text = "#scope_export\nA :: 1;\n"
        self.assertEqual(part_imports.drop_unused_private(text), text)


class DropUnusedImport(unittest.TestCase):
    TEXT = '#scope_file\n#import "Math";\nlibc :: 1;\n#scope_export\nINT8_MIN :: S8_MIN;\n'

    def test_an_import_is_kept_when_a_name_of_the_module_is_used(self):
        self.assertEqual(part_imports.drop_unused_import(self.TEXT, "Math", {"S8_MIN"}), self.TEXT)

    def test_an_import_nothing_uses_goes(self):
        self.assertEqual(
            part_imports.drop_unused_import(self.TEXT, "Math", {"PI"}),
            '#scope_file\nlibc :: 1;\n#scope_export\nINT8_MIN :: S8_MIN;\n',
        )

    def test_a_name_in_a_comment_is_not_a_use(self):
        text = '#import "Math";\n// S8_MIN\nA :: 1;\n'
        self.assertEqual(part_imports.drop_unused_import(text, "Math", {"S8_MIN"}), "// S8_MIN\nA :: 1;\n")


    def test_a_name_the_text_declares_itself_is_not_a_use(self):
        text = '#import "Math";\nA :: struct {\n    min: s32;\n}\n'
        self.assertEqual(part_imports.drop_unused_import(text, "Math", {"min"}), "A :: struct {\n    min: s32;\n}\n")


class Imports(unittest.TestCase):
    def test_imports_are_used_at_the_start_of_the_exported_section(self):
        text = "// head\n\n#scope_file\n\nlibc :: #library,system \"c\";\n\n#scope_export\n\nA :: 1;\n"
        written = part_imports.add_imports(text, ["types", "dynamic-loading"])
        self.assertIn(
            '#scope_export\n\nusing Posix_Types :: #import "internal/bindings/posix/types";\n'
            'using Posix_Dynamic_Loading :: #import "internal/bindings/posix/dynamic-loading";\n\nA :: 1;\n',
            written,
        )

    def test_a_part_with_no_imports_is_unchanged(self):
        text = "#scope_file\n\n#scope_export\n\nA :: 1;\n"
        self.assertEqual(part_imports.add_imports(text, []), text)

    def test_a_part_with_no_declarations_is_empty(self):
        self.assertTrue(part_imports.is_empty("#scope_file\n#import \"Math\";\n\n#scope_export\n\n"))
        self.assertFalse(part_imports.is_empty("#scope_file\n\n#scope_export\n\nA :: 1;\n"))

    def test_the_scope_the_generator_ends_a_part_with_is_not_a_declaration(self):
        self.assertTrue(part_imports.is_empty('#scope_file\n\n#scope_export\n\n#scope_file\n#import "Basic";\n'))


class Comments(unittest.TestCase):
    def test_a_string_with_two_slashes_is_not_a_comment(self):
        text = 'A :: "// not a comment";\nB :: C;\n'
        self.assertEqual(part_imports.without_comments_and_strings(text), 'A :: "";\nB :: C;\n')
        self.assertEqual(part_imports.scan(text)[2], {"C"})


class Chunks(unittest.TestCase):
    def test_a_declaration_is_the_lines_up_to_the_next_one(self):
        text = "#scope_export\nA :: struct {\n    x: s32;\n}\n#assert(size_of(A) == 4);\nB :: 1;\n"
        self.assertEqual(
            part_imports.chunks(text),
            [
                ["A", ["A :: struct {", "    x: s32;", "}"]],
                [None, ["#assert(size_of(A) == 4);"], "A"],
                ["B", ["B :: 1;", ""]],
            ],
        )


class Interfaces(unittest.TestCase):
    ui = "#scope_export\nIThing :: struct {\n    lpVtbl: *IThingVtbl;\n}\n"
    types = (
        "#scope_export\nIThingVtbl :: struct {\n    Run: (This: *IThing) -> s32 #c_call;\n}\n"
        "#assert(size_of(IThingVtbl) == 8);\nOther :: 1;\n"
    )

    def test_the_table_of_an_interface_goes_to_the_part_that_declares_the_interface(self):
        parts = part_imports.follow_interfaces({"user": self.ui, "types": self.types})

        self.assertIn("IThingVtbl :: struct", parts["user"])
        self.assertIn("#assert(size_of(IThingVtbl) == 8);", parts["user"])
        self.assertNotIn("IThingVtbl", parts["types"])
        self.assertIn("Other :: 1;", parts["types"])
        part_imports.dependencies({"user": parts["user"], "types": parts["types"]})

    def test_parts_that_hold_both_halves_are_left_alone(self):
        parts = {"user": self.ui + self.types.partition("#scope_export\n")[2]}

        self.assertEqual(part_imports.follow_interfaces(parts), parts)


class SharedEnums(unittest.TestCase):
    enum = "Mode :: enum u32 {\n    A :: 0;\n}"

    def test_an_enum_two_parts_write_alike_is_moved_to_a_part_of_its_own(self):
        a = "// Generated\n\n#scope_export\n\nX :: Mode;\n" + self.enum + "\n"
        b = "// Generated\n\n#scope_export\n\nY :: Mode;\n" + self.enum + "\n"
        parts = part_imports.hoist_shared_enums({"a": a, "b": b}, "enums")

        self.assertNotIn("enum u32", parts["a"])
        self.assertNotIn("enum u32", parts["b"])
        self.assertIn(self.enum, parts["enums"])
        self.assertEqual(part_imports.dependencies(parts)["a"], ["enums"])

    def test_an_enum_one_part_writes_stays(self):
        a = "#scope_export\n\nX :: Mode;\n" + self.enum + "\n"
        parts = {"a": a, "b": "#scope_export\n\nY :: 1;\n"}

        self.assertEqual(part_imports.hoist_shared_enums(parts, "enums"), parts)


if __name__ == "__main__":
    unittest.main()
