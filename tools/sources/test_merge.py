import unittest

from sources import merge

DECLARATIONS = {("Math", "Vector3"), ("Math", "sqrt"), ("Basic", "print"), ("Basic", "array_add")}


def crow(module, name, repo, path="main.jai", line=3, kind="procedure", commit="c1"):
    return {"url": "https://github.com/" + repo, "commit": commit, "file": path, "line": line,
            "module": module, "name": name, "kind": kind}


def trow(module, name, *repos):
    return {"module": module, "name": name,
            "citations": [{"repo": "https://github.com/" + r, "commit": "t1", "path": "lib.jai", "line": 9} for r in repos]}


def info(url):
    table = {"https://github.com/old/a": (False, "2020-01-01"), "https://github.com/new/b": (False, "2026-01-01"),
             "https://github.com/fork/f": (True, "2026-06-01")}
    return table.get(url, (False, "2000-01-01"))


class DeclarationTests(unittest.TestCase):
    def test_a_member_counts_for_its_owner(self):
        rows = [crow("internal/numerics/math", "Vector3.x", "o/a", kind="field")]
        found = merge.compiler_cites(rows, DECLARATIONS, set())
        self.assertEqual(list(found), [("Math", "Vector3")])

    def test_a_name_exported_by_several_modules_is_unknown(self):
        declarations = DECLARATIONS | {("Other", "Vector3")}
        rows = [crow("internal/numerics/math", "Vector3.x", "o/a", kind="field")]
        self.assertEqual(merge.compiler_cites(rows, declarations, set()), {})

    def test_a_declaration_outside_the_hand_written_modules_is_left_out(self):
        rows = [crow("Extensions/Json", "parse", "o/a"), crow("Math", "unknown_name", "o/a")]
        self.assertEqual(merge.compiler_cites(rows, DECLARATIONS, set()), {})

    def test_a_public_module_is_not_remapped_by_name(self):
        declarations = DECLARATIONS | {("Other", "print")}
        rows = [crow("Generated", "print", "o/a")]
        self.assertEqual(merge.compiler_cites(rows, declarations, set()), {})


class ChooseTests(unittest.TestCase):
    def test_compiler_evidence_comes_first_and_tokens_fill_the_rest(self):
        compiler = [crow("Math", "sqrt", "new/b")]
        tokens = [trow("Math", "sqrt", "old/a", "new/b")]
        chosen = merge.merge(DECLARATIONS, compiler, tokens, info, set())[("Math", "sqrt")]
        self.assertEqual([(c.url.rsplit("/", 2)[1], c.via) for c in chosen], [("new", "compiler"), ("old", "token")])

    def test_forks_rank_last_and_newer_repositories_first(self):
        compiler = [crow("Math", "sqrt", "old/a"), crow("Math", "sqrt", "fork/f"), crow("Math", "sqrt", "new/b")]
        chosen = merge.merge(DECLARATIONS, compiler, [], info, set())[("Math", "sqrt")]
        self.assertEqual([c.url.rsplit("/", 2)[1] for c in chosen], ["new", "old", "fork"])

    def test_at_most_three_distinct_repositories(self):
        compiler = [crow("Math", "sqrt", f"r/x{n}") for n in range(6)] + [crow("Math", "sqrt", "r/x0", line=50)]
        chosen = merge.merge(DECLARATIONS, compiler, [], info, set())[("Math", "sqrt")]
        self.assertEqual(len(chosen), 3)
        self.assertEqual(len({c.url for c in chosen}), 3)

    def test_a_vendored_repository_is_left_out_of_both(self):
        vendored = {"https://github.com/new/b"}
        compiler = [crow("Math", "sqrt", "new/b")]
        tokens = [trow("Math", "sqrt", "new/b", "old/a")]
        chosen = merge.merge(DECLARATIONS, compiler, tokens, info, vendored)[("Math", "sqrt")]
        self.assertEqual([c.url for c in chosen], ["https://github.com/old/a"])

    def test_a_use_outside_tests_is_preferred_within_a_repository(self):
        compiler = [crow("Math", "sqrt", "o/a", path="tests/t.jai", line=1), crow("Math", "sqrt", "o/a", path="src/z.jai", line=40)]
        chosen = merge.merge(DECLARATIONS, compiler, [], info, set())[("Math", "sqrt")]
        self.assertEqual((chosen[0].path, chosen[0].line), ("src/z.jai", 40))

    def test_a_use_without_a_commit_or_with_an_unsafe_path_is_dropped(self):
        compiler = [crow("Math", "sqrt", "o/a", commit=""), crow("Math", "sqrt", "o/b", path="my dir/x.jai")]
        self.assertEqual(merge.merge(DECLARATIONS, compiler, [], info, set()), {})


if __name__ == "__main__":
    unittest.main()
