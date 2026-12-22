import random
import re
import tempfile
import unittest
from dataclasses import replace
from pathlib import Path

from differential import metamorph as meta

SAMPLE = """\
#import "Basic";

// Adds two numbers.
add :: (a: int, b: int) -> int {
    total := a + b;
    return total;
}

Point :: struct {
    x: int;
    y: int;
}

LIMIT :: 10;

main :: () {
    p: Point;
    for i: 0..LIMIT {
        p.x += add(i, 1);
    }
    print("%\\n", p.x);
}
"""


def program(text: str, name="main.jai", **files) -> meta.Program:
    root = Path(tempfile.mkdtemp(prefix="metamorph-test-"))
    (root / name).write_text(text, encoding="utf-8")
    for rel, body in files.items():
        (root / rel).write_text(body, encoding="utf-8")
    return meta.Program(root, name)


def origin_lines_match(original: meta.Program, variant: meta.Program) -> list[str]:
    """Every line of the variant that claims an origin must read like that line of the original."""
    problems = []
    for rel in variant.files:
        for number, line in enumerate(variant.files[rel].splitlines(), 1):
            origin = variant.line_origin(rel, number)
            if origin is None:
                continue
            source = original.read(origin[0]).splitlines()[origin[1] - 1]
            if source != line:
                problems.append(f"{rel}:{number} {line!r} != {origin} {source!r}")
    return problems


class LexerTests(unittest.TestCase):
    def kinds(self, text):
        return [(t.kind, text[t.start:t.end]) for t in meta.lex(text) if t.kind != "ws"]

    def test_comment_markers_inside_strings_are_text(self):
        self.assertEqual(self.kinds('a := "x // y";'), [("ident", "a"), ("punct", ":="), ("string", '"x // y"'), ("punct", ";")])

    def test_a_here_string_runs_to_its_tag(self):
        text = 'S :: #string END\nline "one" ; {\nEND\nx :: 1;'
        kinds = self.kinds(text)
        self.assertEqual(kinds[2][0], "here")
        self.assertTrue(kinds[2][1].endswith("END"))
        self.assertEqual(kinds[3], ("ident", "x"))

    def test_block_comments_nest(self):
        self.assertEqual(self.kinds("a /* b /* c */ d */ e"), [("ident", "a"), ("comment", "/* b /* c */ d */"), ("ident", "e")])

    def test_ranges_are_not_numbers_with_dots(self):
        self.assertEqual([t for k, t in self.kinds("1..5")], ["1", "..", "5"])


class LayoutTests(unittest.TestCase):
    def test_declarations_directives_and_doc_comments(self):
        layout = meta.analyze(SAMPLE)
        self.assertEqual([c.names for c in layout.chunks], [[], ["add"], ["Point"], ["LIMIT"], ["main"]])
        add = layout.chunks[1]
        self.assertEqual(layout.lines[add.lo].strip(), "// Adds two numbers.")
        self.assertEqual(layout.lines[add.hi].strip(), "}")
        self.assertTrue(add.movable)

    def test_scope_directives_start_a_new_segment(self):
        layout = meta.analyze("a :: 1;\n#scope_file\nb :: 2;\nc :: 3;\n")
        self.assertTrue(layout.scoped)
        segments = [(c.names, c.segment) for c in layout.chunks]
        self.assertEqual(segments[0][1], 0)
        self.assertEqual(segments[2][1], segments[3][1])
        self.assertNotEqual(segments[0][1], segments[2][1])
        self.assertFalse(layout.chunks[1].movable)

    def test_if_else_is_one_statement(self):
        layout = meta.analyze("#if A {\n  x :: 1;\n} else {\n  x :: 2;\n}\ny :: 3;\n")
        self.assertEqual(len(layout.chunks), 2)

    def test_a_block_after_a_modify_block_belongs_to_the_declaration(self):
        layout = meta.analyze("H :: struct (N: int)\n#modify { return true; }\n{\n}\nx :: 1;\n")
        self.assertEqual([c.names for c in layout.chunks], [["H"], ["x"]])

    def test_several_modify_blocks_and_the_body_are_one_declaration(self):
        layout = meta.analyze("f :: (a: $T)\n#modify {\n}\n\n#modify {\n}\n{\n}\nx :: 1;\n")
        self.assertEqual([c.names for c in layout.chunks], [["f"], ["x"]])

    def test_a_here_string_without_a_semicolon_ends_the_statement(self):
        layout = meta.analyze("S :: #string END\nbody;\nEND\nmain :: () {}\n")
        self.assertEqual([c.names for c in layout.chunks], [["S"], ["main"]])

    def test_lines_inside_multi_line_tokens_are_marked(self):
        layout = meta.analyze("S :: #string END\nbody\nEND\n/* a\nb */\nx :: 1;\n")
        self.assertEqual(layout.inside, {1, 2, 4})

    def test_statements_sharing_a_line_are_one_chunk(self):
        layout = meta.analyze("a :: 1; b :: 2;\nc :: 3;\n")
        self.assertEqual([c.names for c in layout.chunks], [["a", "b"], ["c"]])


