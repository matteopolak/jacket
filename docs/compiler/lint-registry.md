# One lint registry, with the meaning rules in jaic

This page is the design for moving the lints that depend on what a program means out of `jailint` and into `jaic`, and for giving every lint, whoever computes it, one registry. Nothing here is built yet.

## Why change

Three things are split today that have one cause.

- **Use information is worked out twice.** `jaic` resolves every name while it checks. `unused_variable`, `unused_parameter`, `unused_import`, `unused_private_declaration`, `unreachable_declaration` and `unused_result` ask `jaic::ide` what a name resolved to, then rebuild "is this used" from those answers plus text searches that guard the places the compiler did not look. Each guard is a way to be wrong: a variable whose declaration failed to check was reported unused, and the fix was another rule about which statements of a failed body count. The compiler knows the answer exactly, and knows when it does not.
- **Two places decide the editor tag.** `jailsp` fades `DiagnosticCode::Unreachable` and strikes through `DiagnosticCode::Deprecated` in `protocol/wire.rs`, while the code that produces those findings lives in `jaic`. A lint carries no tag, so an unused variable shows as a plain warning, and a new fading rule means editing the language server.
- **Two lists of rules.** Levels, `[lint]` settings and `// jailint: allow(...)` already cover both jailint rules and compiler warnings, but through separate tables (`RULES` and `compiler_warnings()`) that the config code merges by hand. `jaic` cannot read a `[lint.rules]` entry that names a jailint rule without treating it as unknown.

## What moves, and what stays

`jaic` owns the rules about what the program means, computed while checking from sema's resolution data. `jailint` keeps the style and idiom rules, which judge how code is written.

A rule moves when its answer is a fact the checker holds. A rule that takes the checker's facts as input and then decides what is good style stays.

### Rules that move to jaic

| Rule | Reason |
| --- | --- |
| `unused_variable` | a local with no reads or writes is a fact about name resolution |
| `unused_parameter` | the same, plus every caller known from resolved calls |
| `unused_import` | sema records which import answered each lookup |
| `unused_private_declaration` | uses of a `#scope_file` name are resolution records |
| `unreachable_declaration` | reachability from the program's roots is the compiler's own call graph |
| `unused_result` | a resolved callee and its `@UseResult` note |
| `unused_note` | which compile-time code read a note is recorded by sema ([note readers](note-readers.md)) |
| `unknown_allow` | checks suppression names against the registry |
| `unused_suppression` | needs the suppression table and every finding, which the registry engine holds |
| `deprecated_use` | already in jaic; joins the registry |
| `unreachable_statements` | already in jaic (`sema/reachability.rs`); joins the registry |

The compiler's other warnings (`format-extra-argument`, `cast-shift-precedence` and the rest of `compiler_warnings()`) already live in jaic and become registry entries too.

### Rules that stay in jailint

These judge style, idiom or a heuristic over syntax and types, or run analyses of their own (lifetimes, pointers). They read the same compile but add no resolution facts to it.

- **Arithmetic, comparisons and literals:** `absurd_comparison`, `impossible_comparison`, `bad_bit_mask`, `bitwise_precedence`, `constant_condition`, `erasing_op`, `identity_op`, `identical_operands`, `self_assignment`, `shift_overflow`, `neg_cmp_float`, `float_equality`, `float_loop_counter`, `integer_division_in_float`, `unsigned_range_end_minus_one`, `wrapping_constant`, `int_plus_one`, `neg_multiply`, `min_max`, `approx_constant`, `mixed_case_hex_literals`, `unreadable_literal`, `magic_number`, `lossy_xx`, `almost_swapped`, `misrefactored_assign_op`, `manual_assign_op`, `assert_constant`, `element_count_as_bytes`, `zero_ptr`.
- **Redundant or roundabout code:** `bool_comparison`, `bool_to_int_with_if`, `needless_bool`, `needless_continue`, `if_not_else`, `identical_branches`, `identical_case_bodies`, `duplicate_condition`, `single_case_switch`, `incomplete_enum_switch`, `loop_with_break_condition`, `index_only_loop`, `manual_array_find`, `manual_clamp`, `manual_index_counter`, `manual_memcpy`, `redundant_alias`, `redundant_cast`, `redundant_deref`, `unnecessary_force_cast`, `useless_format`, `format_push_string`, `useless_resizable`, `field_reassign_with_default`, `infinite_loop`, `modified_range_bound`, `range_past_count`, `reversed_range`, `remove_in_for`, `push_in_static_if`, `unnecessary_semicolon`, `no_effect`, `dropped_result`.
- **Memory, lifetime and pointer analysis:** `pointer_lifetime`, `pointer_into_resizable`, `returned_local_address`, `use_after_free`, `double_free`, `defer_frees_returned`, `defer_in_loop`, `leaked_allocation`, `leaked_temporary`, `temp_storage_escape`, `unclosed_resource`, `unpaired_lock`, `uninit_read`, `union_read`, `string_literal_write`, `large_stack_array`, `narrow_pointers`.
- **Naming, documentation and project policy:** `banner_comment`, `broken_doc_link`, `context_spelling`, `detached_doc_comment`, `enum_member_prefix`, `missing_doc`, `note_ends_with_separator`, `todo_marker`, `shadowed_it`, `shadowed_local`, `using_pollution`, `autocast_in_arg`, `autocast_used`, `cognitive_complexity`, `excessive_bools`, `excessive_nesting`, `too_many_arguments`, `exit_in_module`, `print_in_module`, `platform_leak`, `freestanding`, `jaic_numeric_type`, `unchecked_directive`.

