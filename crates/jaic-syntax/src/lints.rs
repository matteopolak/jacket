//! The lint registry: every rule `jailint` checks and every warning `jaic` makes, in one table.
//!
//! A [`LintInfo`] holds what no tool should have to decide for itself: the name that settings,
//! flags, `allow(...)` comments and the documentation use, the category, the level the rule has
//! when nothing configures it, how an editor shows its findings ([`Tag`]), and who computes it
//! ([`Owner`]). The check stays with its owner; the table only says it exists.
//!
//! A name is never reused. A rule that is renamed keeps its old name in [`LintInfo::former`], so
//! settings and comments that use it still work.
use crate::diagnostics::Level;

mod finding;
mod levels;
pub use finding::{Edit, Fix, Lint, SecondaryLabel};
pub use levels::{CHECKS, COMPILER, LintLevels, Override, names};

/// A group of rules, named like a rule in settings, `-A`/`-W`/`-D` and `allow(...)` comments.
/// Its level is the default of every rule in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Category {
    Correctness,
    Suspicious,
    Complexity,
    Style,
    Perf,
    Pedantic,
    Restriction,
}

impl Category {
    /// Every category, from `correctness` to `restriction`.
    pub const ALL: [Category; 7] = [
        Category::Correctness,
        Category::Suspicious,
        Category::Complexity,
        Category::Style,
        Category::Perf,
        Category::Pedantic,
        Category::Restriction,
    ];

    /// The name settings and command-line flags use for the category.
    pub const fn as_str(self) -> &'static str {
        match self {
            Category::Correctness => "correctness",
            Category::Suspicious => "suspicious",
            Category::Complexity => "complexity",
            Category::Style => "style",
            Category::Perf => "perf",
            Category::Pedantic => "pedantic",
            Category::Restriction => "restriction",
        }
    }

    /// What the category holds, for `docs/reference/lint-rules.md`.
    pub fn about(self) -> &'static str {
        match self {
            Category::Correctness => "code that is wrong: it does not do what it says",
            Category::Suspicious => "code that is most likely wrong, or does nothing",
            Category::Complexity => "code that says something in a roundabout way",
            Category::Style => "code that works but is not written the usual way",
            Category::Perf => "code that could be faster",
            Category::Pedantic => "stricter checks with more false positives",
            Category::Restriction => "checks that forbid things a project may choose to avoid",
        }
    }

    /// The category named `text` (the inverse of [`as_str`](Category::as_str)), or `None`.
    pub fn parse(text: &str) -> Option<Category> {
        Category::ALL.into_iter().find(|c| c.as_str() == text)
    }

    /// The default level of the rules in this category.
    pub const fn level(self) -> Level {
        match self {
            Category::Correctness => Level::Deny,
            Category::Suspicious | Category::Complexity | Category::Style | Category::Perf => {
                Level::Warn
            }
            Category::Pedantic | Category::Restriction => Level::Allow,
        }
    }
}

/// Which program computes a rule's findings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Owner {
    /// The compiler, while it checks.
    Jaic,
    /// `jailint`, over the checked program.
    Jailint,
}

impl Owner {
    /// The program's name, which an editor shows as the source of a finding.
    pub const fn as_str(self) -> &'static str {
        match self {
            Owner::Jaic => "jaic",
            Owner::Jailint => "jailint",
        }
    }
}

/// How an editor shows the range of a finding besides underlining it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tag {
    /// The code is not used or not reached: the editor fades it.
    Unnecessary,
    /// The code uses something marked `#deprecated`: the editor strikes it through.
    Deprecated,
}

/// One lint rule: a check `jaic` or `jailint` makes, with the settings that apply to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct LintInfo {
    /// The name settings, flags, comments, docs and URLs use. Never reused.
    pub name: &'static str,
    pub category: Category,
    /// What the rule does when nothing configures it: its category's level unless set here.
    pub default: Level,
    /// How an editor shows the range: faded, struck through, or plain.
    pub tag: Option<Tag>,
    /// One line, for `--list` and the rule's page.
    pub summary: &'static str,
    pub owner: Owner,
    /// Earlier names, still accepted in settings and comments and redirected by the docs site.
    pub former: &'static [&'static str],
    /// Whether the rule is one of the compiler's own warnings, which settings and flags can
    /// also set all at once as `compiler`.
    pub compiler: bool,
}

