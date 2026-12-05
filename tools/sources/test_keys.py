import unittest

from sources import keys


class SlugTests(unittest.TestCase):
    def test_words_are_lowercase_ascii_and_stop_words_go(self):
        self.assertEqual(keys.slug("The Odin Programming Language | Handmade"), "odin-programming-language-handmade")

    def test_apostrophes_join_and_accents_fold(self):
        self.assertEqual(keys.slug("New Year's Stream: café"), "new-years-stream-cafe")

    def test_a_long_title_is_cut_between_words(self):
        out = keys.slug("one two three four five six seven eight", words=8, limit=15)
        self.assertEqual(out, "one-two-three")

    def test_a_title_of_only_stop_words_is_kept(self):
        self.assertEqual(keys.slug("The A"), "the-a")

    def test_slug_leaves_out_release_channel_words(self):
        self.assertEqual(keys.slug("Fix compiler bug, then ship beta"), "fix-compiler-bug-then-ship")


class FormTests(unittest.TestCase):
    def test_code_is_owner_and_repository(self):
        self.assertEqual(keys.code_key("https://github.com/Tsoding/markut.git"), "tsoding/markut")
        self.assertEqual(keys.code_key("https://github.com/o/r/"), "o/r")

    def test_a_video_has_channel_date_and_title_without_tags(self):
        key = keys.video_key("jblow-stream", "2019-06-12", "Color animation editor [live 2019-06-12]")
        self.assertEqual(key, "jblow-stream-2019-06-12-color-animation-editor")

    def test_an_unknown_date_is_left_out(self):
        self.assertEqual(keys.video_key("valigo", None, "A talk"), "valigo-talk")
        self.assertEqual(keys.video_key("valigo", "unknown", "A talk"), "valigo-talk")

    def test_a_post_ends_with_its_id(self):
        self.assertEqual(keys.post_key("hn", "2015-10-08", "JAI Primer", "10352876"), "hn-2015-10-08-jai-primer-10352876")
        self.assertEqual(keys.post_key("x", "2019-10-04", "", "118"), "x-2019-10-04-118")

    def test_channels(self):
        self.assertEqual(keys.channel_slug("UNOFFICIAL Jonathan Blow stream archive"), "jblow-stream")
        self.assertEqual(keys.channel_slug("Jonathan Blow Jonathan Blow"), "jblow")
        self.assertEqual(keys.channel_slug("Nuno Afonso"), "nuno-afonso")
        self.assertEqual(keys.channel_slug("", "community-videos"), "community-videos")
        self.assertEqual(keys.channel_slug("HN"), "v-hn")

    def test_kinds_come_from_the_form(self):
        self.assertEqual(keys.kind_of("tsoding/markut"), "code")
        self.assertEqual(keys.kind_of("hn-2015-10-08-jai-primer-10352876"), "post")
        self.assertEqual(keys.kind_of("jblow-stream-2019-06-12-color"), "video")
        self.assertEqual(keys.kind_of("jblow-1"), "video")
        self.assertEqual(keys.kind_of("corpus-commits-2026-12-04-use-new-macro-stuff-irvingwash-metal"), "post")
        self.assertEqual(keys.kind_of("x-posts-2026-12-04-valigo-post-new-jai-code-scopes-2128815100828217607"), "post")


class AssignTests(unittest.TestCase):
    def test_a_key_already_given_never_changes(self):
        keys_now = keys.assign({"a:1": "old"}, {"a:1": "new", "a:2": "other"})
        self.assertEqual(keys_now, {"a:1": "old", "a:2": "other"})

    def test_a_clash_gets_a_suffix_from_the_id_and_the_order_does_not_matter(self):
        wanted = {"youtube:BBBbbb11111": "c-2020-01-01-t", "youtube:AAAaaa22222": "c-2020-01-01-t"}
        out = keys.assign({}, wanted)
        self.assertEqual(out["youtube:AAAaaa22222"], "c-2020-01-01-t")
        self.assertEqual(out["youtube:BBBbbb11111"], "c-2020-01-01-t-bbbbbb11111")
        self.assertEqual(keys.assign({}, dict(reversed(list(wanted.items())))), out)

    def test_a_new_source_cannot_take_a_given_key(self):
        out = keys.assign({"youtube:a": "c-t"}, {"youtube:b": "c-t"})
        self.assertNotEqual(out["youtube:b"], "c-t")

    def test_code_commits_clash_on_the_commit(self):
        out = keys.assign({}, {"https://x/o/r@aaaabbbbcccc": "o/r", "https://x/o/r@ddddeeeeffff": "o/r"})
        self.assertEqual(sorted(out.values()), ["o/r", "o/r-ddddeeeefff"])


if __name__ == "__main__":
    unittest.main()