Two of these sit near the line. `dropped_result` stays because "a `bool` right after the value is a success flag" is a judgement, not something resolution proves. `broken_doc_link` stays because it reads documentation text; it can move later if sema starts resolving doc links.

## The registry

### Where it lives

The table lives in `jaic-syntax` next to the diagnostic catalog (`diagnostics/catalog.rs`). The config reader, `jaic`, `jailint`, `jailsp` and `jacket` all depend on that crate, and the catalog already holds the compiler's warning codes. The table lists every rule, including the ones jailint computes, so names, defaults and tags are in one place; the check of a rule stays with its owner.

```rust
pub struct LintInfo {
    /// The name settings, flags, comments, docs and URLs use. Never reused.
    pub name: &'static str,
    pub category: Category,
    /// What the rule does when nothing configures it: its category's level unless set here.
    pub default: Level,
    /// How an editor shows the range: faded, struck through, or plain.
    pub tag: Option<Tag>,
    pub summary: &'static str,
    pub owner: Owner, // Jaic | Jailint
    /// Earlier names, still accepted in settings and comments and redirected by the docs site.
    pub former: &'static [&'static str],
}

pub enum Tag { Unnecessary, Deprecated }
pub fn lints() -> &'static [LintInfo];
pub fn lint(name: &str) -> Option<&'static LintInfo>;
```

`jailint`'s `RuleInfo` keeps the check function and its reuse scope, and refers to its `LintInfo` by name instead of repeating the summary and category. A test requires the two to agree: every jailint rule module has exactly one entry owned by `Jailint`, and every such entry has a module. `jaic` has the same test for its entries.

Rule names keep their spelling, except the two compiler warnings: `deprecated-use` and `unreachable-statements` become `deprecated_use` and `unreachable_statements`, with the old names in `former`.

### Tags

| Rule | Tag |
| --- | --- |
| `unused_variable`, `unused_parameter`, `unused_import`, `unused_private_declaration`, `unreachable_declaration`, `unreachable_statements` | Unnecessary (faded) |
| `deprecated_use` | Deprecated (struck through) |
| every other rule | none |

The tag belongs to the rule, not to a finding or a client. A client reads `info.tag`; nothing else in the toolchain names a rule to decide how it looks.

## Levels, configuration and suppressions

- **Levels** are `allow`, `warn` and `deny`, taken from the rule's default, its category, `[lint.rules]`, `[[lint.overrides]]` for matching paths, and `-A`, `-W` and `-D`, in the order `config.rs` applies them today. The code that resolves a level moves from `jailint::config` into `jaic-syntax`, so `jaic` can ask the same question for a rule and a file. `compiler` stays a group name for the entries `jaic` had before.
- **Unknown names stay errors in every tool.** Because the table holds every name, `jaic` accepts `float_equality` in `[lint.rules]` and only the tool that owns the rule acts on it. A former name is accepted and reported with its current name.
- **Suppressions** keep their spelling: `// jailint: allow(rule)`, `// jailint: allow-file(rule)` and `@jailint_allow(rule)`. The parser (`suppress.rs`) moves into `jaic`, which applies it to its own findings as they are made and exposes it so `jailint` applies the same table to its findings. `all` and category names work for every rule. This also makes `allow(deprecated_use)` work, which the lint-rules page says compiler warnings do not support.
- **`unused_suppression` and `unknown_allow`** run where the findings of both owners are merged, after suppression. A name for a rule that did not run is not judged unused, as today.

## When findings are shown

The rules `jaic` owns are part of the compiler, so `jaic` reports them on every compile at their default level, like any other warning.

