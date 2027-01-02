#!/usr/bin/env python3
"""Emit the Jai_Lexer module's token types and its keyword and punctuation tables from the compiler's lexer.

Sources: the punctuation table of crates/jaic-syntax/src/lexer/punct.rs and the reserved words of
crates/jaic-syntax/src/lexicon.rs. A punctuation spelling longer than one byte gets a named
`Token_Type`; a one-byte spelling is its own character code. Every reserved word that is not a compiler
function gets a `KEYWORD_<NAME>` type. The two spellings `--` and `,,` exist only in this lexer.

Writes the public module (declarations and token types) and the keyword and punctuation matcher of the
lexer's internals.
"""

import re

import sys
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from generators.jai_codegen import emit_generated, generator_parser
from toolkit.repo import ROOT

OUTPUTS = [
    "stdlib/Jai_Lexer/module.jai",
    "stdlib/Jai_Lexer/keywords.jai",
]
FORMATTED = True
PUNCT_SOURCE = ROOT / "crates/jaic-syntax/src/lexer/punct.rs"
LEXICON_SOURCE = ROOT / "crates/jaic-syntax/src/lexicon.rs"

# Token_Type member for each multi-byte punctuation variant of the compiler's lexer.
PUNCT_NAMES = {
    "RotlAssign": "ROTATE_LEFT_EQUALS",
    "RotrAssign": "ROTATE_RIGHT_EQUALS",
    "Uninit": "TRIPLE_MINUS",
    "AndAndAssign": "LOGICAL_AND_EQUALS",
    "OrOrAssign": "LOGICAL_OR_EQUALS",
    "ShlAssign": "SHIFT_LEFT_EQUALS",
    "ShrAssign": "SHIFT_RIGHT_EQUALS",
    "Rotl": "ROTATE_LEFT",
    "Rotr": "ROTATE_RIGHT",
    "ColonColon": "DOUBLE_COLON",
    "ColonEq": "COLON_EQUALS",
    "Arrow": "RIGHT_ARROW",
    "FatArrow": "FAT_ARROW",
    "DotDot": "DOUBLE_DOT",
    "DotBrace": "BEGIN_STRUCT_LITERAL",
    "DotBracket": "BEGIN_ARRAY_LITERAL",
    "DotStar": "POSTFIX_DEREFERENCE",
    "Shl": "SHIFT_LEFT",
    "Shr": "SHIFT_RIGHT",
    "Le": "LESS_EQUALS",
    "Ge": "GREATER_EQUALS",
    "EqEq": "IS_EQUAL",
    "Ne": "IS_NOT_EQUAL",
    "AndAnd": "LOGICAL_AND",
    "OrOr": "LOGICAL_OR",
    "AddAssign": "PLUS_EQUALS",
    "SubAssign": "MINUS_EQUALS",
    "MulAssign": "TIMES_EQUALS",
    "DivAssign": "DIVIDE_EQUALS",
    "RemAssign": "PERCENT_EQUALS",
    "AndAssign": "AND_EQUALS",
    "OrAssign": "OR_EQUALS",
    "XorAssign": "XOR_EQUALS",
    "DollarDollar": "DOUBLE_DOLLAR",
}
# Spellings only this lexer produces.
EXTRA_PUNCT = [("--", "DOUBLE_MINUS"), (",,", "DOUBLE_COMMA")]
# Token kinds that are not punctuation or keywords.
BASE_TYPES = ["IDENT", "NUMBER", "STRING", "NOTE", "ERROR", "END_OF_INPUT"]
FIRST_NAMED_TYPE = 256


def punctuation():
    """(spelling, Token_Type name) of every named punctuation token, longest first within a first byte."""
    entries = []
    unmapped = set(PUNCT_NAMES)
    for text, variant in re.findall(r'\("([^"]+)",\s*P::(\w+)\)', PUNCT_SOURCE.read_text(encoding="utf-8")):
        if len(text) == 1:
            continue
        unmapped.discard(variant)
        assert variant in PUNCT_NAMES, f"punctuation variant {variant} has no Token_Type name"
        entries.append((text, PUNCT_NAMES[variant]))
    assert not unmapped, f"PUNCT_NAMES entries that the lexer does not have: {sorted(unmapped)}"
    entries += EXTRA_PUNCT
    names = [name for _, name in entries]
    assert len(set(names)) == len(names), "duplicate Token_Type name"
    return sorted(entries, key=lambda entry: -len(entry[0]))