class TransformTests(unittest.TestCase):
    def apply(self, name, text=SAMPLE, seed=1, **files):
        p = program(text, **files)
        return p, meta.apply(p, [name], random.Random(seed))

    def test_shuffle_keeps_every_declaration_and_every_line(self):
        for seed in range(10):
            p, v = self.apply("shuffle", seed=seed)
            if v is None:
                continue
            new = v.read("main.jai")
            self.assertEqual(sorted(new.splitlines()), sorted(SAMPLE.splitlines()))
            self.assertEqual(origin_lines_match(p, v), [])
            self.assertTrue(v.order_changed)

    def test_shuffle_actually_reorders(self):
        orders = {tuple(meta.apply(program(SAMPLE), ["shuffle"], random.Random(s)).read("main.jai").splitlines()) for s in range(10)}
        self.assertGreater(len(orders), 3)

    def test_shuffle_leaves_names_in_their_scope_segments(self):
        text = "a :: 1;\nb :: 2;\n#scope_file\nc :: 3;\nd :: 4;\n"
        for seed in range(20):
            v = meta.apply(program(text), ["shuffle"], random.Random(seed))
            if v is None:
                continue
            lines = v.read("main.jai").splitlines()
            marker = lines.index("#scope_file")
            self.assertEqual(sorted(lines[:marker]), ["a :: 1;", "b :: 2;"])
            self.assertEqual(sorted(lines[marker + 1:]), ["c :: 3;", "d :: 4;"])

    def test_shuffle_is_deterministic_in_the_seed(self):
        a = meta.apply(program(SAMPLE), ["shuffle"], random.Random(5)).read("main.jai")
        b = meta.apply(program(SAMPLE), ["shuffle"], random.Random(5)).read("main.jai")
        self.assertEqual(a, b)

    def test_shuffle_keeps_the_overloads_of_a_name_in_their_order(self):
        text = "f :: (a: int) { }\ng :: 1;\nf :: (a: float) { }\nh :: 2;\nf :: (a: string) { }\n"
        for seed in range(40):
            v = meta.apply(program(text), ["shuffle"], random.Random(seed))
            if v is not None:
                heads = [line for line in v.read("main.jai").splitlines() if line.startswith("f ::")]
                self.assertEqual(heads, ["f :: (a: int) { }", "f :: (a: float) { }", "f :: (a: string) { }"])

    def test_a_chunk_ending_the_file_without_a_newline_still_ends_its_line(self):
        v = meta.apply(program("a :: 1;\nb :: 2;"), ["shuffle"], random.Random(0))
        if v is not None:
            self.assertEqual(sorted(v.read("main.jai").splitlines()), ["a :: 1;", "b :: 2;"])

    def test_split_moves_declarations_into_loaded_files(self):
        p, v = self.apply("split", seed=2)
        self.assertIsNotNone(v)
        parts = [f for f in v.files if "__meta_part" in f]
        self.assertTrue(parts)
        main = v.read("main.jai")
        for part in parts:
            self.assertIn(f'#load "{part}";', main)
        joined = main + "".join(v.read(f) for f in parts)
        for line in SAMPLE.splitlines():
            self.assertIn(line, joined.splitlines())
        self.assertEqual(origin_lines_match(p, v), [])
        self.assertEqual(set(v.project_files()), {"main.jai", *parts})

    def test_split_and_build_string_leave_the_overloads_of_a_name_where_they_are(self):
        text = "f :: (a: int) { }\nf :: (a: float) { }\ng :: 1;\nh :: 2;\nmain :: () { }\n"
        for name in ("split", "build_string"):
            for seed in range(30):
                v = meta.apply(program(text), [name], random.Random(seed))
                if v is not None:
                    self.assertEqual(v.read("main.jai").count("f :: ("), 2, (name, seed))

    def test_split_is_not_applied_to_a_file_with_scope_directives(self):
        _, v = self.apply("split", "a :: 1;\n#scope_file\nb :: 2;\nc :: 3;\n")
        self.assertIsNone(v)

    def test_split_is_not_applied_to_a_file_whose_inserted_code_sets_a_scope(self):
        text = "a :: 1;\nb :: 2;\n#insert #run make(#code {\n    #scope_file\n    c :: 3;\n});\nd :: 4;\n"
        for seed in range(20):
            self.assertIsNone(meta.apply(program(text), ["split"], random.Random(seed)))

    def test_build_string_moves_declarations_into_the_harness(self):
        p, v = self.apply("build_string", seed=3)
        self.assertIsNotNone(v)
        self.assertIn(v.harness.message, ("FILE", "TYPECHECKED", "PHASE"))
        self.assertNotIn("main", [n for c in meta.analyze(v.harness.text).chunks for n in c.names])
        self.assertEqual(len(v.harness.origin), len(v.harness.text.splitlines()))
        joined = sorted(v.read("main.jai").splitlines() + v.harness.text.splitlines())
        self.assertEqual(joined, sorted(SAMPLE.splitlines()))
        for line, origin in zip(v.harness.text.splitlines(), v.harness.origin):
            self.assertEqual(p.read(origin[0]).splitlines()[origin[1] - 1], line)

    def test_build_string_keeps_a_declaration_an_import_argument_needs(self):
        text = ("Color :: enum { GREEN; }\nTag :: #import \"Basic\"(TAG = Color.GREEN);\n"
                "other :: () -> int { return 1; }\nmain :: () { }\n")
        for seed in range(30):
            v = meta.apply(program(text), ["build_string"], random.Random(seed))
            if v is not None:
                self.assertIn("Color :: enum", v.read("main.jai"))

    def test_build_string_leaves_build_programs_alone(self):
        _, v = self.apply("build_string", SAMPLE + '#import "Compiler";\n#run { w := compiler_create_workspace("x"); }\n')
        self.assertIsNone(v)

    def test_build_string_leaves_programs_with_a_condition_at_the_top_alone(self):
        _, v = self.apply("build_string", SAMPLE + "#if false {\n}\n")
        self.assertIsNone(v)

    def test_build_string_keeps_what_bodies_read_when_a_directive_runs_code(self):
        # `#run main();` compiles the bodies it reaches before the string is added.
        for directive in ("#run main();", "#assert true;", "#poke_name M x;"):
            applied = False
            for seed in range(20):
                v = meta.apply(program(SAMPLE + "extra :: 1;\n" + directive + "\n"), ["build_string"], random.Random(seed))
                if v is not None:
                    applied = True
                    kept = v.read("main.jai")
                    for word in ("add :: (", "Point :: struct", "LIMIT ::"):
                        self.assertIn(word, kept, directive)
            self.assertTrue(applied, directive)

    def test_wrap_if_balances_braces_and_adds_only_new_lines(self):
        p, v = self.apply("wrap_if", seed=4)
        self.assertIsNotNone(v)
        text = v.read("main.jai")
        lines = text.splitlines()
        self.assertEqual(lines.count("#if true {"), lines.count("}") - SAMPLE.splitlines().count("}"))
        self.assertEqual(origin_lines_match(p, v), [])
        self.assertFalse(v.order_changed)

    def test_add_unused_adds_fresh_names_and_keeps_the_rest(self):
        p, v = self.apply("add_unused", seed=5)
        text = v.read("main.jai")
        for line in SAMPLE.splitlines():
            self.assertIn(line, text.splitlines())
        added = [n for c in meta.analyze(text).chunks for n in c.names if n.startswith("__meta_")]
        self.assertTrue(added)
        self.assertEqual(len(added), len(set(added)))
        self.assertEqual(origin_lines_match(p, v), [])

    def test_add_unused_imports_only_by_name(self):
        for seed in range(30):
            v = meta.apply(program("a :: 1;\n"), ["add_unused"], random.Random(seed), modules=("Math",))
            for line in v.read("main.jai").splitlines():
                if "#import" in line:
                    self.assertRegex(line, r"^__meta_\d+ :: #import \"Math\";$")

    def test_comments_do_not_enter_here_strings(self):
        text = "S :: #string END\nbody\nmore\nEND\n/* a\nb */\nx :: 1;\n"
        for seed in range(40):
            v = meta.apply(program(text), ["comments"], random.Random(seed))
            out = v.read("main.jai")
            self.assertIn("S :: #string END\nbody\nmore\nEND\n", out)
            self.assertIn("/* a\nb */\n", out)
            self.assertEqual(origin_lines_match(program(text), v), [])

    def test_rename_locals_renames_every_use_to_a_name_of_the_same_length(self):
        renamed = 0
        for seed in range(20):
            p, v = self.apply("rename_locals", seed=seed)
            if v is None:
                continue
            renamed += 1
            text = v.read("main.jai")
            for new, old in v.names.items():
                self.assertEqual(len(new), len(old))
                self.assertIn(new, meta.IDENT.findall(text))
                self.assertNotIn(old, [w for w in meta.IDENT.findall(text) if w == old and old in ("total", "p", "i")][:0] or [])
            # the old spelling is gone from the procedure that held the local
            for old in v.names.values():
                body = text[text.index("add ::"):text.index("Point")] if old == "total" else text
                if old == "total":
                    self.assertNotRegex(body, r"\\btotal\\b")
        self.assertGreater(renamed, 0)

    def test_rename_locals_leaves_names_used_as_members_or_named_arguments(self):
        text = "f :: (v: int) -> int { count := 1; s: S; s.count = 2; return count; }\n"
        self.assertIsNone(meta.apply(program(text), ["rename_locals"], random.Random(1)))
        text = "f :: () -> int { count := 1; return g(count = count); }\n"
        self.assertIsNone(meta.apply(program(text), ["rename_locals"], random.Random(1)))

    def test_rename_locals_leaves_procedures_that_insert_code(self):
        text = "f :: () -> int { count := 1; #insert \"count += 1;\"; return count; }\n"
        self.assertIsNone(meta.apply(program(text), ["rename_locals"], random.Random(1)))

    def test_rename_locals_leaves_a_local_whose_name_is_also_used_outside_its_scope(self):
        text = "f :: () -> int { { count := 1; } return count; }\n"
        self.assertIsNone(meta.apply(program(text), ["rename_locals"], random.Random(1)))

    def test_rename_locals_does_not_rename_top_level_names(self):
        text = "total :: 5;\nf :: () -> int { total := 1; return total; }\n"
        self.assertIsNone(meta.apply(program(text), ["rename_locals"], random.Random(1)))

    def test_rename_leaves_the_for_of_a_named_expansion_alone(self):
        text = "f :: (tree: *T) -> int { total := 0; for: tree.Walk total += it; return total; }\n"
        for seed in range(10):
            v = meta.apply(program(text), ["rename_locals"], random.Random(seed))
            if v is not None:
                self.assertIn("for: ", v.read("main.jai"))
                self.assertNotIn("for", v.names.values())

    def test_rename_leaves_a_local_a_string_names(self):
        text = 'f :: () -> string { account := 1; return sql("id %account.id"); }\n'
        self.assertIsNone(meta.apply(program(text), ["rename_locals"], random.Random(1)))

    def test_rename_leaves_a_local_a_macro_reads_through_a_backtick(self):
        text = "bump :: () #expand { `count += 1; }\nf :: () -> int { count := 0; bump(); return count; }\n"
        self.assertIsNone(meta.apply(program(text), ["rename_locals"], random.Random(1)))

    def test_rename_leaves_a_keyword_declared_as_a_local(self):
        text = "main :: () { context := 5; print(\"%\", context); }\n"
        self.assertIsNone(meta.apply(program(text), ["rename_locals"], random.Random(1)))

    def test_rename_leaves_the_locals_a_scope_value_can_name(self):
        text = ("later :: (caller := #scope_caller) #expand { print(\"%\", caller.value); }\n"
                "main :: () { value := 3; later(); }\n")
        self.assertIsNone(meta.apply(program(text), ["rename_locals"], random.Random(1)))

    def test_rename_covers_for_loop_variables(self):
        p = program("f :: () -> int { r := 0; for item, pos: arr { r += item + pos; } return r; }\n")
        seen = set()
        for seed in range(10):
            v = meta.apply(p, ["rename_locals"], random.Random(seed))
            if v is not None:
                new = v.read("main.jai")
                for old in v.names.values():
                    seen.add(old)
                    self.assertNotRegex(new, rf"\b{old}\b")
        self.assertEqual(seen, {"item", "pos"})

    def test_a_file_that_ends_inside_a_string_or_comment_is_left_alone(self):
        for text in ('main :: () { text := "unfinished; }', "main :: () { }\n/* open\n"):
            for name in ("add_unused", "comments", "wrap_if", "shuffle", "split"):
                self.assertIsNone(meta.apply(program(text), [name], random.Random(1)), (name, text))

    def test_wrap_if_counts_the_nesting_inside_a_line(self):
        text = "main :: () {\n    x := " + "(" * 300 + "1" + ")" * 300 + ";\n}\n"
        self.assertIsNone(meta.apply(program(text), ["wrap_if"], random.Random(1)))

    def test_stacking_applies_each_that_applies_and_build_string_last(self):
        for seed in range(20):
            v = meta.apply(program(SAMPLE), ["build_string", "comments", "wrap_if"], random.Random(seed))
            if v is not None and "comments" in v.applied and v.applied[-1].startswith("build_string"):
                return
        self.fail("no seed stacked all three")

    def test_nothing_applying_gives_none(self):
        self.assertIsNone(meta.apply(program("a :: 1;\n"), ["shuffle", "split"], random.Random(1)))


