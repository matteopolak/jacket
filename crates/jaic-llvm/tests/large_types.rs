//! Storage larger than 4 GiB keeps its size. Cut to 32 bits, a variable would be made too small
//! and what the program writes past its end would land in another.
use test_support::{TempDir, backend as support};

/// `N` is 4 GiB and 16 bytes: 16 when cut to 32 bits.
const SOURCE: &str = r"
N :: 4 * 1024 * 1024 * 1024 + 16;

Large :: struct { head: [N] u8; tail: s64; }
variable: Large;

#program_export
touch :: (at: s64) -> s64 #c_call #no_context {
    local: Large = ---;
    local.head[at] = 1;
    variable.head[at] = local.head[at];
    return variable.tail;
}
";

#[test]
fn storage_past_4_gib_keeps_its_size() {
    let variant = support::VARIANTS[0];
    let compiler = variant.compile(SOURCE);
    let dir = TempDir::new("large-types");
    let ir = dir.join("module.ll");

    variant.emit(&compiler, &dir.join("module.o"), Some(&ir));

    let text = std::fs::read_to_string(&ir).unwrap();
    let line = |has: &[&str]| {
        text.lines()
            .find(|line| has.iter().all(|part| line.contains(part)))
            .unwrap_or_else(|| panic!("no line has {has:?}:\n{text}"))
    };

    // 4 GiB, the 16 bytes and `tail`.
    for storage in ["@variable.", "= alloca"] {
        line(&[storage, "[4294967320 x i8]"]);
    }
}