impl LintInfo {
    const fn new(
        owner: Owner,
        name: &'static str,
        category: Category,
        summary: &'static str,
    ) -> LintInfo {
        LintInfo {
            name,
            category,
            default: category.level(),
            tag: None,
            summary,
            owner,
            former: &[],
            compiler: false,
        }
    }

    /// A warning the compiler makes: it is one of the `compiler` group and `warn` by default.
    const fn warning(name: &'static str, summary: &'static str) -> LintInfo {
        let mut info = LintInfo::new(Owner::Jaic, name, Category::Suspicious, summary);

        info.default = Level::Warn;
        info.compiler = true;
        info
    }

    /// A rule `jailint` checks.
    const fn jailint(name: &'static str, category: Category, summary: &'static str) -> LintInfo {
        LintInfo::new(Owner::Jailint, name, category, summary)
    }

    /// A rule `jaic` checks from what the checker recorded (`jaic::meaning`).
    const fn meaning(name: &'static str, category: Category, summary: &'static str) -> LintInfo {
        LintInfo::new(Owner::Jaic, name, category, summary)
    }

    const fn tag(mut self, tag: Tag) -> LintInfo {
        self.tag = Some(tag);
        self
    }

    const fn former(mut self, former: &'static [&'static str]) -> LintInfo {
        self.former = former;
        self
    }

    /// The page of the rule on the documentation site. Findings and editor diagnostics link to it.
    pub fn url(&self) -> String {
        rule_url(self.name)
    }
}

/// The page of the rule `name` on the documentation site.
pub fn rule_url(name: &str) -> String {
    format!("https://jacket.matteopolak.com/lint-rules/{name}")
}

/// Every rule, sorted by name: the rules `jailint` checks and the warnings `jaic` makes. A test
/// holds the table to the diagnostic catalog, so the warnings in it are the catalog's.
pub fn lints() -> &'static [LintInfo] {
    TABLE
}

/// Published names of rules that are gone: a setting may still name them, and they set nothing.
pub const RETIRED: &[&str] = &["host-twin-unavailable"];

/// The rule called `name` (its current name; see [`resolve`] for a former one).
pub fn lint(name: &str) -> Option<&'static LintInfo> {
    let table = lints();

    table
        .binary_search_by(|lint| lint.name.cmp(name))
        .ok()
        .map(|i| &table[i])
}

/// The rule that `name` names now: its own name, or one it used to have.
pub fn resolve(name: &str) -> Option<&'static LintInfo> {
    lint(name).or_else(|| lints().iter().find(|lint| lint.former.contains(&name)))
}