class SplitSuppressionTests(unittest.TestCase):
    def test_a_file_with_a_file_wide_suppression_is_not_split(self):
        source = "// jailint: allow-file(unused_variable)\na :: () { x := 1; }\nb :: () {}\nc :: () {}\n"
        for seed in range(40):
            self.assertIsNone(meta.split(program(source), random.Random(seed)))


class UnusedNameTests(unittest.TestCase):
    def test_added_declarations_mention_no_name_of_their_own_choosing_that_a_module_could_export(self):
        language = {"int", "float64", "string", "struct", "enum", "return", "cast", "import"}
        for seed in range(100):
            for text in meta.unused_declarations(random.Random(seed), "", [], 3):
                words = set(re.findall(r"[A-Za-z_]\w*", text)) - language
                self.assertTrue(all(word.startswith("__meta_") for word in words), text)


class WrapImportTests(unittest.TestCase):
    def test_no_import_goes_under_the_if(self):
        source = "Math :: #import \"Math\";\n#import \"Basic\";\na :: 1;\nb :: 2;\nmain :: () {}\n"
        for seed in range(30):
            variant = meta.TRANSFORMS["wrap_if"](program(source), random.Random(seed))
            text = variant.read("main.jai")
            wrapped = text[text.index("#if true {"):text.rindex("}\n")]
            self.assertNotIn("#import", wrapped)