def keywords():
    """The reserved words that become `KEYWORD_*` token types, in table order."""
    pattern = r'name: "(\w+)",\s*class: WordClass::(\w+),\s*reserved: true'
    return [name for name, word_class in re.findall(pattern, LEXICON_SOURCE.read_text(encoding="utf-8")) if word_class != "Intrinsic"]


def enum_members(puncts, words):
    names = BASE_TYPES + [name for _, name in sorted(puncts, key=lambda entry: entry[1])]
    keywords = ["KEYWORD_" + word.upper() for word in words]
    lines = [f"    {name} :: {FIRST_NAMED_TYPE};" if i == 0 else f"    {name};" for i, name in enumerate(names + keywords)]
    lines.append("    // The first and last keyword: a token is a keyword when its type is between them.")
    lines.append(f"    __FIRST_KEYWORD :: {keywords[0]};")
    lines.append(f"    __LAST_KEYWORD :: {keywords[-1]};")
    return "\n".join(lines)


def public_module(puncts, words):
    members = enum_members(puncts, words)
    return f"""// A lexer for Jai source text: the tokens a metaprogram can read, one at a time, each seen before it is taken.
//
// Point a [Lexer] at text with [set_input_from_string] or [set_input_from_file], look at the next token with
// [peek_next_token], and move on with [eat_token]. A problem in the text is printed to standard error and
// sets `reported_error`; lexing carries on.
//
// ```jai
// lexer: Lexer;
// set_input_from_string(*lexer, "count += 1;");
// assert(peek_next_token(*lexer).ident_value.name == "count");
// eat_token(*lexer);
// assert(peek_next_token(*lexer).type == .PLUS_EQUALS);
// ```

// The kind of a token. A one-byte punctuation token such as `+` has its character code as its type
// (`cast(Token_Type) #char "+"`); every other kind is a named member from 256 up.
// Sources: [@mariuzm/jai-lsp-scratch, server/src/lang/index.jai:49], [@daseinphaos/jai-outliner, main.jai:76], [@lunatoid/rematch, modules/TM_JSON.jai:475]
Token_Type :: enum u32 {{
{members}
}}

// What kind of escape sequence `read_hex_escape` is reading, which selects its error message.
// Sources: [@lunatoid/rematch, modules/TM_JSON.jai:656], [@daseinphaos/rematch, modules/TM_JSON.jai:656]
Hex_Digit_Type :: enum u8 {{
    ASCII_8_BIT :: 0;
    UNICODE_16;
    UNICODE_32;
}}

// Properties of a `NUMBER` or `STRING` token's value.
// Sources: [@daseinphaos/jai-outliner, main.jai:78], [@lunatoid/rematch, modules/TM_JSON.jai:614]
Literal_Flags :: enum_flags u32 {{
    // A string written with `#string`.
    HERE_STRING;
    // The token is a number.
    NUMBER;
    // A number written in hexadecimal.
    HEX;
    // A number written in binary.
    BINARY;
    // A number with a fraction or an exponent, or a `0h` bit pattern: `float64_value` holds it.
    FLOAT;
    // An integer too big for `integer_value`; the value is wrapped.
    OVERFLOWED;
    // A float written with enough digits that it should be a `float64` unless told otherwise.
    DEFAULTS_TO_FLOAT64;
    // A float that a `float32` cannot hold.
    REQUIRES_FLOAT64;
    // The part of `REQUIRES_FLOAT64` that is due to the number of significant digits, not the exponent.
    REQUIRES_FLOAT64_DUE_TO_SIGNIFICANT_DIGITS;
}}

// One token, with its place in the text: `l0`, `c0` is where it starts and `l1`, `c1` just after where it ends, counted
// from line 1 and column 1.
// Sources: [@gufnz/jaimodules-jai_parser, examples/layout_test.jai:17], [@daseinphaos/jai-outliner, main.jai:76], [@lunatoid/rematch, modules/TM_JSON.jai:477]
Token :: struct {{
    type: Token_Type;
    value_flags: Literal_Flags;

    l0: s32;
    c0: s32;
    l1: s32;
    c1: s32;

    // The name of an `IDENT` or keyword token.
    ident_value: struct {{
        name: Pooled_String;
        hash: u32;
    }};
    // Whether the identifier was written with a leading backtick.
    ident_is_backticked: bool;

    // The value of a `NUMBER` token: `integer_value`, or `float64_value` when `FLOAT` is set.
    integer_value: u64;
    float64_value: float64;

    // The text of a `STRING` token with its escapes decoded, or of a `NOTE` token without its `@`.
    string_value: string;
}}

// The state of a lexer: the text, the position in it, and a ring of tokens already read. Make one with `lexer: Lexer;`
// and give it text with [set_input_from_string].
// Sources: [@yanchith/editor, src/editor/lang_jai.jai:35], [@daseinphaos/jai-outliner, main.jai:66], [@lunatoid/rematch, modules/TM_JSON.jai:431]
Lexer :: struct {{
    input: string;
    should_free_input: bool;
    input_cursor: s64;

    current_line_number: s32 = 1;
    current_character_index: s32 = 1;
    current_external_file_error_report_line_number: s32 = 1;

    // The tokens read ahead, and the one eaten last.
    tokens: [TOKEN_WINDOW + 1] Token;
    token_array_cursor: s32;
    num_incoming_tokens: s32;
    eof_token: Token;

    // Where identifier names are kept.
    atom_pool: Pool.Pool;

    reported_error: bool;

    total_lines_processed: s64;
    nonblank_lines_processed: s64;
    previous_token_line_number: s32;
}}

#scope_file
#load "jai-lexer.jai";
#load "../internal/lexing/scanner.jai";
#load "../internal/lexing/escapes.jai";
Pool :: #import "Pool";
"""


