import re
import unittest

import check_changelog as cc

GOOD = """# Changelog

## [Unreleased]

### Highlights

- New targets: WebAssembly and ARMv7 Linux (targets (`crates/jaic/src/target.rs`)).

### Added

- Sound_Player plays WebM.

### Changed

| Was | Now |
| --- | --- |
| `size()` | `size(layout)` |

### Fixed

- Sound_Player no longer crackles on Windows. (#84, @someone)

## [0.1.0] - 2026-01-01

An old release whose notes are far too long for the rules, which only apply to notes not yet released. One two three.
"""


class Notes(unittest.TestCase):
    def test_a_short_entry_passes(self):
        self.assertEqual(cc.problems(GOOD), [])

    def test_no_unreleased_section_passes(self):
        self.assertEqual(cc.problems("# Changelog\n\n## [0.1.0] - 2026-01-01\n\nOld.\n"), [])

    def test_a_long_bullet_fails(self):
        long = "- " + " ".join(["word"] * 21) + "\n"
        text = GOOD.replace("- Sound_Player no longer crackles on Windows. (#84, @someone)\n", long)
        self.assertEqual(cc.problems(text), ["Fixed: a bullet has 21 words, the limit is 20: - word word word word word ..."])

    def test_links_and_attribution_do_not_count(self):
        bullet = "- " + " ".join(["word"] * 19) + " [x](docs/a/very/long/path.md). (#1, #2, @a, @b)\n"
        text = GOOD.replace("- Sound_Player no longer crackles on Windows. (#84, @someone)\n", bullet)
        self.assertEqual(cc.problems(text), [])

    def test_images_do_not_count(self):
        table = '<table>\n<tr><td><img src="https://example.com/a.svg" alt="one two three four five six"></td></tr>\n</table>\n'
        image = "![seven eight nine ten eleven twelve](https://example.com/b.svg)\n"
        no_highlights = re.sub(r"### Highlights\n\n.*?\n\n", "", GOOD, count=1, flags=re.S)
        summary = "Jacket builds for new targets.\n\n" + table + "\n" + image
        text = no_highlights.replace("## [Unreleased]\n\n", "## [Unreleased]\n\n" + summary + "\n")
        self.assertEqual(cc.problems(text), [])

    def test_summary_limits(self):
        no_highlights = re.sub(r"### Highlights\n\n.*?\n\n", "", GOOD, count=1, flags=re.S)
        self.assertEqual(cc.problems(no_highlights),
                         ["the summary is missing: one or two sentences before the first ### heading"])
        summary = no_highlights.replace("## [Unreleased]\n\n", "## [Unreleased]\n\n{}\n\n")
        self.assertEqual(cc.problems(summary.format("Jacket builds for new targets.")), [])
        self.assertEqual(cc.problems(summary.format("One. Two. Three.")), ["the summary has 3 sentences, the limit is 2"])

    def test_short_note_above_highlights(self):
        note = GOOD.replace("## [Unreleased]\n\n", "## [Unreleased]\n\n{}\n\n")
        self.assertEqual(cc.problems(note.format("Happy holidays, everyone.")), [])
        self.assertEqual(cc.problems(note.format("One. Two. Three.")), ["the summary has 3 sentences, the limit is 2"])

    def test_headings_and_highlight_count(self):
        text = GOOD.replace("### Fixed", "### Fixes")
        self.assertEqual(cc.problems(text), ["unknown section `### Fixes`: use Highlights, Added, Changed or Fixed, in that order"])
        many = "".join(f"- Highlight {n}.\n" for n in range(13))
        text = GOOD.replace("- New targets: WebAssembly and ARMv7 Linux (targets (`crates/jaic/src/target.rs`)).\n", many)
        self.assertEqual(cc.problems(text), ["Highlights has 13 bullets, the limit is 12"])

    def test_a_long_table_cell_fails(self):
        text = GOOD.replace("| `size()` |", "| " + " ".join(["w"] * 16) + " |")
        self.assertEqual(cc.problems(text), ["Changed: a table cell has 16 words, the limit is 15: w w w w w w ..."])

    def test_grouped_fixes_pass(self):
        grouped = (
            "### Fixed\n\n#### Compiler\n\nLanguage and diagnostics fixes.\n\n"
            "- One fix.\n- Two fix.\n\n"
            "#### Windows\n\n- Three fix. (#84, @someone)\n"
        )
        text = GOOD.replace("### Fixed\n\n- Sound_Player no longer crackles on Windows. (#84, @someone)\n", grouped)
        self.assertEqual(cc.problems(text), [])

    def test_group_limits(self):
        base = "### Fixed\n\n#### Compiler\n\n{summary}\n\n- " + " ".join(["w"] * 21) + "\n"
        text = GOOD.replace("### Fixed\n\n- Sound_Player no longer crackles on Windows. (#84, @someone)\n",
                            base.format(summary="One. Two."))
        self.assertEqual(cc.problems(text), [
            "Fixed: the summary of `#### Compiler` has 2 sentences, the limit is 1",
            "Fixed: a bullet has 21 words, the limit is 20: - w w w w w ...",
        ])
        stray = GOOD.replace("- Sound_Player no", "A paragraph.\n- Sound_Player no")
        self.assertEqual(cc.problems(stray), ["Fixed: write bullets or a table, not paragraphs: A paragraph. ..."])

    def test_details_blocks_fail(self):
        text = GOOD.replace("### Fixed\n\n", "### Fixed\n\n<details><summary>1 change</summary>\n\n", 1)
        self.assertEqual(cc.problems(text), [
            "Fixed: no <details> or <summary>; Zulip shows them as text, so list the changes directly",
        ])

    def test_groups_stay_out_of_highlights(self):
        text = GOOD.replace("### Highlights\n\n", "### Highlights\n\n#### Group\n\n")
        self.assertEqual(cc.problems(text), ["Highlights: no #### groups; keep it to one list"])


class Released(unittest.TestCase):
    def test_an_unchanged_history_passes(self):
        self.assertEqual(cc.released_problems(GOOD.replace("Sound_Player plays WebM.", "Other."), GOOD), [])

    def test_a_truncated_file_fails(self):
        truncated = GOOD[: GOOD.index("### Fixed")]
        self.assertEqual(cc.released_problems(truncated, GOOD),
                         ["the released section [0.1.0] on origin/main is missing: restore it (or merge main, if it is newer than this branch)"])

    def test_a_section_cut_short_or_edited_fails(self):
        for text in (GOOD.replace(" One two three.", ""), GOOD.replace("An old release", "A release")):
            self.assertEqual(cc.released_problems(text, GOOD),
                             ["the released section [0.1.0] differs from origin/main: only its links may change"])

    def test_link_targets_may_change(self):
        old = GOOD.replace("An old release", "An [old](docs/a.md) release")
        self.assertEqual(cc.released_problems(old.replace("docs/a.md", "docs/moved/a.md"), old), [])

    def test_a_dead_link_may_go(self):
        old = GOOD.replace("One two three.", "Kept [words](docs/a.md) ([page](docs/d.md)). See [a section](docs/b.md#c).")
        new = GOOD.replace("One two three.", "Kept words.")
        self.assertEqual(cc.released_problems(new, old), [])


if __name__ == "__main__":
    unittest.main()