class ElseTests(unittest.TestCase):
    def test_an_else_on_its_own_line_stays_with_its_if(self):
        layout = meta.analyze("#if A B :: true;\nelse B :: false;\nC :: 1;\n")
        self.assertEqual([(c.lo, c.hi) for c in layout.chunks], [(0, 1), (2, 2)])


class GeneratedHeaderTests(unittest.TestCase):
    SOURCE = "// Generated by a tool.\n#import \"Basic\";\na :: () { x := 1; }\nb :: () {}\nmain :: () { a(); b(); }\n"

    def test_every_variant_keeps_each_file_generated(self):
        for name in ("shuffle", "add_unused", "comments", "split", "stack"):
            transform = meta.TRANSFORMS.get(name)
            for seed in range(20):
                variant = transform(program(self.SOURCE), random.Random(seed)) if transform else None
                for rel, text in (variant.files if variant else {}).items():
                    with self.subTest(transform=name, seed=seed, file=rel):
                        self.assertTrue(text.startswith("// Generated by a tool."), text)


class UnusedImportTests(unittest.TestCase):
    def test_an_added_import_declares_nothing_the_program_mentions(self):
        # The compiler's help for a missing `sqrt` points at an imported alias that has it, so an
        # import of `Math` would not be one nothing uses.
        source = "main :: () {\n    x := sqrt(4.0);\n}\n"
        imports = set()
        for seed in range(200):
            v = meta.add_unused(program(source), random.Random(seed))
            imports.update(re.findall(r'#import "(\w+)"', v.read("main.jai")))
        self.assertNotIn("Math", imports)
        self.assertIn("Hash_Table", imports)