const TABLE: &[LintInfo] = &[
    LintInfo::jailint(
        "absurd_comparison",
        Category::Correctness,
        "a comparison an unsigned value always passes or fails (`u >= 0`)",
    ),
    LintInfo::jailint(
        "almost_swapped",
        Category::Correctness,
        "`a = b; b = a;`, a swap that sets both to `b`",
    ),
    LintInfo::jailint(
        "approx_constant",
        Category::Style,
        "a hand-typed `3.14159` or `1.4142` where `Math` has the constant",
    ),
    LintInfo::jailint(
        "assert_constant",
        Category::Style,
        "`assert(true)` or `#assert true`, which can never fail",
    ),
    LintInfo::jailint(
        "autocast_in_arg",
        Category::Restriction,
        "`xx`, the automatic cast, written as an argument of a call",
    ),
    LintInfo::jailint(
        "autocast_used",
        Category::Restriction,
        "`xx`, the automatic cast, outside a call's arguments",
    ),
    LintInfo::jailint(
        "bad_bit_mask",
        Category::Correctness,
        "a mask test that can never match (`(x & 4) == 1`, `(x | 2) == 0`)",
    ),
    LintInfo::jailint(
        "banner_comment",
        Category::Style,
        "a comment that is only a line of `-`, `=` or `*` fencing off a section",
    ),
    LintInfo::jailint(
        "bitwise_precedence",
        Category::Suspicious,
        "a bitwise operator that binds differently than in C (`1 << n - 1`)",
    ),
    LintInfo::jailint(
        "bool_comparison",
        Category::Complexity,
        "comparing a bool with `true` or `false`",
    ),
    LintInfo::jailint(
        "bool_to_int_with_if",
        Category::Pedantic,
        "`ifx c then 1 else 0`, a `bool` turned into an integer with a branch",
    ),
    LintInfo::jailint(
        "broken_doc_link",
        Category::Style,
        "a link in a doc comment (`[name]`) that names no declaration",
    ),
    LintInfo::warning("cast-shift-precedence", "a cast whose operand is a shift, which happens first in the operand's own, narrower type"),
    LintInfo::warning("checking-time-limit", "the editor stopped checking after its time limit, so the results are partial"),
    LintInfo::jailint(
        "cognitive_complexity",
        Category::Pedantic,
        "a procedure whose branching scores above `max-complexity` (default 25)",
    ),
    LintInfo::jailint(
        "constant_condition",
        Category::Suspicious,
        "an `if` or `while` whose condition the compiler shows is always true or false",
    ),
    LintInfo::jailint(
        "context_spelling",
        Category::Style,
        "`Context` where `#Context` names the context's type",
    ),
    LintInfo::warning("convert-literal-float32", "this literal is <…> as a float32"),
    LintInfo::jailint(
        "defer_frees_returned",
        Category::Correctness,
        "`defer free(p);` followed by `return p;`, which hands back freed memory",
    ),
    LintInfo::jailint(
        "defer_in_loop",
        Category::Suspicious,
        "a `defer` in a loop body that cleans up something from outside the loop",
    ),
    LintInfo::warning("deprecated-backtick", "a backtick form in a macro that has a replacement: `` `return ``, `` `defer ``, `` `push_context,defer_pop `` or `` `name ``"),
    LintInfo::warning("deprecated_use", "a use of a declaration marked `#deprecated`").former(&["deprecated-use"]).tag(Tag::Deprecated),
    LintInfo::jailint(
        "detached_doc_comment",
        Category::Pedantic,
        "a comment that reads as a declaration's docs but has a blank line between it and the declaration",
    ),
    LintInfo::jailint(
        "double_free",
        Category::Correctness,
        "two calls that free the same variable with nothing in between (`free(p); free(p);`)",
    ),
    LintInfo::jailint(
        "dropped_result",
        Category::Suspicious,
        "a call drops the `bool` that follows the values it keeps (`n := to_integer(s);`)",
    ),
    LintInfo::jailint(
        "duplicate_condition",
        Category::Suspicious,
        "an `else if` that repeats an earlier condition",
    ),
    LintInfo::jailint(
        "element_count_as_bytes",
        Category::Correctness,
        "`memcpy(d, xs.data, xs.count)` with elements wider than a byte",
    ),
    LintInfo::jailint(
        "enum_member_prefix",
        Category::Style,
        "every member of an enum starts with the enum's name",
    ),
    LintInfo::jailint(
        "erasing_op",
        Category::Suspicious,
        "an operation that is always `0` (`x * 0`, `x & 0`)",
    ),
    LintInfo::jailint(
        "excessive_bools",
        Category::Restriction,
        "a procedure with more `bool` parameters than `max-bools` (default 3)",
    ),
    LintInfo::jailint(
        "excessive_nesting",
        Category::Pedantic,
        "blocks nested deeper than `max-nesting` (default 6)",
    ),
    LintInfo::jailint(
        "exit_in_module",
        Category::Restriction,
        "a module ends the process",
    ),
    LintInfo::jailint(
        "field_reassign_with_default",
        Category::Pedantic,
        "`x: T; x.a = 1; x.b = 2;` where a struct literal `x := T.{ a = 1, b = 2 }` sets the fields at the declaration",
    ),
    LintInfo::jailint(
        "float_equality",
        Category::Pedantic,
        "`==` or `!=` between two computed floats",
    ),
    LintInfo::jailint(
        "float_loop_counter",
        Category::Pedantic,
        "a `while` loop counted in floats (`while t < 1.0 { t += 0.1; }`)",
    ),
    LintInfo::warning("foreign-library-directive", "`#foreign_library` and `#foreign_system_library`, the older spellings of `#library` and `#system_library`"),
    LintInfo::warning("format-extra-argument", "a format string given arguments that no `%` prints"),
    LintInfo::warning("format-missing-argument", "a format string with more `%` than arguments"),
    LintInfo::jailint(
        "format_push_string",
        Category::Perf,
        "`append(*b, tprint(...))`, which formats into a new string to add it to a builder",
    ),
    LintInfo::jailint(
        "freestanding",
        Category::Restriction,
        "code that cannot work, or misbehaves, with no operating system or on a microcontroller",
    ),
    LintInfo::jailint(
        "identical_branches",
        Category::Suspicious,
        "an `if`/`else` or `ifx` whose branches are the same",
    ),
    LintInfo::jailint(
        "identical_case_bodies",
        Category::Pedantic,
        "two cases of a `switch` with the same body, which could list their values together",
    ),
    LintInfo::jailint(
        "identical_operands",
        Category::Suspicious,
        "an operator with the same expression on both sides (`a == a`)",
    ),
    LintInfo::jailint(
        "identity_op",
        Category::Complexity,
        "an operation that changes nothing (`x + 0`, `x * 1`)",
    ),
    LintInfo::jailint(
        "if_not_else",
        Category::Pedantic,
        "an `if` or `ifx` with a negated condition and an `else`",
    ),
    LintInfo::jailint(
        "impossible_comparison",
        Category::Correctness,
        "comparisons of one integer that never pass together (`x > 5 && x < 3`)",
    ),
    LintInfo::jailint(
        "incomplete_enum_switch",
        Category::Pedantic,
        "a `switch` on an enum that neither covers every member nor has a default case",
    ),
    LintInfo::jailint(
        "index_only_loop",
        Category::Complexity,
        "`for i: 0..xs.count-1` where `i` only indexes `xs`",
    ),
    LintInfo::jailint(
        "infinite_loop",
        Category::Suspicious,
        "a `while` whose condition nothing in the loop changes",
    ),
    LintInfo::jailint(
        "int_plus_one",
        Category::Complexity,
        "`x >= y + 1`, which is `x > y`",
    ),
    LintInfo::jailint(
        "integer_division_in_float",
        Category::Suspicious,
        "an integer division whose result is used as a float",
    ),
    LintInfo::jailint(
        "jaic_numeric_type",
        Category::Restriction,
        "`s128`, `u128`, `float16` or `float128`, jaic extension number types",
    ),
    LintInfo::jailint(
        "large_stack_array",
        Category::Pedantic,
        "a local fixed array bigger than `max-stack-array-bytes` (default 64 KiB)",
    ),
    LintInfo::jailint(
        "leaked_allocation",
        Category::Pedantic,
        "a local holding inferred owned storage that is never freed, returned or handed on",
    ),
    LintInfo::jailint(
        "leaked_temporary",
        Category::Suspicious,
        "an inferred owned result that is only compared, measured, indexed or printed, so nothing can free it",
    ),
    LintInfo::jailint(
        "loop_with_break_condition",
        Category::Complexity,
        "`while true { if !c break; ... }`, a loop whose condition is its first statement",
    ),
    LintInfo::jailint(
        "lossy_xx",
        Category::Pedantic,
        "`xx` that narrows a number to a smaller type",
    ),
    LintInfo::jailint(
        "magic_number",
        Category::Pedantic,
        "an unexplained number in arithmetic, a comparison or an assignment",
    ),
    LintInfo::jailint(
        "manual_array_find",
        Category::Complexity,
        "a loop that searches an array and breaks with a found flag or index, which `array_find` does",
    ),
    LintInfo::jailint(
        "manual_assign_op",
        Category::Complexity,
        "`a = a + b` instead of `a += b`",
    ),
    LintInfo::jailint(
        "manual_clamp",
        Category::Complexity,
        "a value kept between two constant bounds by hand instead of with `clamp`",
    ),
    LintInfo::jailint(
        "manual_index_counter",
        Category::Complexity,
        "a counter incremented in a `for` loop that always equals `it_index`",
    ),
    LintInfo::jailint(
        "manual_memcpy",
        Category::Perf,
        "`for i: 0..n-1 { dst[i] = src[i]; }`, an element-by-element copy `memcpy` does at once",
    ),
    LintInfo::warning("metaprogram-warning", "a warning a metaprogram reported itself"),
    LintInfo::jailint(
        "min_max",
        Category::Correctness,
        "`min(0, max(100, x))`, a clamp that is always one bound",
    ),
    LintInfo::jailint(
        "misrefactored_assign_op",
        Category::Correctness,
        "`a += a + b`, an update that applies the operator to `a` twice",
    ),
    LintInfo::jailint(
        "missing_doc",
        Category::Restriction,
        "an exported procedure, struct or enum with no doc comment",
    ),
    LintInfo::jailint(
        "mixed_case_hex_literals",
        Category::Style,
        "a hex literal with both upper and lower case digits (`0xDeadbeef`)",
    ),
    LintInfo::jailint(
        "modified_range_bound",
        Category::Suspicious,
        "a variable bounding a `for` range assigned in the loop, which does not change it",
    ),
    LintInfo::warning("module-private-name", "`Module.name` names something declared under `#scope_module`"),
    LintInfo::jailint(
        "narrow_pointers",
        Category::Restriction,
        "code that assumes 8-byte pointers (high-bit tagging, `*u64` over a pointer)",
    ),
    LintInfo::jailint(
        "needless_bool",
        Category::Complexity,
        "`ifx c then true else false` and `if c return true; else return false;`",
    ),
    LintInfo::jailint(
        "needless_continue",
        Category::Style,
        "a `continue` as the last thing a loop body does",
    ),
    LintInfo::jailint(
        "neg_cmp_float",
        Category::Pedantic,
        "`!(a < b)` on floats, which differs from `a >= b` when a value is NaN",
    ),
    LintInfo::jailint("neg_multiply", Category::Style, "`x * -1`, which is `-x`"),
    LintInfo::jailint(
        "no_effect",
        Category::Suspicious,
        "a statement that computes a value and drops it (`x == 5;`)",
    ),
    LintInfo::jailint(
        "note_ends_with_separator",
        Category::Suspicious,
        "a note whose text ends with `,` or `;`, which was probably meant to end the list or statement",
    ),
    LintInfo::warning("place-directive", "`#place a;` in a struct body, the older way to overlay members"),
    LintInfo::jailint(
        "platform_leak",
        Category::Restriction,
        "portable code imports something that asserts an operating system it is not built for",
    ),
    LintInfo::jailint(
        "pointer_into_resizable",
        Category::Suspicious,
        "a pointer into a resizable array used after a `@GrowsArray` call may have moved the array (`p := *xs[i]; array_add(*xs, v); use(p);`)",
    ),
    LintInfo::jailint(
        "pointer_lifetime",
        Category::Restriction,
        "a pointer used after its storage moves or its element becomes invalid",
    ),
    LintInfo::warning("prefix-dereference", "`<<p`, a dereference written before the pointer"),
    LintInfo::jailint(
        "print_in_module",
        Category::Restriction,
        "a module writes to the program's output",
    ),
    LintInfo::warning("proc-not-all-control", "not all control paths return a value"),
    LintInfo::jailint(
        "push_in_static_if",
        Category::Suspicious,
        "a scoped push directly in an `#if` arm, which lasts past the arm",
    ),
    LintInfo::jailint(
        "range_past_count",
        Category::Correctness,
        "`for i: 0..xs.count` indexing `xs[i]`, one past the end",
    ),
    LintInfo::jailint(
        "redundant_alias",
        Category::Complexity,
        "a local that only exists to be copied into another local or returned",
    ),
    LintInfo::jailint(
        "redundant_cast",
        Category::Complexity,
        "a cast to the type the value already has",
    ),
    LintInfo::jailint(
        "redundant_deref",
        Category::Complexity,
        "`p.*.field` where `p.field` means the same",
    ),
    LintInfo::jailint(
        "remove_in_for",
        Category::Correctness,
        "removing from an array while a `for` walks it forward",
    ),
    LintInfo::jailint(
        "returned_local_address",
        Category::Correctness,
        "`return *x;` with `x` a local, a pointer into a stack frame that is gone",
    ),
    LintInfo::jailint(
        "reversed_range",
        Category::Correctness,
        "a range whose start is above its end, which never runs",
    ),
    LintInfo::jailint(
        "self_assignment",
        Category::Suspicious,
        "a value assigned to itself (`x = x;`)",
    ),
    LintInfo::jailint(
        "shadowed_it",
        Category::Suspicious,
        "a nested `for` hides an `it` the enclosing loop uses",
    ),
    LintInfo::jailint(
        "shadowed_local",
        Category::Pedantic,
        "a local variable named like a parameter or another local in an enclosing scope of the same procedure",
    ),
    LintInfo::jailint(
        "shift_overflow",
        Category::Suspicious,
        "a shift by at least the bit width of its operand (`x << 40` with `x: s32`)",
    ),
    LintInfo::jailint(
        "single_case_switch",
        Category::Style,
        "a `switch` with a single case, which is an `if`",
    ),
    LintInfo::jailint(
        "string_literal_write",
        Category::Correctness,
        "a write into a string literal, which is read-only (`s := \"abc\"; s[0] = x;`)",
    ),
    LintInfo::warning("target-features-directive", "`#target_features \"...\"` in a procedure header"),
    LintInfo::jailint(
        "temp_storage_escape",
        Category::Pedantic,
        "temporary storage (`tprint`, `talloc`, or a procedure returning it) stored in a global or through a pointer, or returned",
    ),
    LintInfo::jailint(
        "todo_marker",
        Category::Restriction,
        "a comment with a `TODO`, `FIXME`, `XXX` or `HACK` marker",
    ),
    LintInfo::jailint(
        "too_many_arguments",
        Category::Restriction,
        "a procedure with more parameters than `max-arguments` (default 7)",
    ),
    LintInfo::warning("unapplied-build-profile", "a build profile that no workspace writing output received"),
    LintInfo::jailint(
        "unchecked_directive",
        Category::Restriction,
        "`#no_abc`, `#no_aoc` or `#asm` with no comment saying why",
    ),
    LintInfo::jailint(
        "unclosed_resource",
        Category::Suspicious,
        "a local opened by an `@Opens` call (`file_open`, `append(*builder, ..)`) that nothing closes",
    ),
    LintInfo::jailint(
        "unconditional_recursion",
        Category::Correctness,
        "a procedure that calls itself on every path, so it never returns",
    ),
    LintInfo::jailint(
        "uninit_read",
        Category::Correctness,
        "a variable declared `= ---` read before anything is written to it",
    ),
    LintInfo::jailint(
        "union_read",
        Category::Pedantic,
        "a union member read without checking which one is live",
    ),
    LintInfo::meaning(
        "unknown_allow",
        Category::Suspicious,
        "a `jailint:` comment that does nothing: an unknown rule, or a block comment",
    ),
    LintInfo::jailint(
        "unnecessary_force_cast",
        Category::Complexity,
        "`cast,force` where the value already has the type or the conversion widens",
    ),
    LintInfo::jailint(
        "unnecessary_semicolon",
        Category::Style,
        "a `;` that ends nothing (`x = 1;;`, `if c { ... };`)",
    ),
    LintInfo::jailint(
        "unpaired_lock",
        Category::Suspicious,
        "a `@Locks` call with a path that returns or ends without a matching `@Unlocks`",
    ),
    LintInfo::jailint(
        "unportable_asm",
        Category::Restriction,
        "an `#asm` block in code built for a CPU that cannot hold it",
    ),
    LintInfo::jailint(
        "unportable_run",
        Category::Restriction,
        "a `#run` that makes a call some machine building the program cannot make; `#run,host` can",
    ),
    LintInfo::meaning(
        "unreachable_declaration",
        Category::Pedantic,
        "a top-level declaration that nothing reachable from the program's roots uses",
    )
    .tag(Tag::Unnecessary),
    LintInfo::warning("unreachable_statements", "statements that follow a `return`, `break` or `continue` and never run").former(&["unreachable-statements"]).tag(Tag::Unnecessary),
    LintInfo::jailint(
        "unreadable_literal",
        Category::Pedantic,
        "a long number without `_` separators (`1000000`, `0xdeadbeef`)",
    ),
    LintInfo::jailint(
        "unsigned_range_end_minus_one",
        Category::Suspicious,
        "`for 0..n-1` with an unsigned `n`, which wraps around when `n` is 0",
    ),
    LintInfo::meaning(
        "unused_import",
        Category::Style,
        "an `#import` nothing in its scope uses",
    )
    .tag(Tag::Unnecessary),
    LintInfo::meaning(
        "unused_note",
        Category::Restriction,
        "a note that no compile-time code read",
    ).tag(Tag::Unnecessary),
    LintInfo::meaning(
        "unused_parameter",
        Category::Style,
        "a parameter the procedure never uses",
    )
    .tag(Tag::Unnecessary),
    LintInfo::meaning(
        "unused_private_declaration",
        Category::Suspicious,
        "a `#scope_file` declaration that nothing in its file uses",
    )
    .tag(Tag::Unnecessary),
    LintInfo::meaning(
        "unused_result",
        Category::Suspicious,
        "a call to a `@UseResult` procedure, as a statement",
    ),
    LintInfo::meaning(
        "unused_suppression",
        Category::Suspicious,
        "a name in a `// jailint: allow(...)` comment or `@jailint_allow` note that silences nothing",
    ).tag(Tag::Unnecessary),
    LintInfo::meaning(
        "unused_variable",
        Category::Style,
        "a local variable that is never used",
    )
    .tag(Tag::Unnecessary),
    LintInfo::warning("unwritten-output", "a workspace that asks for output, checked with `jaic -check`, which writes none"),
    LintInfo::jailint(
        "use_after_free",
        Category::Correctness,
        "a variable read after a call freed it (`free(p); use(p);`, or a wrapper that frees)",
    ),
    LintInfo::jailint(
        "useless_format",
        Category::Complexity,
        "`tprint(\"%\", s)` or `sprint(\"%\", s)` with a string `s`, which only copies it",
    ),
    LintInfo::jailint(
        "useless_resizable",
        Category::Perf,
        "a local `[..] T` that is only filled with a known number of `array_add` calls and never resized",
    ),
    LintInfo::jailint(
        "using_pollution",
        Category::Pedantic,
        "a `using` of a struct whose members share names with parameters, locals or globals already in scope",
    ),
    LintInfo::jailint(
        "wrapping_constant",
        Category::Correctness,
        "a constant that wraps to the type the other operand gives it (`(0xffff_ffff - 40) / h`)",
    ),
    LintInfo::jailint("zero_ptr", Category::Style, "`cast(*T) 0`, which is `null`"),
];

