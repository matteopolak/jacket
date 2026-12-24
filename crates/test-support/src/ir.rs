//! Assertions over textual LLVM IR (what `emit_ir` writes).
//!
//! They fail with the whole IR in the message, so a failing test shows what was emitted.

/// The text of the function `@name`, from its `define` line to the closing `}`.
#[must_use]
pub fn function<'a>(ir: &'a str, name: &str) -> Option<&'a str> {
    let needle = format!("@{name}(");
    let start = ir
        .match_indices(&needle)
        .map(|(at, _)| ir[..at].rfind('\n').map_or(0, |n| n + 1))
        .find(|&line| ir[line..].starts_with("define "))?;
    let end = ir[start..].find("\n}").map_or(ir.len(), |n| start + n + 2);

    Some(&ir[start..end])
}

/// [`function`], panicking with the whole IR when there is no such function.
///
/// # Panics
/// When `ir` has no function `@name`.
#[must_use]
pub fn body<'a>(ir: &'a str, name: &str) -> &'a str {
    function(ir, name).unwrap_or_else(|| panic!("no function @{name} in\n{ir}"))
}

/// Whether some line of `ir` contains every one of `parts`.
#[must_use]
pub fn has_line(ir: &str, parts: &[&str]) -> bool {
    ir.lines()
        .any(|line| parts.iter().all(|part| line.contains(part)))
}

/// Requires `ir` to contain `text`.
pub fn assert_contains(ir: &str, text: &str) {
    assert!(ir.contains(text), "the IR lacks {text:?}:\n{ir}");
}

/// Requires `ir` not to contain `text`.
pub fn assert_lacks(ir: &str, text: &str) {
    assert!(!ir.contains(text), "the IR has {text:?}:\n{ir}");
}

/// Requires a line of `ir` that contains every one of `parts`.
pub fn assert_line(ir: &str, parts: &[&str]) {
    assert!(
        has_line(ir, parts),
        "no IR line has all of {parts:?}:\n{ir}"
    );
}

/// Requires the body of `@name` to contain `text`.
pub fn assert_function_contains(ir: &str, name: &str, text: &str) {
    let body = function(ir, name).unwrap_or_else(|| panic!("no function @{name}:\n{ir}"));

    assert!(body.contains(text), "@{name} lacks {text:?}:\n{body}");
}

/// The instructions of the function `name` in `llvm-objdump -d` output, one per line with the address
/// and bytes removed (`umulh x0, x0, x1`). The symbol may carry the platform's underscore prefix.
///
/// # Panics
/// When `disassembly` has no such function.
#[must_use]
pub fn instructions(disassembly: &str, name: &str) -> Vec<String> {
    let mut lines = disassembly.lines();
    let found = lines.any(|line| {
        line.trim_end().ends_with(&format!("<{name}>:"))
            || line.trim_end().ends_with(&format!("<_{name}>:"))
    });

    assert!(found, "no function {name} in\n{disassembly}");

    lines
        .take_while(|line| !line.trim().is_empty())
        .filter_map(|line| line.split_once(':').map(|(_, rest)| rest))
        // x86 shows the instruction bytes before the mnemonic; arm64 shows one word.
        .map(|rest| {
            rest.split('\t')
                .filter(|part| !part.trim().is_empty())
                .skip(1)
                .collect::<Vec<_>>()
                .join(" ")
        })
        .filter(|line| !line.is_empty())
        .collect()
}

/// Requires the disassembly of `tests/compiler/semantics/multiply-wide.jai` to compute each high half with one
/// widening multiply (`umulh`; `mul` or `mulx` on x86-64) and no split into 32-bit halves.
/// An unoptimized object keeps the unused low half, so `unused_low` allows one more `mul` per function.
///
/// # Panics
/// When a function multiplies more than once, shifts by 32 or masks to 32 bits.
pub fn assert_single_widening_multiply(disassembly: &str, arm64: bool, unused_low: bool) {
    for (name, wanted) in [(
        "high_unsigned",
        if arm64 {
            "umulh"
        } else {
            "mul"
        },
    )] {
        let code = instructions(disassembly, name);
        let mnemonic = |line: &String| {
            line.split_whitespace()
                .next()
                .unwrap_or_default()
                .to_string()
        };
        let multiplies: Vec<String> = code
            .iter()
            .map(mnemonic)
            .filter(|m| m.contains("mul") && !m.contains("add"))
            .collect();

        assert!(
            multiplies.len() == 1 || (unused_low && multiplies.len() == 2),
            "{name} multiplies {multiplies:?}, wanted one {wanted}:\n{}",
            code.join("\n")
        );
        assert!(
            multiplies
                .iter()
                .filter(|m| m.starts_with(wanted) || *m == "mulx")
                .count()
                >= 1,
            "{name}: {multiplies:?}, wanted {wanted}:\n{}",
            code.join("\n")
        );

        for line in &code {
            assert!(
                // `$0x20` on the stack pointer is a 32-byte frame, not a half.
                line.ends_with("%rsp")
                    || (!line.contains("#32")
                        && !line.contains("$0x20")
                        && !line.contains("0xffffffff")),
                "{name} splits into 32-bit halves: {line}\n{}",
                code.join("\n")
            );
        }
    }

    let low = instructions(disassembly, "low_unsigned");
    let lows = low
        .iter()
        .filter(|line| {
            line.split_whitespace()
                .next()
                .is_some_and(|m| m.contains("mul"))
        })
        .count();

    assert!(
        lows == 1 || (unused_low && lows == 2),
        "low_unsigned:\n{}",
        low.join("\n")
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    const IR: &str = "declare void @ext()\n\ndefine i8 @flag() {\nentry:\n  ret i8 0\n}\n\ndefine i32 @main() {\n  call void @flag()\n  ret i32 1\n}\n";

    #[test]
    fn extracts_a_function() {
        assert_eq!(
            function(IR, "flag"),
            Some("define i8 @flag() {\nentry:\n  ret i8 0\n}")
        );
        assert!(function(IR, "main").unwrap().contains("ret i32 1"));
        assert_eq!(function(IR, "ext"), None);
        assert_eq!(function(IR, "absent"), None);
    }

    #[test]
    fn lines_and_text() {
        assert!(has_line(IR, &["call", "@flag"]));
        assert!(!has_line(IR, &["ret i8", "ret i32"]));
        assert_contains(IR, "ret i8 0");
        assert_lacks(IR, "unreachable");
        assert_function_contains(IR, "flag", "ret i8 0");
    }

    #[test]
    #[should_panic(expected = "lacks")]
    fn a_missing_function_text_fails() {
        assert_function_contains(IR, "flag", "ret i32");
    }
}