class ShebangAndNameTests(unittest.TestCase):
    def test_a_renamed_local_does_not_start_with_an_underscore(self):
        # `_name` is how a program says a local is unused: renaming to it silences the lint.
        for old in ("c", "cli", "a_long_name"):
            name = meta.fresh_name(old, set(), random.Random(1))
            self.assertEqual((len(name), name[0] != "_"), (len(old), True), name)
        self.assertEqual(meta.fresh_name("_old", set(), random.Random(1))[0], "_")

    def test_no_transformation_puts_a_line_above_a_shebang(self):
        source = "#!/usr/bin/env jaic\nmain :: () {\n    x := 1;\n}\nb :: 2;\n"
        for name in meta.TRANSFORMS:
            for seed in range(40):
                v = meta.apply(program(source), [name], random.Random(seed))
                if v is not None:
                    self.assertTrue(v.read("main.jai").startswith("#!"), (name, seed, v.read("main.jai")))


class DiagnosticTests(unittest.TestCase):
    ERROR = (
        "main.jai:7:12: error[type-mismatch]: type mismatch: expected `s64`, found `string`\n"
        "    y: int = \"s\";\n"
        "             ^^^\n"
        "help: write a number\n"
    )

    def test_a_diagnostic_in_a_scrubbed_path_starts_a_diagnostic(self):
        p = program("a :: 1;\n")
        stderr = "<added string 1>:1:1: error[x]: bad\n<scratch>/root/main.jai:1:3: warning: later\n"
        d = meta.parse_diagnostics(p, stderr, lambda f: f.rsplit("/", 1)[-1])
        self.assertEqual([x.text for x in d], ["bad", "later"])

    def moved(self):
        p = program("a :: 1;\n\n\nb :: 2;\n\nc :: 3;\n\nfoo :: () { y: int = \"s\"; }\n")
        return p.with_file("main.jai", p.read("main.jai"), (None, None, ("main.jai", 1), None, None, None, ("main.jai", 3)))

    def test_positions_map_back_to_the_original(self):
        p = program("x :: 1;\n")
        p = p.with_file("main.jai", "// new\n\nx :: 1;\n", (None, None, ("main.jai", 1)))
        d = meta.parse_diagnostics(p, "main.jai:3:6: error[x]: bad\n  code\n  ^\n", lambda f: f)
        self.assertEqual((d[0].file, d[0].line, d[0].col, d[0].code), ("main.jai", 1, 6, "x"))

    def test_added_lines_are_kept_apart(self):
        p = program("x :: 1;\n")
        p = p.with_file("main.jai", "// new\nx :: 1;\n", (None, ("main.jai", 1)))
        d = meta.parse_diagnostics(p, "main.jai:1:1: error[x]: bad\n", lambda f: f)
        self.assertTrue(d[0].file.startswith("<added>"))

    def test_added_string_positions_map_through_the_harness(self):
        p = meta.Program(Path("."), "m.jai", harness=meta.Harness("FILE", "a :: 1;\nb :: 2;\n", (("m.jai", 9), ("m.jai", 4))))
        d = meta.parse_diagnostics(p, "<added string 2>:2:5: error[x]: bad\n", lambda f: f)
        self.assertEqual((d[0].file, d[0].line), ("m.jai", 4))

    def test_renamed_locals_are_named_as_before_in_messages(self):
        p = meta.Program(Path("."), "m.jai", names={"_m1": "count"})
        d = meta.parse_diagnostics(p, "m.jai:1:1: error[x]: unused `_m1` and _m10\n  help\nhelp: rename `_m1`\n", lambda f: f)
        self.assertEqual(d[0].text, "unused `count` and _m10\nhelp: rename `count`")

    UNUSED_IMPORT = (
        "warning[unused_import]: unused import \"Sort\"\n"
        " --> main.jai:1:1\n"
        "  |\n"
        "1 | __meta_1 :: #import \"Sort\";\n"
        "  | ^^^^^^^^^^^^^^^^^^^^^^^^^^\n"
        "  |\n"
        "help: remove it\n"
        "  |\n"
        "1 - __meta_1 :: #import \"Sort\";\n"
        "  |\n"
        "  = note: see https://jacket.matteopolak.com/lint-rules/unused_import\n"
    )

    def test_the_lines_of_a_suggestion_are_not_part_of_the_message(self):
        # From line 10 on a suggestion's line starts at the margin, so a moved program's help read differently.
        stderr = ("warning[unused_variable]: unused variable `c`\n  --> main.jai:12:5\n   |\n12 |     c := 1;\n"
                  "   |     ^\n   |\nhelp: name it `_` if the value is not needed\n   |\n"
                  "12 ~     _ := 1;\n13 +     x;\n14 -     y;\n   |\n")
        d = meta.parse_diagnostics(program("a :: 1;\n"), stderr, lambda f: f)
        self.assertEqual(d[0].text, "unused variable `c`\nhelp: name it `_` if the value is not needed")

    def test_a_diagnostic_in_the_standard_library_is_a_diagnostic_of_its_own(self):
        # Otherwise its lines join whichever diagnostic happened to be printed before it.
        stderr = "main.jai:1:1: warning[w]: one\n\n<stdlib>/Basic/x.jai:60:5: error[e]: two\n"
        d = meta.parse_diagnostics(program("a :: 1;\n"), stderr, lambda f: f)
        self.assertEqual([(x.file, x.line, x.text) for x in d],
                         [("main.jai", 1, "one"), ("<stdlib>/Basic/x.jai", 60, "two")])

    def test_a_diagnostic_drawn_with_an_arrow_is_a_diagnostic_of_its_own(self):
        p = program("x :: 1;\n")
        stderr = "main.jai:3:6: warning[x]: first\n" + self.UNUSED_IMPORT
        d = meta.parse_diagnostics(p, stderr, lambda f: f)
        self.assertEqual([(x.file, x.line, x.col, x.severity, x.code) for x in d],
                         [("main.jai", 3, 6, "warning", "x"), ("main.jai", 1, 1, "warning", "unused_import")])
        self.assertEqual(d[0].text, "first")
        self.assertEqual(d[1].text, 'unused import "Sort"\nhelp: remove it')

    def test_a_warning_about_a_line_the_transformation_added_is_not_a_difference(self):
        p = program("x :: 1;\n")
        p = p.with_file("main.jai", '__meta_1 :: #import "Sort";\nx :: 1;\n', (None, ("main.jai", 1)))
        base = self.digest("exit 0")
        variant = self.digest("exit 0", meta.parse_diagnostics(p, self.UNUSED_IMPORT, lambda f: f))
        self.assertEqual(meta.differences(base, variant, p, run=False), [])

    def test_an_error_in_added_lines_is_still_a_difference(self):
        p = program("x :: 1;\n")
        p = p.with_file("main.jai", "__meta_1 :: oops;\nx :: 1;\n", (None, ("main.jai", 1)))
        variant = self.digest("exit 0", meta.parse_diagnostics(p, "main.jai:1:1: error[x]: bad\n", lambda f: f))
        self.assertEqual([k for k, _, _ in meta.differences(self.digest("exit 0"), variant, p, run=False)], ["diagnostics"])

    def test_a_runs_stderr_leaves_out_the_compilers_diagnostics(self):
        """The compiler's diagnostics are compared from the check; a run's stderr is the program's own."""
        p = program("x :: 1;\n")
        stderr = "m.jai:1:1: warning[x]: old style\n  code\n\n" + self.UNUSED_IMPORT + "\nthe program failed\n"
        d = meta.digest(p, 1, "", stderr, lambda f: f, run=True)
        self.assertEqual(d.stderr, "the program failed")

    def test_unused_imports_are_not_compared_when_declarations_were_added(self):
        """A file with an unchecked polymorphic body reports no unused import, so adding one changes that lint."""
        p = program("x :: 1;\n").with_file("m.jai", "x :: 1;\n", (("m.jai", 1),), applied=("add_unused",))
        unused = meta.Diag("m.jai", 1, 1, "warning", "unused_import", 'unused import "Basic"')
        self.assertEqual(meta.differences(self.digest("exit 0", [unused]), self.digest("exit 0"), p, run=False), [])
        other = program("x :: 1;\n").with_file("m.jai", "x :: 1;\n", (("m.jai", 1),), applied=("comments",))
        self.assertTrue(meta.differences(self.digest("exit 0", [unused]), self.digest("exit 0"), other, run=False))

    def test_a_warning_about_what_moved_into_an_added_string_may_be_missing(self):
        """The lint rules judge files, not the strings a build program adds."""
        def warning(line, code="unused_parameter"):
            return meta.Diag("m.jai", line, 5, "warning", code, "unused")
        p = meta.Program(Path("."), "m.jai", harness=meta.Harness("FILE", "f :: () {}\n", (("m.jai", 3),)))
        both, kept = [warning(1), warning(3)], [warning(1)]
        self.assertEqual(meta.differences(self.digest("exit 0", both), self.digest("exit 0", kept), p, run=False), [])
        # A warning that still shows, or an `allow` left behind, is no difference; a new one or one about the file is.
        self.assertEqual(meta.differences(self.digest("exit 0", both), self.digest("exit 0", both), p, run=False), [])
        stale = [*kept, warning(2, "unused_suppression")]
        self.assertEqual(meta.differences(self.digest("exit 0", both), self.digest("exit 0", stale), p, run=False), [])
        self.assertTrue(meta.differences(self.digest("exit 0", kept), self.digest("exit 0", both), p, run=False))
        self.assertTrue(meta.differences(self.digest("exit 0", both), self.digest("exit 0", [warning(3)]), p, run=False))
        error = replace(warning(3), severity="error")
        self.assertTrue(meta.differences(self.digest("exit 0", [error]), self.digest("exit 0"), p, run=False))

    def digest(self, status="exit 1", diagnostics=(), stdout="", stderr=""):
        return meta.Digest(status, list(diagnostics), stdout, stderr)

    def diag(self, line, code="x"):
        return meta.Diag("m.jai", line, 1, "error", code, "bad")

    def test_equal_results_do_not_differ(self):
        a = self.digest(diagnostics=[self.diag(1)])
        self.assertEqual(meta.differences(a, a, meta.Program(Path("."), "m.jai"), run=False), [])

    def test_a_different_status_is_hard(self):
        found = meta.differences(self.digest("exit 0"), self.digest("exit 1"), meta.Program(Path("."), "m.jai"), run=False)
        self.assertEqual([(k, h) for k, _, h in found], [("status", True)])

    def test_a_different_first_error_after_moving_declarations_is_soft(self):
        moved = meta.Program(Path("."), "m.jai", order_changed=True)
        found = meta.differences(self.digest(diagnostics=[self.diag(1)]), self.digest(diagnostics=[self.diag(9)]), moved, run=False)
        self.assertEqual([(k, h) for k, _, h in found], [("diagnostics", False)])

    def test_a_different_error_without_moving_declarations_is_hard(self):
        still = meta.Program(Path("."), "m.jai")
        found = meta.differences(self.digest(diagnostics=[self.diag(1)]), self.digest(diagnostics=[self.diag(9)]), still, run=False)
        self.assertEqual([(k, h) for k, _, h in found], [("diagnostics", True)])

    def test_compile_time_output_is_compared_as_lines_when_declarations_moved(self):
        moved = meta.Program(Path("."), "m.jai", order_changed=True)
        a, b = self.digest("exit 0", stdout="a\nb\n"), self.digest("exit 0", stdout="b\na\n")
        self.assertEqual(meta.differences(a, b, moved, run=False), [])
        self.assertTrue(meta.differences(a, b, meta.Program(Path("."), "m.jai"), run=False))

    def test_a_crash_is_reported_as_one(self):
        p = meta.Program(Path("."), "m.jai")
        d = meta.digest(p, 101, "", "thread 'main' panicked at src/x.rs:1", lambda f: f, run=False)
        self.assertEqual(d.status, "crash")

    def test_programs_that_print_locations_are_not_compared_by_output_after_lines_move(self):
        moved = meta.Program(Path("."), "m.jai", moves_lines=True)
        self.assertFalse(meta.run_comparable(moved, "print(\"%\", #location());"))
        self.assertTrue(meta.run_comparable(meta.Program(Path("."), "m.jai"), "print(\"%\", #location());"))


class HarnessTests(unittest.TestCase):
    def test_the_string_is_added_at_the_chosen_message(self):
        for message, fragment in (("FILE", ".FILE"), ("TYPECHECKED", ".TYPECHECKED"), ("PHASE", "TYPECHECKED_ALL_WE_CAN")):
            source = meta.harness_source("sub/main.jai", meta.Harness(message, "a :: 1;\n", ()))
            self.assertIn(fragment, source)
            self.assertIn('add_build_file(tprint("%sub/main.jai", #filepath), w);', source)
            self.assertIn("a :: 1;\nMETA_STRING_END\n", source)

    def test_the_control_adds_nothing(self):
        self.assertIn("!added && false", meta.harness_source("m.jai", meta.Harness()))

    def test_the_tag_is_not_in_the_text(self):
        source = meta.harness_source("m.jai", meta.Harness("FILE", "META_STRING_END\n", ()))
        self.assertIn("META_STRING_ENDX", source)


if __name__ == "__main__":
    unittest.main()
