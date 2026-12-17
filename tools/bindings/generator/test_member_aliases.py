import unittest

import member_aliases

SAMPLE = """io_uring_sqe :: struct {
    len: u32;
    using anonymous_2: union {
        rw_flags: u32 #align 4;
        open_flags: u32;
    };
    user_data: u64;
}
"""

ALIAS = member_aliases.Alias(
    record='io_uring_sqe', member='rw_flags', name='other_flags', type='u32', source='owner/repo, file.jai:1'
)


class MemberAliases(unittest.TestCase):
    def test_the_alias_joins_the_union_that_holds_the_member(self):
        text = member_aliases.add(SAMPLE, [ALIAS])
        self.assertIn('        open_flags: u32;\n        other_flags: u32; // Sources: [@owner/repo, file.jai:1]\n    };', text)
        self.assertEqual(text.count('other_flags'), 1)

    def test_a_record_or_member_the_headers_do_not_declare_is_an_error(self):
        with self.assertRaises(ValueError):
            member_aliases.add(SAMPLE, [member_aliases.Alias('missing', 'rw_flags', 'x', 'u32', 'a/b, c:1')])
        with self.assertRaises(ValueError):
            member_aliases.add(SAMPLE, [member_aliases.Alias('io_uring_sqe', 'missing', 'x', 'u32', 'a/b, c:1')])

    def test_every_alias_cites_public_code(self):
        for module, aliases in member_aliases.ALIASES.items():
            for alias in aliases:
                self.assertRegex(alias.source, r'^[\w.-]+/[\w.-]+, [^:]+:\d+$', module)


if __name__ == '__main__':
    unittest.main()
