//! A table of integer literals that fit its element type is written as bytes, without checking
//! each element as an expression. What it holds and what is reported are as they would be.
//!
//! Ours: jaic's own representations, checks and compile pipeline
use jaic::sema::ProgramSource;
use jaic::stats::LITERAL_TABLE_ELEMENTS;
use test_support::compiler::bare_compiler as compiler;

const SOURCE: &str = r"
bytes := u8.[0, 1, 0xff, 0b101, 1_000 ];
signed := s8.[-128, -1, -0, 127];
words: [] u16 = u16.[65535, 0x0, 7];
longs := s64.[-9223372036854775808, 9223372036854775807, -5];
big := u64.[18446744073709551615, 2];
inferred: [3] s16 = .[-32768, 5, 32767];

Bytes :: #type,distinct [2] u32;
distinct_table: Bytes = .[4294967295, 3];

check :: () -> bool {
    local := s32.[-2147483648, 2147483647, -(12)];

    return bytes[2] == 255 && bytes[3] == 5 && bytes.count == 5
        && signed[0] == -128 && signed[1] == -1 && signed[2] == 0 && signed[3] == 127
        && words.count == 3 && words[0] == 65535
        && longs[0] == -9223372036854775807 - 1 && longs[1] == 9223372036854775807 && longs[2] == -5
        && big[0] == 18446744073709551615 && big[1] == 2
        && inferred[0] == -32768 && inferred[2] == 32767
        && distinct_table[0] == 4294967295 && distinct_table[1] == 3
        && local[0] == -2147483648 && local[1] == 2147483647 && local[2] == -12;
}

#assert(check());
";

fn error(source: &str) -> String {
    let mut c = compiler();
    let result = c.compile_sources(&[ProgramSource::String(source.into())]);

    match result {
        Ok(()) => panic!("{source} compiled"),
        Err(error) => error.render(&c.src.sources),
    }
}

#[test]
fn integer_tables_are_written_without_checking_each_element() {
    let mut c = compiler();

    // A build sorts `bytes` out: 1_000 does not fit a byte.
    let source = SOURCE.replace("1_000 ]", "100]");
    let before = LITERAL_TABLE_ELEMENTS.get();

    if let Err(error) = c.compile_sources(&[ProgramSource::String(source)]) {
        panic!("{}", error.render(&c.src.sources));
    }

    // Other tests of this binary may add to the count meanwhile, never take from it.
    assert!(LITERAL_TABLE_ELEMENTS.get() - before >= 5 + 4 + 3 + 3 + 2 + 3 + 2 + 3);
}

/// One element that does not fit, or is not a literal, leaves the whole table to be checked
/// element by element, which reports it.
#[test]
fn a_table_with_a_value_that_does_not_fit_reports_it() {
    for (table, value) in [
        ("u8.[1, 2, 300]", "300"),
        ("u8.[1, -1]", "-1"),
        ("s8.[127, 128]", "128"),
        ("s64.[1, -9223372036854775809]", "9223372036854775809"),
        ("u32.[1, 4294967296]", "4294967296"),
    ] {
        let found = error(&format!("table := {table};\n#assert(table.count > 0);\n"));

        assert!(found.contains(value), "{table}: {found}");
    }

    let found = error("x := 1;\ntable := u8.[1, nothing];\n#assert(table.count > 0);\n");

    assert!(found.contains("nothing"), "{found}");
}