#[cfg(test)]
mod tests {
    use super::*;

    /// Every name the registry has published, one per line. A name leaves the table only as a
    /// `former` name of another entry or in `RETIRED`; a new rule adds its line here.
    const PUBLISHED: &str = include_str!("lints/published.txt");

    #[test]
    fn names_are_sorted_unique_and_never_a_former_name() {
        let table = lints();

        assert!(table.windows(2).all(|w| w[0].name < w[1].name));

        for lint in table {
            for old in lint.former {
                assert!(
                    self::lint(old).is_none(),
                    "`{old}` is a former name of `{}` and a rule's name",
                    lint.name
                );
            }
        }
    }

    #[test]
    fn a_published_name_is_still_accepted() {
        for name in PUBLISHED.lines() {
            assert!(
                resolve(name).is_some() || RETIRED.contains(&name),
                "`{name}` was published and left the table; list it in `former` of its successor"
            );
        }
    }

    #[test]
    fn every_name_is_published() {
        let published: Vec<_> = PUBLISHED.lines().collect();

        for lint in lints() {
            assert!(
                published.contains(&lint.name),
                "add `{}` to lints/published.txt",
                lint.name
            );
        }
    }

    #[test]
    fn the_compiler_warnings_in_the_table_are_the_catalogs() {
        use crate::diagnostics::{Code, Severity};

        let warnings: Vec<Code> = Code::ALL
            .iter()
            .copied()
            .filter(|c| c.severity() == Severity::Warning && c.area() != "tools")
            .collect();
        let entries: Vec<_> = lints().iter().filter(|l| l.compiler).collect();

        assert_eq!(warnings.len(), entries.len());

        for code in warnings {
            let entry = lint(code.name())
                .unwrap_or_else(|| panic!("`{}` is not in the table", code.name()));

            assert!(
                entry.compiler && entry.owner == Owner::Jaic,
                "{}",
                code.name()
            );
            assert_eq!(entry.summary, code.summary(), "{}", code.name());
            assert_eq!(entry.default, Level::Warn, "{}", code.name());
        }
    }

    #[test]
    fn a_rule_defaults_to_its_category_unless_set() {
        for lint in lints().iter().filter(|l| !l.compiler) {
            assert_eq!(lint.default, lint.category.level(), "{}", lint.name);
        }
    }

    #[test]
    fn renamed_warnings_keep_their_old_names_and_carry_tags() {
        let deprecated = resolve("deprecated-use").unwrap();

        assert_eq!(deprecated.name, "deprecated_use");
        assert_eq!(deprecated.tag, Some(Tag::Deprecated));
        assert_eq!(
            lint("unreachable_statements").unwrap().tag,
            Some(Tag::Unnecessary)
        );
    }

    #[test]
    fn faded_rules_are_the_unused_and_unreachable_ones() {
        let faded: Vec<_> = lints()
            .iter()
            .filter(|l| l.tag == Some(Tag::Unnecessary))
            .map(|l| l.name)
            .collect();

        assert_eq!(
            faded,
            [
                "unreachable_declaration",
                "unreachable_statements",
                "unused_import",
                "unused_note",
                "unused_parameter",
                "unused_private_declaration",
                "unused_suppression",
                "unused_variable",
            ]
        );
    }
}
