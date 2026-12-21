# Parser

The recursive-descent parser in `crates/jaic-syntax/src/parser/` turns tokens from `lexer::lex` into an `ast::File`. It stops at the first error; there is no recovery. (The editor has a recovering variant, `parse_file_ide`.)

## Parsing rules

- Keywords are plain identifiers, recognised only where expected (`kw()`, `at_kw("if")`). Directives arrive as `Tok::Directive(name)`.
- Types are ordinary expressions: `*T` is `Unary(Star)`, `[N] T` is `ArrayType`, a bodiless procedure header is `ProcType`.
- Expressions use precedence climbing (`expr.rs`) over `binary_op` ([operators](../../language/operators.md)), then prefix operators and `cast`/`xx`, then a postfix loop (`.member`, `.*`, `[i]`, `(args)`, `.{..}`, `.[..]`).
- Parentheses aren't nodes. `(a + b)` parses to the inner expression with `Expr::parens` set. `Expr::span` leaves the parentheses out; `Expr::extent()` takes them in. Anything about how code was written (jailint, refactors) reads these, never source text. So `*Block.[a, b]` is an array of `*Block` while `*(Block.[a, b])` is an address-of.
- Files, struct bodies and blocks share one statement grammar (`stmt.rs`). Declarations (`decl.rs`) are found by lookahead: `name {, name} :`, `::` or `:=`.
- `null`, `true` and `false` always parse as literals, so variables with those names are rejected. Struct members may use them. The words that only start statements (`if`, `case`, `for`, `while`, `break`, `continue`, `remove`, `return`, `defer`, `push_context`) can't name a variable, parameter or member either: ``error: `case` is a keyword and cannot be declared``. Nor can the other reserved words that read as syntax or intrinsics (`struct`, `union`, `enum`, `cast`, `xx`, `inline`, `no_inline`, `operator`, `context`, `size_of`, `type_of`, `type_info`, `code_of`, `initializer_of`, `is_constant`); only a struct member may use them. `align_of` and `offset_of` are ordinary names. Nor can `using`, `ifx` (which always starts an expression), or `then` and `else` (read as part of an `if`). These are the reserved words of the lexicon's conditional and statement classes, which the editor's rename also refuses. A backticked declaration may use them (`` `remove: int; `` in a struct, reached as `s.remove`).
- A statement needs `;` unless the previous token closed a brace body, a here-string or `{} #flags`.
- Here-strings keep every line ending of the body: `#string END\nabc\nEND` is `"abc\n"`.

Lookahead decisions:

- `(` starts a procedure header if the matching `)` is followed by `->`, `=>` or a header directive, or the interior is empty or starts like a parameter (`paren_starts_header`).
- `.{` is one token, so `T.{..}` is always a literal. A bare `{1, .A}` in expression position is a literal (`brace_is_struct_literal`) unless it has a `;`, starts with a statement keyword or declaration, or follows `=>`.
- `if x == {` is a switch: `peek_binary_op` refuses `==` before `{`.
- `a=, b := f()` is one `Decl` with `existing` set per name.
- `cast(T)` / `xx` reach is `parse_cast_value` ([casts](../../language/casts.md)).

## Deferred bodies and values

`parse_file_for_target` reads standard library files (those under the stdlib root, as `Compiler::library_platform` decides). It steps over two kinds of code without building a tree, keeps their token ranges, and parses each the first time something reads it, starting from the parser state the file's parse had there (nesting depth, static `#if` depth, target). The file's tokens and text stay alive while any of them is unparsed.