- Flags change a level for one compile: `-W unused_variable`, `-A unused_variable`, `-D deprecated_use`, or a category. `-D` makes a warning an error that fails the build.
- `jaic` reads the `[lint]` levels from `jacket.toml` when a project has one, so `jaic`, `jacket build` and the language server agree on what is shown.
- The warnings `jaic` prints today (the format and cast warnings, `deprecated_use`, `unreachable_statements`) stay on by default.
- `jailint` is a separate program with the style and idiom rules. `jacket lint` and the language server run it; `jaic` never does.

## Producing findings in sema

### What a finding is

`jaic` collects lint findings in a list apart from errors and compiler warnings. A finding has the rule, the range an editor tags, a message, an optional label and help, and optional fixes (the `Suggestion` type diagnostics already use). `jailint::Lint` and this type become one type. The CLI renders it like any diagnostic with the rule as its code, and the language server turns it into a protocol diagnostic.

### Where the answers come from

- **Locals and parameters.** Sema gives each binding an id when it declares one and marks it when a name resolves to it, read or written. A body's findings are made when its lowering finishes. A polymorphic body is judged over all its instances: a binding is unused only if no instance used it. A backticked name in a macro marks the caller's binding, because resolution already ended there.
- **Imports and private declarations.** Entities carry a use mark set when a lookup is answered through them. These rules are judged once, after the queue drains, over the whole program, with no extra pass.
- **Unreachable declarations.** Sema already knows the program's roots and what uses what; the rule reads that instead of rebuilding it from text.
- **Deprecated and unreachable statements.** The code in `sema/deprecated.rs` and `sema/reachability.rs` emits a finding in place of a warning.

### Incomplete checks

A use-based rule is judged only where the checker saw everything the rule depends on.

- A body that did not check to the end gets no `unused_*` findings. A binding whose declaration failed counts as used, so nothing reports it, and a use of it still counts for other bindings. This replaces the per-statement exception jailint has for failed bodies.
- Program-level rules (`unused_import`, `unused_private_declaration`, `unreachable_declaration`, `unused_note`) run only when the program compiled without errors.
- Code the compiler skipped (an `#if` branch not taken, `#asm`) records no uses. Where a scope contains such code, a name that appears in the skipped tokens counts as used. This is the only text guard that remains, and it reads the lexer's tokens of the skipped region, not the whole block.

### Ranges

The range a finding carries is what an editor fades or strikes.

- `unused_variable`, `unused_parameter`: only the name. In `a, unused := f();` the range is `unused`, not the declaration.
- `unused_import`: the `#import` statement; for a named import, the name.
- `unused_private_declaration`, `unreachable_declaration`: the whole declaration, since all of it is dead. The label sits on the name.
- `unreachable_statements`: the run of dead code, as `dead_runs` records it.
- `deprecated_use`: the used name.

A fix may cover more than the range: removing a variable edits its statement while only the name fades.

## How findings reach the CLI and the editor

- **CLI.** `jaic` renders findings with the existing diagnostic renderer after its warnings, as `warning[unused_variable]` with the same `is warn by default` note jailint prints. `jailint` renders the findings it makes and the ones `jaic` made through the same code, in source order.
- **Editor.** `DiagnosticCode` loses its `Deprecated` and `Unreachable` variants, and `Lint(&'static str)` becomes `Rule(&'static LintInfo)` for every registry rule. `protocol/wire.rs` writes `tags` from `info.tag` and `codeDescription` from the rule's URL for every rule. The `code` is the rule name, and the `source` is `jaic` or `jailint` from `info.owner`. Severity follows level (`warn` is Warning, `deny` is Error), so a faded unused variable keeps its place in the problems list. `unreachable_statements`, a fade-only hint today, becomes a faded warning.
- **Staged results.** The compile publishes the findings `jaic` made as soon as the compile is in, before jailint runs, so fades appear with errors rather than after the lint pass (`Stage::Compile`). `carried_lints` already moves findings through edits and covers both owners because they are one type.
- **Fixes.** Quick fixes carry `data.rule`, and `source.fixAll.jailint` applies the machine-applicable fixes of either owner.

## Documentation pages and URLs

- A rule's page is `https://jacket.matteopolak.com/lint-rules/<name>`. `rule_url` moves next to the table and takes a `LintInfo`.
- `docs/reference/lint-rules.md` is generated from the table by `cargo run --example lint_reference`, which reads `jaic-syntax` for names, categories, defaults and tags, and each owner's module for the prose and the executable example. The page of a moved rule is the same page: the doc comment and `tests/lint/<rule>/bad.jai` move with the rule.
- Names are never reused. A rename adds the old name to `former`, which keeps being accepted in settings and comments, and the site redirects the old page to the new one. A test fails when a published name leaves the table without being listed as `former`.
- The compiler warnings, which have pages through `jacket explain` and not on the lint-rules site, get pages on the site from the same generator.