def indent(text):
    return "\n".join("    " + line if line else line for line in text.split("\n"))


def keywords_module(puncts, words):
    keyword_checks = "\n".join(f'    if name == "{word}" return .KEYWORD_{word.upper()};' for word in words)
    by_first = {}
    for text, name in puncts:
        by_first.setdefault(text[0], []).append((text, name))
    groups = []
    for first in sorted(by_first):
        lines = [f'if c == #char "{first}" {{']
        for text, name in by_first[first]:
            lines.append(f'    if matches_text(lexer, "{text}") return .{name}, {len(text)};')
        lines.append("}")
        groups.append(indent("\n".join(lines)))
    matchers = "\n\n".join(groups)
    shortest, longest = min(map(len, words)), max(map(len, words))
    return f"""// Generated by tools/generators/generate_jai_lexer_contract.py from the compiler's lexer tables.

// Turns an identifier token into its keyword type when its name is a keyword. Returns the token's type.
//
// ```jai
// lexer: Lexer;
// set_input_from_string(*lexer, "while");
// assert(peek_next_token(*lexer).type == .KEYWORD_WHILE);
// ```
check_for_keyword :: (token: *J.Token) -> J.Token_Type {{
    keyword := keyword_type(cast(string) token.ident_value.name);
    if keyword != .IDENT token.type = keyword;

    return token.type;
}}

#scope_module
keyword_type :: (name: string) -> J.Token_Type {{
    if name.count < {shortest} || name.count > {longest} return .IDENT;

{keyword_checks}

    return .IDENT;
}}

// The token type and byte length of the punctuation at the lexer's position: the longest spelling that matches, else
// the single byte as its own type.
punctuation :: (lexer: *J.Lexer) -> J.Token_Type, s64 {{
    c := look(lexer, 0);

{matchers}

    return cast(J.Token_Type) c, 1;
}}

#scope_file
J :: #import "Jai_Lexer";
"""


def main():
    args = generator_parser(__doc__.split("\n")[0]).parse_args()
    puncts, words = punctuation(), keywords()
    emit_generated(ROOT / OUTPUTS[0], public_module(puncts, words), args.formatter, args.check)
    emit_generated(ROOT / OUTPUTS[1], keywords_module(puncts, words), args.formatter, args.check)


if __name__ == "__main__":
    main()