- Procedure bodies: at a body's `{` the parser steps to the matching `}`. `ProcLit::body()` parses it. The parser drives the lexer for these files (`LazyLexer`), so a body's tokens are not made at all: lexing pauses after each `{` the parser has not consumed, and `lexer::skip` finds the matching `}` by scanning bytes, reading strings, notes, here-strings and comments as the lexer does. The `}` token, and the `newline_before` of it, are the ones a full lex gives. A body that holds `#import`, one that does not end where the scan can tell, or one the parser has looked more than a few tokens into is lexed and stepped over by tokens instead. A body that contains `#import` is parsed with its file, because sema adds the imports in a body to the module when the file loads. `ProcLit::has_body()` and `body_span()` never parse.
- Constant values: for a file-level `name :: value;` the parser steps to the `;`, or for a `struct`, `union` or `enum` to the `}` of its body. The declaration, its name, notes and span are exact; `DeclValue::get()` parses the value. The value is parsed with its file when sema reads it as the file loads (one naming `#library`, `#system_library`, `#program_export` or `#import`, or a `using` declaration), and when its shape is not plain (a body of its own other than an aggregate's, several names or values, a here-string, a note or declaration flag before the `;`, or anything after an aggregate's `}` but the end of the declaration). `DeclValue::is_some()`, `span()` and `get_parsed()` never parse; sema code that runs for every declaration of a file uses `get_parsed()`. Under `dead_code_elimination = .NONE` the structs of every module are laid out, so `check_declared_structs` reads their values first.
- The lexer stops after each `::` it makes, as it does after a `{`, and the parser reads nothing past one before it knows the declaration (`decl_ahead`, `place_end` and `tagged_member_ahead` stop there). At the `::` of a plain declaration, `defer_value_in_text` asks the lexer to find the end of the value in the text (`lexer::skip::skip_value`): the same scan of strings, notes, here-strings and comments as a body's, counting brackets and braces, which finds what the token scan of `defer_value` finds. The value's tokens are never made. An aggregate's closing `}` is made, since a declaration that ends in a block needs no `;`. When the scan declines (a value `defer_value` would parse now, or text the lexer would report an error for), the tokens are made and `defer_value` decides as before.
- A lexical error inside a skipped body (an unknown escape, a number that is too large) is found when the body is first read, with the span a full lex gives. A body that does not end (an unclosed string, comment or brace) is not skipped, so the file fails to load with the lexer's error as before.
- A syntax error or lenient construct in a deferred body or value is found when it is first read. Sema reads bodies through `Compiler::proc_body`, and resolves a declaration only after `Compiler::parse_decl_value`; both report what the parse found as if it came from a whole-file parse. A syntax error in a body or value the program never uses is never reported. The standard library is tested to parse, and `parser::tests::deferred` checks that every stdlib file gives the same tree either way, so users never see the difference.
- User files, third-party modules, `#insert`ed text and the editor's parse (`parse_file_ide`) parse everything at once.
- Parse-ahead workers defer too. `ast::relocate` moves a deferred body or value to its real file id without parsing it.

## Editor recovery

`parse_file_ide` (`parser/ide.rs`) is for the editor only. It reads each statement of the top level with the strict parser, and a statement that fails is read again with recovery: the error is reported and the parse resumes at the next statement, so the rest of the file still becomes a tree. The editor's `Syntax` keeps these statements as the separately shared items of a `Tree` (`parser/items.rs`), so an edit reads only the ones it touches (see [Editor requests in constant time](../tools/lsp-edits.md)).

An ordinary `"` string missing its closing quote runs on to the next quote, possibly many lines down. When the statement holding such a string fails and the string crossed a line, recovery drops that statement and relexes the rest of the file once, from the next line, with `lexer::lex_ide_line_strings`: every ordinary string there ends at the end of its line. No string in that relexed text crosses a line, so a file is relexed at most once and recovery takes time linear in its length.

The trade-off: while a string is broken, a valid multiline `"…"` literal after it is reported as unterminated, until the broken string is fixed. Multiline literals before it, and every literal in a file without a broken string, keep their tokens. `#string` here-strings are unaffected. Builds never use this path.

## Changing the parser

- Expression directive: an arm in `parse_directive_expr` (`directive.rs`) and an `ExprKind` variant. Statement directive: `parse_directive_stmt`.
- Procedure flag: `apply_directive_flag` plus a `ProcFlags` field, or `OTHER_FLAGS`. Declaration flag: `DECL_FLAGS` in `decl.rs`.
- Add tests in `parser/tests.rs`. A form that holds sub-expressions also goes in `ast/walk.rs` (`children`), the walker jailint and the language server share.
- A new declaration form needs a case in `decl_class` (`parser/ide_facts.rs`) for [editor facts](language-server.md).

Node sizes are a memory budget, because the language server keeps every tree alive: `Expr` 56 bytes, `Stmt` 88, `Decl` 176, `Arg` 88 (`node_sizes_stay_small`). Box rare or large (over about 32 bytes) fields; don't raise the bounds. Boxed statement payloads are read as `StmtKind::While(w)` then `w.cond`. `Decl` keeps rare fields in `DeclRare`; use its accessors and `rare_mut()` / `trim_rare()`.

Gotchas:

- `continues_after_block` stops `(`, `[`, `*`, `-`, `+`, `<<` and `.` at the start of a line after `}` from continuing the previous expression.
- `AstId::fresh()` numbers are unique across threads but follow thread timing.

Corpus runs: `JAIC_CORPUS_ROOT=/path JAIC_CORPUS_STAGE=lex|parse cargo test -p jaic --test integration corpus:: -- --ignored --nocapture`.