## Performance

Rules computed in sema must cost nothing when no one asked for them.

- The checker reads a `LintSet`: the rules at a level above `allow` for the compile. Binding use marks are allocated only when a use-based rule is on, and the work of setting them is skipped otherwise. A compile with every rule set to `allow` does no lint work.
- The level of a rule for a file is looked up once per file and cached on its file id, not per finding.
- Findings are produced at the end of a body or of the program from marks already set, so the cost is a scan of bindings, not another walk of the syntax.
- `jailint` and `jailsp` turn the rules on, and they already compile with lint facts recorded. They stop running seven rules of their own, which removes the repeated entity lookups and text searches.
- The language server keeps per-body replacement (`ide_replace_body`): a body's findings are retracted and made again with the body, as its facts are ([IDE facts](ide-facts.md), Owners). Marks on entities depend on other bodies, so they are recomputed from the kept marks at the end of a pass, not by rechecking bodies.
- The measure is counted work, not time: instructions and allocations of a `jaic` build before and after, reported in the change that moves each rule, and of a build with every rule allowed (no increase). A test checks that a compile with no lint rule on allocates no use marks.

## Migration

Each step ships on its own, with the tests written first, and leaves the toolchain working.

1. **Registry table.** Add `LintInfo` to `jaic-syntax` for every jailint rule and compiler warning, with `owner`, `default`, `tag` and `former`, and make `RuleInfo` read its name, summary and category from it. Tests: the table and the rule modules agree one to one; the generated lint-rules page is unchanged except for tags; a published-name guard.
2. **One level resolver.** Move level resolution and `[lint]` parsing into `jaic-syntax`, and have `jailint::config` call it. Tests: the existing config tests, plus `jaic` accepting a jailint rule name in `[lint.rules]`.
3. **Shared suppressions.** Move `suppress.rs` into `jaic`, with jailint applying it unchanged. Tests: the suppression fixtures run against both owners' findings, and `allow(deprecated_use)` works.
4. **One finding type and one tag decision.** Introduce the shared finding type, make `jailint::Lint` an alias, and change `DiagnosticCode` to `Rule(&LintInfo)` with `wire.rs` reading `info.tag`. `deprecated_use` and `unreachable_statements` become findings. Tests: the language server's `deprecated`, `unreachable` and `staged_diagnostics` tests pass, with the fade now a warning; a wire test covers each tag and the `codeDescription` of every rule.
5. **Levels in `jaic`.** `jaic` reads `[lint]` from `jacket.toml` and takes `-W`, `-A` and `-D` for every rule it owns. Tests: `-A` silences a warning; `-D` fails the build; a `jacket.toml` level applies to `jaic`, `jacket build` and the language server alike.
6. **Use marks in sema; `unused_variable` and `unused_parameter` move.** Add the gated marks, the incomplete-body rule and name-only ranges. Delete the jailint modules once the jaic versions pass the same fixtures, including a failed declaration whose variable is not reported, a polymorphic instance, a macro backtick and a use inside an `#if` branch not taken. Tests: the `tests/lint/<rule>` fixtures run through `jaic`; the allocation test for the gate.
7. **Imports, private declarations and `unused_note`.** Entity use marks and the end-of-program pass. Tests: the same fixtures, and a program with an error reports none of them.
8. **`unreachable_declaration`.** Read the program's own use graph instead of rebuilding it, and keep `--library` working by passing it the same roots. Tests: its fixtures and the library-mode example in `docs/tools/jailint.md`.
9. **`unused_result`, `unknown_allow` and `unused_suppression`.** Move the checks; the engine judges suppressions over both owners' findings. Tests: the fixtures and the unused-suppression cases.
10. **Docs and clean-up.** Update `docs/tools/jailint.md`, `docs/reference/lint-rules.md`, [diagnostics](diagnostics.md), the [language server](language-server.md), [IDE facts](ide-facts.md) and the command-line reference, remove the jailint facts only the moved rules read, and add the changelog line.

After step 6, `jailint` derives no resolution fact that the compiler could state.

## Decisions

- A faded finding is a warning in the editor, not a hint, so unused code appears in the problems list.
- `jaic` reports its rules on every compile, including the warnings it prints today.
- Rule names are snake_case. `deprecated-use` and `unreachable-statements` become `deprecated_use` and `unreachable_statements`, and the old names stay in `former`, so existing config and suppressions keep working.
