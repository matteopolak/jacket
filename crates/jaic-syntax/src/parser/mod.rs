//! Recursive-descent parser producing `ast`.
//!
//! The parser works on the token vector from `lexer::lex`. Keywords are plain
//! identifiers, so every keyword check is made in a syntactic position where a
//! keyword is expected (`if`, `for`, `cast`, ...). Types are parsed as ordinary
//! expressions. Strict parsing stops at the first error. Separate IDE entry points
//! recover independent statements without changing CLI acceptance.
//!
//! Layout:
//! - `expr`      precedence climbing, unary/postfix operators, primaries
//! - `directive` `#directive` expressions (`#run`, `#code`, `#type`, ...)
//! - `asm`       `#asm` blocks (instructions, operands, register declarations)
//! - `procedure` procedure headers, parameters, return lists, lambdas
//! - `aggregate` struct/union/enum literals
//! - `stmt`      statements and control flow
//! - `decl`      declarations (names, types, values, `using` / `#as` modifiers, flags)
//! - `directive_stmt` statement-level directives (`#import`, `#load`, `#if`, `#run`, ...)
//!
//! The recursive-descent parser in `crates/jaic-syntax/src/parser/` turns tokens from `lexer::lex` into an `ast::File`. It stops at the first error; there is no recovery. (The editor has a recovering variant, `parse_file_ide`.)
//!
//! ## Parsing rules
//!
//! - Keywords are plain identifiers, recognised only where expected (`kw()`, `at_kw("if")`). Directives arrive as `Tok::Directive(name)`.
//! - Types are ordinary expressions: `*T` is `Unary(Star)`, `[N] T` is `ArrayType`, a bodiless procedure header is `ProcType`.
//! - Expressions use precedence climbing (`expr.rs`) over `binary_op` (operators), then prefix operators and `cast`/`xx`, then a postfix loop (`.member`, `.*`, `[i]`, `(args)`, `.{..}`, `.[..]`).
//! - Parentheses aren't nodes. `(a + b)` parses to the inner expression with `Expr::parens` set. `Expr::span` leaves the parentheses out; `Expr::extent()` takes them in. Anything about how code was written (jailint, refactors) reads these, never source text. So `*Block.[a, b]` is an array of `*Block` while `*(Block.[a, b])` is an address-of.
//! - Files, struct bodies and blocks share one statement grammar (`stmt.rs`). Declarations (`decl.rs`) are found by lookahead: `name {, name} :`, `::` or `:=`.
//! - `null`, `true` and `false` always parse as literals, so variables with those names are rejected. Struct members may use them. The words that only start statements (`if`, `case`, `for`, `while`, `break`, `continue`, `remove`, `return`, `defer`, `push_context`) can't name a variable, parameter or member either: ``error: `case` is a keyword and cannot be declared``. Nor can the other reserved words that read as syntax or intrinsics (`struct`, `union`, `enum`, `cast`, `xx`, `inline`, `no_inline`, `operator`, `context`, `size_of`, `type_of`, `type_info`, `code_of`, `initializer_of`, `is_constant`); only a struct member may use them. `align_of` and `offset_of` are ordinary names. Nor can `using`, `ifx` (which always starts an expression), or `then` and `else` (read as part of an `if`). These are the reserved words of the lexicon's conditional and statement classes, which the editor's rename also refuses. A backticked declaration may use them (`` `remove: int; `` in a struct, reached as `s.remove`).
//! - A statement needs `;` unless the previous token closed a brace body, a here-string or `{} #flags`.
//! - Here-strings keep every line ending of the body: `#string END\nabc\nEND` is `"abc\n"`.
//!
//! Lookahead decisions:
//!
//! - `(` starts a procedure header if the matching `)` is followed by `->`, `=>` or a header directive, or the interior is empty or starts like a parameter (`paren_starts_header`).
//! - `.{` is one token, so `T.{..}` is always a literal. A bare `{1, .A}` in expression position is a literal (`brace_is_struct_literal`) unless it has a `;`, starts with a statement keyword or declaration, or follows `=>`.
//! - `if x == {` is a switch: `peek_binary_op` refuses `==` before `{`.
//! - `a=, b := f()` is one `Decl` with `existing` set per name.
//! - `cast(T)` / `xx` reach is `parse_cast_value`.
//!
//! ## Deferred bodies and values
//!
//! `parse_file_for_target` reads standard library files (those under the stdlib root, as `Compiler::library_platform` decides). It steps over three kinds of code without building a tree, keeps their token ranges, and parses each the first time something reads it, starting from the parser state the file's parse had there (nesting depth, static `#if` depth, target). The file's tokens and text stay alive while any of them is unparsed.
//!
//! - Procedure bodies: at a body's `{` the parser steps to the matching `}`. `ProcLit::body()` parses it. The parser drives the lexer for these files (`LazyLexer`), so a body's tokens are not made at all: lexing pauses after each `{` the parser has not consumed, and `lexer::skip` finds the matching `}` by scanning bytes, reading strings, notes, here-strings and comments as the lexer does. The `}` token, and the `newline_before` of it, are the ones a full lex gives. A body that holds `#import`, one that does not end where the scan can tell, or one the parser has looked more than a few tokens into is lexed and stepped over by tokens instead. A body that contains `#import` is parsed with its file, because sema adds the imports in a body to the module when the file loads. `ProcLit::has_body()` and `body_span()` never parse.
//! - Constant values: for a file-level `name :: value;` the parser steps to the `;`, or for a `struct`, `union` or `enum` to the `}` of its body. The declaration, its name, notes and span are exact; `DeclValue::get()` parses the value. The value is parsed with its file when sema reads it as the file loads (one naming `#library`, `#system_library`, `#program_export` or `#import`, or a `using` declaration), and when its shape is not plain (a body of its own other than an aggregate's, several names or values, a here-string, a note or declaration flag before the `;`, or anything after an aggregate's `}` but the end of the declaration). `DeclValue::is_some()`, `span()` and `get_parsed()` never parse; sema code that runs for every declaration of a file uses `get_parsed()`. A statement made from a stub (`stub.rs`) defers the enum of a `using` declaration too: `DeclValue::enum_member_names()` gives the names it was made with. Under `dead_code_elimination = .NONE` the structs of every module are laid out, so `check_declared_structs` reads their values first.
//! - Initial values of variables: for a file-level `name := value;`, `name: T = value;` or `name: T : value;` the parser looks at the tokens there are and finds the `;` in the text (`Parser::defer_initializer`). `DeclValue::get()` parses the value. It is parsed with its file in the cases a constant's is.
//! - Layout checks: `#assert(size_of(T) == 8);`, and the same with `align_of(T)`, `offset_of(T, "a")` or `offset_of(T.a)`, written on one line with a decimal number. Only text that parses is accepted (`lexer::skip::layout_check`), so a mistake in one is reported when its file loads. `AssertCond` makes the condition's tree from the text when it is read (`DeferredValue::layout_condition`), without tokens, and `AssertCond::measured_type()` names the type without parsing.
//! - A plain `NAME :: value;`, a procedure `name :: (..) -> .. { .. }` and a layout check at file level are found by the lexer (`lexer/statement.rs`), which makes the whole statement, `;` included, one token (`Tok::Constant`, `Tok::LayoutCheck`). `parse_file_for_target` and `parse_decl_range` (with a target) turn this on. A procedure's header is parsed when something reads it, and its body is still left for later then (`DeclValue::is_procedure` tells an overload set what it is without a parse). A procedure with a note, or with a directive of `value_rules` in it, is parsed with its file. A name a declaration may not take, and a value the scan declines, are left to the tokens. A scan that looks at the token after a declaration can meet one of these.
//! - The lexer stops after each `::` it makes, as it does after a `{`, and the parser reads nothing past one before it knows the declaration (`decl_ahead`, `place_end` and `tagged_member_ahead` stop there). At the `::` of a plain declaration, `defer_value_in_text` asks the lexer to find the end of the value in the text (`lexer::skip::skip_value`): the same scan of strings, notes, here-strings and comments as a body's, counting brackets and braces, which finds what the token scan of `defer_value` finds. The value's tokens are never made. An aggregate's closing `}` is made, since a declaration that ends in a block needs no `;`. When the scan declines (a value `defer_value` would parse now, or text the lexer would report an error for), the tokens are made and `defer_value` decides as before.
//! - A lexical error inside a skipped body (an unknown escape, a number that is too large) is found when the body is first read, with the span a full lex gives. A body that does not end (an unclosed string, comment or brace) is not skipped, so the file fails to load with the lexer's error as before.
//! - A syntax error or lenient construct in a deferred body or value is found when it is first read. Sema reads bodies through `Compiler::proc_body`, and resolves a declaration only after `Compiler::parse_decl_value`; both report what the parse found as if it came from a whole-file parse. A syntax error in a body or value the program never uses is never reported. The standard library is tested to parse, and `parser::tests::deferred` checks that every stdlib file gives the same tree either way, so users never see the difference.
//! - User files, third-party modules, `#insert`ed text and the editor's parse (`parse_file_ide`) parse everything at once.
//! - Parse-ahead workers defer too. `ast::relocate` moves a deferred body or value to its real file id without parsing it.
//!
//! ## Editor recovery
//!
//! `parse_file_ide` (`parser/ide.rs`) is for the editor only. It reads each statement of the top level with the strict parser, and a statement that fails is read again with recovery: the error is reported and the parse resumes at the next statement, so the rest of the file still becomes a tree. The editor's `Syntax` keeps these statements as the separately shared items of a `Tree` (`parser/items.rs`), so an edit reads only the ones it touches.
//!
//! An ordinary `"` string missing its closing quote runs on to the next quote, possibly many lines down. When the statement holding such a string fails and the string crossed a line, recovery drops that statement and relexes the rest of the file once, from the next line, with `lexer::lex_ide_line_strings`: every ordinary string there ends at the end of its line. No string in that relexed text crosses a line, so a file is relexed at most once and recovery takes time linear in its length.
//!
//! The trade-off: while a string is broken, a valid multiline `"…"` literal after it is reported as unterminated, until the broken string is fixed. Multiline literals before it, and every literal in a file without a broken string, keep their tokens. `#string` here-strings are unaffected. Builds never use this path.
//!
//! ## Changing the parser
//!
//! - Expression directive: an arm in `parse_directive_expr` (`directive.rs`) and an `ExprKind` variant. Statement directive: `parse_directive_stmt`.
//! - Procedure flag: a `ProcFlag` variant in `procedure.rs` plus a `ProcFlags` field, or kept by name in `ProcFlags::other` (`ProcFlag::kept_by_name`). Declaration flag: `DECL_FLAGS` in `decl.rs`.
//! - Add tests in `parser/tests.rs`. A form that holds sub-expressions also goes in `ast/walk.rs` (`children`), the walker jailint and the language server share.
//! - A new declaration form needs a case in `decl_class` (`parser/ide_facts.rs`) for editor facts.
//!
//! Node sizes are a memory budget, because the language server keeps every tree alive: `Expr` 56 bytes, `Stmt` 88, `Decl` 176, `Arg` 88 (`node_sizes_stay_small`). Box rare or large (over about 32 bytes) fields; don't raise the bounds. Boxed statement payloads are read as `StmtKind::While(w)` then `w.cond`. `Decl` keeps rare fields in `DeclRare`; use its accessors and `rare_mut()` / `trim_rare()`.
//!
//! Gotchas:
//!
//! - `continues_after_block` stops `(`, `[`, `*`, `-`, `+`, `<<` and `.` at the start of a line after `}` from continuing the previous expression.
//! - `AstId::fresh()` numbers are unique across threads but follow thread timing.
//!
//! Corpus runs: `JAIC_CORPUS_ROOT=/path JAIC_CORPUS_STAGE=lex|parse cargo test -p jaic --test integration corpus:: -- --ignored --nocapture`.
mod aggregate;
mod asm;
pub mod asm_ide;
mod confined;
mod decl;
mod deferred;
mod directive;
mod directive_stmt;
mod expr;
mod ide;
pub mod ide_facts;
mod items;
#[cfg(test)]
mod items_tests;
mod lists;
mod pointer_hint;
mod procedure;
mod scratch;
mod stmt;
mod stub;
mod syntax;
#[cfg(test)]
mod tests;
mod type_first;

pub use confined::{Confined, parse_confined};
pub(crate) use deferred::{DeferredBody, DeferredValue};
pub use directive_stmt::GENERIC_DIRECTIVES;
pub use ide::{
    IdeParse, ParseReuse, SharedParse, SharedParseReuse, parse_file_ide, parse_shared,
    parse_tokens_ide,
};
pub use ide::{parse_block_callees_ide, parse_callees_ide};
pub use items::{Frame, ITEM_FILE, Item, Tree, items_read};
pub use stmt::check_bits;
pub use stub::{
    StubForeign, StubKind, StubName, StubShape, StubSource, StubValue, stub_shape, stub_stmt,
};
pub use syntax::{Basis, Parsed, Syntax};

use crate::ast::{File, Ident, Note, Stmt};
use crate::diagnostics::Diagnostic;
use crate::diagnostics::{Code, Data};
pub use crate::lexer::PlatformTarget;
pub(crate) use crate::lexer::Splice;
use crate::lexer::{Literals, P, Tok, Token, TokenList, lex};
use crate::source::{Applicability, FileId, Span, Suggestion};

/// How many tokens past `pos` the parser reads without asking for them (`tok_at`, `at_n`): a
/// parse that lexes as it goes keeps this many made.
const LOOKAHEAD: usize = 16;

/// How many tokens from the position a read may reach without saying so: the ones the parser
/// looks at beside the current one (`tok_at(1)`, `at_n(2, ..)`, `kw_at(3)`). A scan that goes further calls
/// `Parser::ensure` or `Parser::mark_read` first.
const NEAR_READS: usize = 4;

pub(crate) type PResult<T> = Result<T, Diagnostic>;

/// Deepest nesting of expressions and statements the parser accepts. The parser and everything
/// after it recurse on the tree, so without a bound a file of a few kilobytes of `(` or `{`
/// overflows the stack. Real code stays far below this.
pub const MAX_NESTING: usize = 1000;

/// Parses one source file.
pub fn parse_file(file: FileId, text: &str) -> Result<File, Diagnostic> {
    let tokens = lex(file, text)?;
    let mut parser = Parser::new(text, tokens);
    let stmts = parser.parse_file_stmts()?;

    Ok(File {
        file,
        stmts,
        lenient: parser.lenient,
    })
}

/// `parse_file` for text a program produced at compile time (an `#insert`ed string), which can
/// be of any size. `stop` is asked once every [`STOP_POLL_TOKENS`](crate::lexer::STOP_POLL_TOKENS)
/// tokens while lexing and once every [`STOP_POLL_STATEMENTS`] statements, at any depth, while
/// parsing, and a `true` ends the work early: the result is `None`.
pub fn parse_file_stoppable(
    file: FileId,
    text: &str,
    stop: &mut dyn FnMut() -> bool,
) -> Option<Result<File, Diagnostic>> {
    let tokens = match crate::lexer::lex_stoppable(file, text, &mut *stop) {
        Ok(Some(tokens)) => tokens,
        Ok(None) => return None,
        Err(error) => return Some(Err(error)),
    };
    let mut parser = Parser::new(text, tokens);

    parser.stop = Some(stop);
    let stmts = parser.parse_file_stmts();

    if parser.stopped {
        return None;
    }

    Some(stmts.map(|stmts| File {
        file,
        stmts,
        lenient: parser.lenient,
    }))
}

/// How many statements `parse_file_stoppable` parses between two questions to `stop`.
pub const STOP_POLL_STATEMENTS: u32 = 256;

/// Whether two statements are the same but for the file they were read from and the numbers
/// given to their nodes in the order they were made: what a statement read again from its range
/// must equal. A body or value the parser stepped over is read to be compared.
pub fn same_shape(a: &Stmt, b: &Stmt) -> bool {
    structeq::StructEq::struct_eq(
        a,
        b,
        &Compare {
            read_deferred: true,
        },
    )
}

/// How statements are compared (`structeq::StructEq`'s context).
#[derive(Clone, Copy, Debug)]
pub struct Compare {
    /// Whether a body or value the parser stepped over is read to be compared. When it is not,
    /// it stands for where it is and the state it is read in, which is all a parse of it
    /// depends on.
    pub read_deferred: bool,
}

/// [`same_shape`], where a body or value the parser stepped over stands for the text it is read
/// from and the parser state it is read in (a parse is a function of both), without being read.
/// Two statements of one parse mode are equal by their ranges when they are equal by their shape.
pub fn same_ranges(a: &Stmt, b: &Stmt) -> bool {
    structeq::StructEq::struct_eq(
        a,
        b,
        &Compare {
            read_deferred: false,
        },
    )
}

/// Parses the one top-level statement in `text[range]`, the way [`parse_file_for_target`] (for a
/// `target`) or [`parse_file`] (for none) parses it as part of the whole file: spans are offsets into `text`
/// and name `file`, and with a `target` a procedure body stays unlexed until asked for. It is how a declaration
/// a compiled unit remembers by its byte range is read again into another compilation's file.
/// The range must hold exactly that statement, with the `;` that ends it, and no file-level `#if` around it.
///
/// ```
/// use jaic_syntax::parser::{PlatformTarget, parse_decl_range};
/// use jaic_syntax::source::FileId;
///
/// let target = PlatformTarget {
///     os: "LINUX",
///     cpu: "X64",
///     architecture: "X64",
/// };
/// let text = "a :: 1;\nf :: () { g(); }\n".into();
/// let stmt = parse_decl_range(FileId(3), &text, 8..25, Some(target)).unwrap();
///
/// assert_eq!(stmt.span.file, FileId(3));
/// ```
pub fn parse_decl_range(
    file: FileId,
    text: &std::sync::Arc<str>,
    range: std::ops::Range<usize>,
    target: Option<PlatformTarget>,
) -> Result<Stmt, Diagnostic> {
    parse_decl_range_in(file, text, range, target, 0)
}

/// `parse_decl_range` for a statement inside `nested` platform `#if` branches at file level,
/// which the parse of the whole file would have been inside.
pub fn parse_decl_range_in(
    file: FileId,
    text: &std::sync::Arc<str>,
    range: std::ops::Range<usize>,
    target: Option<PlatformTarget>,
    nested: u16,
) -> Result<Stmt, Diagnostic> {
    let slice = &text[..range.end];

    let Some(target) = target else {
        let tokens = crate::lexer::lex_within(file, slice, range.clone(), true, Vec::new())?;
        let mut parser = Parser::new(slice, tokens);
        let parsed = parser.parse_stmt_recovering(None)?;

        return match parsed {
            Some(stmt) if parser.at_eof() => Ok(stmt),
            _ => Err(not_one_statement(file, &range)),
        };
    };
    let mut parser = Parser::with_tokens(
        slice,
        crate::lexer::LazyLexer::buffer(&slice[range.clone()]),
        Literals::default(),
    );

    parser.platform = Some(target);
    parser.depth += usize::from(nested);
    parser.static_if_depth += usize::from(nested);
    parser.file_level_depth += usize::from(nested);

    let mut feed = crate::lexer::LazyLexer::within(file, slice, range.clone(), target);

    feed.read_whole_statements(deferred::value_rules());
    parser.feed = Some(Box::new(feed));
    parser.fill_ahead();
    parser.deferred = Some(std::sync::Arc::new(deferred::BodySource::new(
        text.clone(),
        file,
        Some(target),
    )));

    let parsed = parser.parse_stmt_recovering(None);

    if let Some(error) = parser.finish_lexing() {
        return Err(error);
    }

    match parsed? {
        Some(stmt) if parser.at_eof() => Ok(stmt),
        _ => Err(not_one_statement(file, &range)),
    }
}

/// The statements written in `text[range]`, in order, each with its `;`, for the editor to read
/// a run of pasted declarations at once. An error when the range holds text that is not whole
/// statements.
pub fn parse_stmts_range(
    file: FileId,
    text: &std::sync::Arc<str>,
    range: std::ops::Range<usize>,
) -> Result<Vec<Stmt>, Diagnostic> {
    parse_stmts_range_noting(file, text, range).map(|(stmts, _)| stmts)
}

/// [`parse_stmts_range`], and the constructs the statements write that are read leniently (as
/// the parse of the whole file would note them).
pub fn parse_stmts_range_noting(
    file: FileId,
    text: &std::sync::Arc<str>,
    range: std::ops::Range<usize>,
) -> Result<(Vec<Stmt>, Vec<crate::ast::ParsedLeniency>), Diagnostic> {
    let slice = &text[..range.end];
    let tokens = crate::lexer::lex_within(file, slice, range, true, Vec::new())?;
    let mut parser = Parser::new(slice, tokens);
    let stmts = parser.list(|p| {
        while !p.at_eof() {
            match p.parse_stmt_recovering(None)? {
                Some(stmt) if matches!(stmt.kind, crate::ast::StmtKind::Empty) => {}
                Some(stmt) => p.item(stmt),
                None => break,
            }
        }

        Ok(())
    })?;

    Ok((stmts, std::mem::take(&mut parser.lenient)))
}

fn not_one_statement(file: FileId, range: &std::ops::Range<usize>) -> Diagnostic {
    Diagnostic::new(
        Code::ParseExpectedToken,
        Span::new(file, range.start, range.end),
        "the range does not hold exactly one statement".to_string(),
    )
}

/// `parse_file`, for a library file whose dead file-level `#if` branches need be neither
/// lexed nor parsed (see [`PlatformTarget`]), and whose procedure bodies are parsed on first
/// use ([`ast::ProcLit::body`](crate::ast::ProcLit::body)).
/// Everything a branch could declare is absent from the tree, and a body nothing asks for is
/// never parsed, so a syntax error in either goes unreported: use it only for files the project
/// ships and tests on every platform.
///
/// ```
/// use jaic_syntax::parser::{PlatformTarget, parse_file_for_target};
/// use jaic_syntax::source::FileId;
///
/// let target = PlatformTarget { os: "LINUX", cpu: "X64", architecture: "X64" };
/// let file = parse_file_for_target(FileId(0), &"f :: () { g(); }".into(), target).unwrap();
/// # let jaic_syntax::ast::StmtKind::Decl(decl) = &file.stmts[0].kind else { unreachable!() };
/// # let Some(jaic_syntax::ast::ExprKind::Proc(lit)) = decl.value.get().map(|v| &v.kind) else { unreachable!() };
///
/// assert!(lit.body_pending());
/// assert_eq!(lit.body().unwrap().stmts.len(), 1);
/// ```
pub fn parse_file_for_target(
    file: FileId,
    text: &std::sync::Arc<str>,
    target: PlatformTarget,
) -> Result<File, Diagnostic> {
    parse_library_file(file, text, target, true)
}

/// `parse_file_for_target`, with bodies parsed at once unless `defer`.
fn parse_library_file(
    file: FileId,
    text: &std::sync::Arc<str>,
    target: PlatformTarget,
    defer: bool,
) -> Result<File, Diagnostic> {
    if !defer {
        let tokens = crate::lexer::lex_for_target(file, text, target)?;
        let mut parser = Parser::new(text, tokens);

        parser.platform = Some(target);
        let stmts = parser.parse_file_stmts()?;

        return Ok(File {
            file,
            stmts,
            lenient: parser.lenient,
        });
    }

    let mut parser = Parser::lazy(text, file, target);

    let parsed = parser.parse_file_stmts();

    // A file with a lexical error is reported for that, as when all of it is lexed first.
    if let Some(error) = parser.finish_lexing() {
        return Err(error);
    }

    Ok(File {
        file,
        stmts: parsed?,
        lenient: parser.lenient,
    })
}

/// Parses `text` from its tokens (`lexer::lex` of the same text and `file`), handing the
/// tokens back so a caller that also needs them does not lex twice.
pub fn parse_tokens(
    file: FileId,
    text: &str,
    tokens: TokenList,
) -> (Result<File, Diagnostic>, TokenList) {
    let mut parser = Parser::new(text, tokens);
    let parsed = parser.parse_file_stmts().map(|stmts| File {
        file,
        stmts,
        lenient: std::mem::take(&mut parser.lenient),
    });

    (parsed, TokenList::from_parts(parser.toks, parser.lits))
}

/// Parses `tokens` (the lexing of `text`, whose spans may have been moved) as one expression
/// that fills them all.
pub fn parse_expression(text: &str, tokens: TokenList) -> Result<crate::ast::Expr, Diagnostic> {
    let mut parser = Parser::new(text, tokens);
    let expr = parser.parse_expr()?;

    if !parser.at_eof() {
        return Err(parser.expected("the end of the expression", ""));
    }

    Ok(expr)
}

/// Parses `tokens` (the lexing of `text`) as one braced block that fills them all: the new
/// body of a procedure whose declaration is not parsed again. Also returns the constructs read
/// leniently (`File::lenient`), which a whole file's parse would have kept.
pub fn parse_block(
    text: &str,
    tokens: TokenList,
) -> Result<(crate::ast::Block, Vec<crate::ast::ParsedLeniency>), Diagnostic> {
    let mut parser = Parser::new(text, tokens);
    let block = parser.parse_block()?;

    if !parser.at_eof() {
        return Err(parser.expected("the end of the body", ""));
    }

    Ok((block, parser.lenient))
}

pub(crate) struct Parser<'a> {
    src: &'a str,
    /// The tokens so far. All of them, ending with an end marker, unless `feed` makes them as
    /// the parse comes to need them.
    toks: Vec<Token>,
    /// The values of the literal tokens of `toks`.
    lits: Literals,
    /// A library file's lexer, when this parse drives one (`parse_file_for_target`): `toks`
    /// holds at least `LOOKAHEAD` tokens past `pos`, and a body the parse defers is stepped
    /// over in the text instead of lexed.
    feed: Option<Box<crate::lexer::LazyLexer<'a>>>,
    /// The `)` closing each `(` of `toks` (`u32::MAX` for none), built when a match is far away
    /// (`matching_paren`); reset whenever `toks` changes.
    paren_closes: std::cell::OnceCell<Vec<u32>>,
    pos: usize,
    /// True inside argument and parameter lists, where a comma separates items
    /// instead of continuing a multi-value return list.
    in_list: bool,
    /// True while parsing a return type: a procedure type there (`-> (int, int) -> bool`) is not
    /// a literal, whatever follows it, because the `{` that follows belongs to the procedure
    /// being declared.
    in_return_type: bool,
    /// True while parsing an `#asm` `?T` size: it ends at whitespace, so `mov?T [p], v` keeps `[p]`
    /// as the operand instead of indexing `T`.
    in_asm_size: bool,
    /// The token where an array size starts: a `[` there is a nested array type, never a literal.
    array_size_at: usize,
    /// Operator text (`+`, `[]`, ...) for the procedure header parsed next.
    pending_operator: Option<std::sync::Arc<str>>,
    /// Token index just past a brace-terminated construct that ended with trailing flags
    /// (`struct {..} #no_padding`); such a statement needs no `;`.
    block_end: usize,
    /// Where an unclosed block recovered at a token index ended (the next token's start, past
    /// trailing comments): a node that ends there covers its block (`prev_span`).
    unclosed_end: Option<(usize, u32)>,
    /// Notes parsed in the middle of a construct, attached when it completes.
    pending_notes: Vec<Note>,
    /// The lists being collected.
    lists: lists::Stacks,
    /// Declarations an expression needs before its statement (`(#import "M").f()`), moved in
    /// front of that statement by the enclosing statement list.
    hoisted: Vec<Stmt>,
    /// True while parsing the statement of a `#code` literal: a closing `)`, `]` or `,` of the
    /// enclosing expression ends it like a `;` would.
    in_code_stmt: bool,
    /// Whether the condition of the `#assert` just parsed contained a braced body.
    assert_cond_has_body: bool,
    /// True while parsing the braces of a `#code` block written inside an argument list, up to a
    /// procedure body: a comma there ends an argument.
    code_in_args: bool,
    /// True directly in a struct or union body: a member may be named `null`, `true` or `false`
    /// (it is reached as `x.null`), unlike a variable, constant or parameter.
    in_aggregate_body: bool,
    /// Expressions and statements currently open (see `MAX_NESTING`).
    depth: usize,
    /// Set only by the editor entry points. Strict parsing never resynchronizes.
    recovery: Option<Vec<Diagnostic>>,
    /// The `{` (by start) known to be closed by a `}` of the tokens.
    ide_closed_braces: crate::fxhash::HashSet<u32>,
    /// The `{` known to have no `}`; a brace in neither set is matched when asked about
    /// (`ide_brace_closed`) unless `ide_braces_indexed`.
    ide_unclosed_braces: crate::fxhash::HashSet<u32>,
    /// Every brace of the tokens is in one of the two sets.
    ide_braces_indexed: bool,
    /// One past the furthest token a scan read, beyond the ones next to the position
    /// (`mark_read`).
    reads: std::cell::Cell<usize>,
    /// The parse reads items (`Parser::begin_item`) and says what it read (`reads_to`).
    reading_items: bool,
    /// Only an IDE query sets this: the `(` of each call whose real callee to capture before
    /// argument parsing fails.
    ide_call_opens: crate::fxhash::HashSet<u32>,
    /// The callee captured for each of `ide_call_opens`, by the `(`.
    ide_call_callees: crate::fxhash::HashMap<u32, crate::ast::Expr>,
    /// Where each editor rescan of a multiline literal began (`recover_multiline_token`).
    ide_rescans: Vec<u32>,
    /// Set by `parse_file_for_target`.
    platform: Option<PlatformTarget>,
    /// Where procedure bodies are kept to be parsed on first use, when this parse defers them
    /// (`parse_file_for_target`).
    deferred: Option<std::sync::Arc<deferred::BodySource>>,
    /// The `depth` at which a statement is still at file level: `#if` branches at file level
    /// are file level too, anything else (a block, a struct body) is not, since a name such as
    /// `OS` may be declared there.
    file_level_depth: usize,
    /// How many static `#if` branches enclose the statement being parsed.
    static_if_depth: usize,
    /// Constructs the parser reads although `jaic` rejects them.
    lenient: Vec<crate::ast::ParsedLeniency>,
    /// Asked every `STOP_POLL_STATEMENTS` statements (`parse_file_stoppable`).
    stop: Option<&'a mut dyn FnMut() -> bool>,
    /// Statements left until `stop` is asked.
    stop_countdown: u32,
    /// `stop` said yes: the parser is at the end of its tokens and what it built is discarded.
    stopped: bool,
}

impl<'a> Parser<'a> {
    pub(crate) fn new(src: &'a str, tokens: TokenList) -> Self {
        let (toks, lits) = tokens.into_parts();

        debug_assert!(matches!(toks.last().map(|t| &t.tok), Some(Tok::Eof)));
        Self::with_tokens(src, toks, lits)
    }

    /// A parser that lexes `src` as it goes, for a library file read for `target`.
    /// It leaves for later what a parse for a target does, and reads plain statements whole.
    fn lazy(src: &'a std::sync::Arc<str>, file: FileId, target: PlatformTarget) -> Self {
        let mut feed = crate::lexer::LazyLexer::new(file, src, target);
        let mut parser = Self::with_tokens(
            src,
            crate::lexer::LazyLexer::buffer(src),
            Literals::default(),
        );

        parser.platform = Some(target);
        parser.deferred = Some(std::sync::Arc::new(deferred::BodySource::new(
            src.clone(),
            file,
            Some(target),
        )));
        feed.read_whole_statements(deferred::value_rules());
        parser.feed = Some(Box::new(feed));
        parser.fill_ahead();
        parser
    }

    fn with_tokens(src: &'a str, toks: Vec<Token>, lits: Literals) -> Self {
        Self {
            src,
            toks,
            lits,
            feed: None,
            paren_closes: std::cell::OnceCell::new(),
            pos: 0,
            in_list: false,
            in_return_type: false,
            in_asm_size: false,
            array_size_at: usize::MAX,
            pending_operator: None,
            block_end: usize::MAX,
            unclosed_end: None,
            pending_notes: Vec::new(),
            lists: lists::Stacks::default(),
            hoisted: Vec::new(),
            in_code_stmt: false,
            assert_cond_has_body: false,
            code_in_args: false,
            in_aggregate_body: false,
            depth: 0,
            recovery: None,
            ide_closed_braces: crate::fxhash::HashSet::default(),
            ide_unclosed_braces: crate::fxhash::HashSet::default(),
            ide_braces_indexed: false,
            reads: std::cell::Cell::new(0),
            reading_items: false,
            ide_call_opens: crate::fxhash::HashSet::default(),
            ide_call_callees: crate::fxhash::HashMap::default(),
            ide_rescans: Vec::new(),
            platform: None,
            deferred: None,
            file_level_depth: 1,
            static_if_depth: 0,
            lenient: Vec::new(),
            stop: None,
            stop_countdown: STOP_POLL_STATEMENTS,
            stopped: false,
        }
    }

    /// Called per statement: asks `stop` now and then and, when it says yes, moves to the end of
    /// the tokens so every enclosing loop ends. Without a `stop` it is one branch.
    #[inline]
    fn poll_stop(&mut self) {
        let Some(stop) = self.stop.as_mut() else {
            return;
        };

        self.stop_countdown -= 1;

        if self.stop_countdown == 0 {
            self.stop_countdown = STOP_POLL_STATEMENTS;

            if stop() {
                self.stopped = true;
                self.pos = self.toks.len() - 1;
            }
        }
    }

    /// Note that the code at `span` is a `kind` that `jaic` rejects.
    fn note_lenient(&mut self, kind: crate::diagnostics::Code, span: Span) {
        let found = crate::ast::ParsedLeniency {
            kind,
            span,
        };

        // A speculative parse may read the same text twice.
        if !self.lenient.contains(&found) {
            self.lenient.push(found);
        }
    }

    /// Note a form that has a replacement. Only files the program supplies are noted: the
    /// standard library's are parsed for a target and are not warned about.
    fn note_deprecated(&mut self, code: Code, span: Span) {
        if self.platform.is_none() {
            self.note_lenient(code, span);
        }
    }

    /// Run `f` one nesting level deeper, failing past `MAX_NESTING`.
    fn nested<T>(&mut self, f: impl FnOnce(&mut Self) -> PResult<T>) -> PResult<T> {
        self.deepen()?;

        let result = f(self);

        self.depth -= 1;
        result
    }

    /// One nesting level deeper, failing past `MAX_NESTING`. The caller restores `depth`.
    fn deepen(&mut self) -> PResult<()> {
        if self.depth >= MAX_NESTING {
            return Err(self.error(
                Code::NestingLimit,
                format!("code is nested too deeply (more than {MAX_NESTING} levels)"),
            ));
        }

        self.depth += 1;
        Ok(())
    }

    fn parse_file_stmts(&mut self) -> PResult<Vec<Stmt>> {
        self.list(|p| {
            while !p.at_eof() {
                p.poll_stop();

                if p.stopped {
                    break;
                }

                p.parse_block_stmt(None)?;
            }

            Ok(())
        })
    }

    /// Add the statement here, and the declarations it needs before it, to the statements
    /// being collected. `open` is the brace of the block it is in.
    fn parse_block_stmt(&mut self, open: Option<Span>) -> PResult<()> {
        let hoisted = self.hoisted.len();

        if let Some(stmt) = self.parse_stmt_recovering(open)? {
            if self.hoisted.len() > hoisted {
                <Stmt as lists::Listed>::stack(&mut self.lists)
                    .extend(self.hoisted.drain(hoisted..));
            }

            self.item(stmt);
        }

        Ok(())
    }

    // -- token access -----------------------------------------------------

    /// Makes the tokens through `pos + LOOKAHEAD` when this parse lexes as it goes, stopping
    /// after a `{` or `::` that has not been passed: whether to step over the body or value after
    /// it is for `defer_body` and `defer_value_in_text` to say, and a token read past it has to
    /// ask (`reach`).
    #[inline]
    fn fill_ahead(&mut self) {
        let Some(feed) = self.feed.as_mut() else {
            return;
        };

        if self
            .toks
            .last()
            .is_some_and(|t| matches!(t.tok, Tok::Punct(P::LBrace | P::ColonColon)))
            && !feed.done()
        {
            return;
        }

        feed.fill(
            &mut self.toks,
            &mut self.lits,
            self.pos + LOOKAHEAD + 1,
            true,
        );
    }

    /// Makes the tokens through offset `n` from `pos`, for a scan about to read them.
    fn ensure(&mut self, n: usize) {
        self.mark_read(self.pos + n);
        self.reach(self.pos + n);
    }

    /// Makes the tokens through `index` when this parse lexes as it goes. Whether there is one:
    /// the text may end first.
    fn reach(&mut self, index: usize) -> bool {
        if index >= self.toks.len()
            && let Some(feed) = self.feed.as_mut()
        {
            feed.fill(&mut self.toks, &mut self.lits, index + 1, false);
        }

        index < self.toks.len()
    }

    /// Lexes what is left of the text and returns the lexical error in it, if any.
    fn finish_lexing(&mut self) -> Option<Diagnostic> {
        let feed = self.feed.as_mut()?;

        while !feed.done() {
            let want = self.toks.len() + 1;

            feed.fill(&mut self.toks, &mut self.lits, want, false);
        }

        feed.take_error()
    }

    fn tok(&self) -> &Tok {
        self.tok_at(0)
    }

    fn tok_at(&self, n: usize) -> &Tok {
        &self.token_at(n).tok
    }

    fn token_at(&self, n: usize) -> &Token {
        crate::work::visit(1);
        debug_assert!(
            self.pos + n < self.toks.len() || self.feed.as_ref().is_none_or(|f| f.done()),
            "a read {n} tokens ahead is past the tokens made"
        );

        let at = (self.pos + n).min(self.toks.len() - 1);

        // A read past the tokens next to the position is a scan, and a scan says how far it went
        // (`mark_read`): an item kept for an edit is read from those tokens alone. (A strict
        // parse only moves forward, so the position is the furthest it has been.)
        debug_assert!(
            !self.reading_items
                || self.recovery.is_some()
                || at < self.pos + NEAR_READS
                || at < self.reads.get(),
            "a read {n} tokens ahead of {} went unnoticed",
            self.pos
        );

        &self.toks[at]
    }

    /// Notes that a scan read the tokens up to the one at `index`.
    fn mark_read(&self, index: usize) {
        if index >= self.reads.get() {
            self.reads.set(index + 1);
        }
    }

    /// One past the last token a strict parse of an item that ended here read.
    fn reads_to(&self) -> usize {
        self.reads.get().max(self.pos + NEAR_READS)
    }

    fn span(&self) -> Span {
        self.token_at(0).span
    }

    /// The previous token's span; after an unclosed block recovered here, reaching to the
    /// block's end, so a node ending with the block covers it.
    fn prev_span(&self) -> Span {
        let span = self.toks[self.pos.saturating_sub(1)].span;

        match self.unclosed_end {
            Some((pos, end)) if pos == self.pos && end > span.end => Span {
                end,
                ..span
            },
            _ => span,
        }
    }

    fn newline_before(&self) -> bool {
        self.token_at(0).newline_before
    }

    /// True if the previous token is a `#string` here-string, which ends a statement by itself.
    fn prev_is_here_string(&self) -> bool {
        let Some(prev) = self.pos.checked_sub(1).map(|i| &self.toks[i]) else {
            return false;
        };

        matches!(prev.tok, Tok::Str(_))
            && self.src.as_bytes().get(prev.span.start as usize) == Some(&b'#')
    }

    fn at_eof(&self) -> bool {
        matches!(self.tok(), Tok::Eof)
    }

    /// Consumes the current token and returns its span.
    fn bump(&mut self) -> Span {
        let span = self.span();

        // At the last token made, a `{` the lexer stopped after: passing it makes more.
        if self.pos + 1 >= self.toks.len() {
            self.reach(self.pos + 1);
        }

        if self.pos + 1 < self.toks.len() {
            self.pos += 1;

            if self.pos + LOOKAHEAD >= self.toks.len() {
                self.fill_ahead();
            }
        }

        span
    }

    fn at(&self, p: P) -> bool {
        self.at_n(0, p)
    }

    fn at_n(&self, n: usize, p: P) -> bool {
        matches!(self.tok_at(n), Tok::Punct(q) if *q == p)
    }

    fn eat(&mut self, p: P) -> bool {
        let found = self.at(p);

        if found {
            self.bump();
        }

        found
    }

    fn expect(&mut self, p: P, context: &str) -> PResult<Span> {
        if self.at(p) {
            Ok(self.bump())
        } else {
            Err(self.expected(&format!("`{}`", p.text()), context))
        }
    }

    /// Text of the identifier at offset `n`, if the token is an identifier.
    fn kw_at(&self, n: usize) -> Option<&'static str> {
        match self.tok_at(n) {
            Tok::Ident(s) => Some(s.as_str()),
            _ => None,
        }
    }

    fn kw(&self) -> Option<&'static str> {
        self.kw_at(0)
    }

    fn at_kw(&self, kw: &str) -> bool {
        self.kw() == Some(kw)
    }

    fn eat_kw(&mut self, kw: &str) -> bool {
        let found = self.at_kw(kw);

        if found {
            self.bump();
        }

        found
    }

    /// Name of the directive at offset `n`, if the token is a directive.
    fn directive_at(&self, n: usize) -> Option<&'static str> {
        match self.tok_at(n) {
            Tok::Directive(s) => Some(s.as_str()),
            _ => None,
        }
    }

    fn directive(&self) -> Option<&'static str> {
        self.directive_at(0)
    }

    fn at_directive(&self, name: &str) -> bool {
        self.directive() == Some(name)
    }

    fn ident(&mut self, context: &str) -> PResult<Ident> {
        match self.tok() {
            Tok::Ident(name) => {
                let name = *name;
                let span = self.bump();

                Ok(Ident {
                    name,
                    span,
                })
            }
            _ => Err(self.expected("identifier", context)),
        }
    }

    /// A name being declared. `null`, `true` and `false` always read as their literals, so a
    /// variable, constant or parameter of that name could never be used. A word that starts
    /// statements (`case`, `if`, `for`, `return`, `using`, ...; `stmt::Keyword`) can't be declared
    /// either: a statement naming it reads as the keyword. Nor can `ifx`, which always starts an
    /// expression, or `then` and `else`, which read as part of an `if` before them. These are the
    /// lexicon's reserved conditional and statement words. A backticked declaration
    /// (`` `remove: T; ``) is not read as a statement, so it may use such a word, which
    /// `x.remove` then reaches. A builtin type's name can't be declared at file level, where it
    /// would hide the type from the whole program; a procedure or struct may declare one.
    fn reject_keyword_name(&self, name: Ident, backticked: bool) -> PResult<Ident> {
        // Nearly every name is none of the words below.
        if !words::is_special(name.name) {
            return Ok(name);
        }

        let word = name.name.as_str();

        if is_builtin_type_name(word) && self.depth == self.file_level_depth {
            return Err(Diagnostic::new(
                Code::ShadowsBuiltinType,
                name.span,
                format!("`{word}` is the name of a builtin type and cannot be declared"),
            )
            .with_help("choose another name"));
        }

        let keyword = stmt::Keyword::of(word);
        let in_if = matches!(word, "then" | "else");
        let literal = !self.in_aggregate_body && matches!(word, "null" | "true" | "false");

        // The other reserved words (`struct`, `cast`, `xx`, `size_of`, `context`, ...) are read as
        // syntax or intrinsics wherever they appear, so a declaration of one could not be read
        // back. A member is reached as `x.word`, which does not read them.
        let reserved = !self.in_aggregate_body && !backticked && crate::lexicon::is_reserved(word);

        if !literal && !reserved && (backticked || (keyword.is_none() && !in_if)) {
            return Ok(name);
        }

        let help = if literal {
            format!("`{word}` always means the literal; use another name")
        } else if keyword.is_some_and(stmt::Keyword::only_starts_statements) {
            format!("`{word}` always starts a statement; use another name")
        } else if in_if {
            format!("`{word}` is read as part of an `if`; use another name")
        } else if keyword.is_none() {
            format!("`{word}` is reserved; use another name")
        } else {
            format!("`{word}` always starts an expression; use another name")
        };

        Err(Diagnostic::new(
            Code::ParseKeywordDeclared,
            name.span,
            format!("`{word}` is a keyword and cannot be declared"),
        )
        .with_help(help))
    }

    /// Consumes a string literal token.
    fn string_lit(&mut self, context: &str) -> PResult<(std::sync::Arc<[u8]>, Span)> {
        match self.tok() {
            Tok::Str(s) => {
                let s = self.lits.str(*s).clone();
                Ok((s, self.bump()))
            }
            _ => Err(self.expected("string literal", context)),
        }
    }

    /// The string after `#import` or `#load`, written bare (`#load "f"`) or in parentheses (`#load("f")`).
    fn directive_string(&mut self, context: &str) -> PResult<(std::sync::Arc<[u8]>, Span)> {
        if self.at(P::LParen)
            && matches!(self.tok_at(1), Tok::Str(_))
            && matches!(self.tok_at(2), Tok::Punct(P::RParen))
        {
            self.bump();

            let literal = self.string_lit(context)?;

            self.bump();

            return Ok(literal);
        }

        self.string_lit(context)
    }

    /// Consumes any trailing `@note` tokens.
    fn parse_notes(&mut self) -> Vec<Note> {
        let after_block = self.at_prev(P::RBrace);
        let mut notes = Vec::new();

        while let Tok::Note(text) = *self.tok() {
            let text = self.lits.note(text).clone();
            let span = self.bump();

            notes.push(Note {
                text,
                span,
            });
        }

        // `} @Note` still ends the statement with its block.
        if after_block && !notes.is_empty() {
            self.block_end = self.pos;
        }

        notes
    }

    // -- diagnostics ------------------------------------------------------

    fn error(&self, code: Code, message: impl Into<String>) -> Diagnostic {
        Diagnostic::new(code, self.span(), message)
    }

    /// A suggestion that inserts `text` where the previous token ends.
    fn insert_after_previous(
        &self,
        title: impl Into<String>,
        text: &str,
        applicability: Applicability,
    ) -> Suggestion {
        let end = self.prev_span().end;
        let at = Span {
            start: end,
            ..self.prev_span()
        };

        Suggestion::insert(title, at, text, applicability)
    }

    /// `error` for a missing `;`, with the suggestion that writes it where the previous token
    /// ends. It is certain when the next token starts a new line or closes a block, and a guess
    /// when more of the same line follows.
    fn missing_semicolon(&self, error: Diagnostic) -> Diagnostic {
        let certain =
            self.newline_before() || self.at_eof() || matches!(self.tok(), Tok::Punct(P::RBrace));
        let applicability = if certain {
            Applicability::MachineApplicable
        } else {
            Applicability::MaybeIncorrect
        };

        if let Some(declaration) = self.type_first_declaration() {
            return error.with_suggestion(declaration);
        }

        // `a and b`: the word that cannot continue the statement, or the one before the token
        // that cannot, is the operator of another language.
        let operator = [self.pos.checked_sub(1), Some(self.pos)]
            .into_iter()
            .flatten()
            .rev()
            .map(|i| &self.toks[i])
            .find_map(|t| {
                let word = self.src.get(t.span.start as usize..t.span.end as usize)?;

                match (&t.tok, word) {
                    (Tok::Ident(_), "and") => Some((t.span, word, "&&")),
                    (Tok::Ident(_), "or") => Some((t.span, word, "||")),
                    _ => None,
                }
            });

        if let Some((at, word, op)) = operator {
            return error.with_suggestion(
                Suggestion::replace(
                    format!("write `{op}` instead of `{word}`"),
                    at,
                    op,
                    Applicability::MaybeIncorrect,
                )
                .with_action(format!("Replace `{word}` with `{op}`")),
            );
        }

        error.with_suggestion(
            self.insert_after_previous("end the statement here with `;`", ";", applicability)
                .with_action("Insert `;`"),
        )
    }

    /// A condition followed by `=`: the author meant to compare with `==`.
    fn comparison_expected(&self) -> Diagnostic {
        self.error(
            Code::ParseExpectedToken,
            "expected `==` to compare in the condition, found `=`",
        )
        .with_suggestion(
            Suggestion::replace(
                "compare with `==`",
                self.span(),
                "==",
                Applicability::MaybeIncorrect,
            )
            .with_action("Replace `=` with `==`"),
        )
    }

    /// "expected expression" at a `;` or `)` that follows `++` or `--`, which Jai has no
    /// spelling for: the suggestion writes the compound assignment (`x += 1`).
    fn missing_operand(&self) -> Diagnostic {
        let error = self.expected("expression", "");
        let Some(before) = self.pos.checked_sub(3) else {
            return error;
        };
        let [operand, first, second] = [
            &self.toks[before],
            &self.toks[before + 1],
            &self.toks[before + 2],
        ];
        let (op, assign) = match (first.tok, second.tok) {
            (Tok::Punct(P::Plus), Tok::Punct(P::Plus)) => ("++", " += 1"),
            (Tok::Punct(P::Minus), Tok::Punct(P::Minus)) => ("--", " -= 1"),
            _ => return error,
        };
        let adjacent = first.span.end == second.span.start && operand.span.end == first.span.start;
        let operand_ends = matches!(operand.tok, Tok::Ident(_) | Tok::Punct(P::RBracket));

        if !adjacent || !operand_ends || !matches!(self.tok(), Tok::Punct(P::Semi)) {
            return error;
        }

        let at = Span {
            start: first.span.start,
            end: second.span.end,
            ..first.span
        };

        error.with_suggestion(
            Suggestion::replace(
                format!("write `{}` instead of `{op}`", assign.trim()),
                at,
                assign,
                Applicability::MaybeIncorrect,
            )
            .with_action(format!("Replace `{op}` with `{}`", assign.trim())),
        )
    }

    /// "expected `}` <context>" for the block opened at `open`: the note points back at the
    /// `{`, and a block left open at the end of the file gets the `}` that closes it.
    fn unclosed_block(&self, open: Span, context: &str) -> Diagnostic {
        let error = self
            .expected("`}`", context)
            .with_note(open, "the block opens here");

        if !self.at_eof() {
            return error;
        }

        let end = self.src.len() as u32;
        let at = Span {
            start: end,
            end,
            ..self.span()
        };
        let text = if self.src.ends_with('\n') {
            "}\n"
        } else {
            "\n}\n"
        };

        error.with_suggestion(
            Suggestion::insert(
                "close the block at the end of the file with `}`",
                at,
                text,
                Applicability::MaybeIncorrect,
            )
            .with_action("Insert `}`"),
        )
    }

    /// "expected X <context>, found Y" at the current token.
    fn expected(&self, what: &str, context: &str) -> Diagnostic {
        let context = if context.is_empty() {
            String::new()
        } else {
            format!(" {context}")
        };

        let found = *self.tok();

        if found == Tok::Punct(P::Question) && self.at_n(1, P::Question) {
            return self
                .error(Code::ParseExpectedToken, "there is no `??` operator")
                .with_help("write `ifx a then a else b`");
        }

        let error = self.error(
            Code::ParseExpectedToken,
            format!(
                "expected {what}{context}, found {}",
                describe(found, &self.lits)
            ),
        );

        let error = self.caret_pointer_hint(what, error);

        match found {
            Tok::Punct(p) => error.with_data(Data::FoundPunct(p)),
            _ => error,
        }
    }
}

/// Human-readable token description for diagnostics.
fn describe(tok: Tok, lits: &Literals) -> String {
    match tok {
        Tok::Ident(s) => format!("`{s}`"),
        Tok::Directive(s) => format!("`#{s}`"),
        Tok::Note(s) => format!("`@{}`", lits.note(s)),
        Tok::Int(_) | Tok::Float(_) => "number".into(),
        Tok::Str(_) => "string literal".into(),
        Tok::Punct(p) => format!("`{}`", p.text()),
        Tok::Constant(constant) => format!("`{}`", lits.constant(constant).name),
        Tok::LayoutCheck => "`#assert`".into(),
        Tok::Eof => "end of file".into(),
    }
}

/// Whether `word` names a builtin type, which no declaration may take as its name. The wider
/// scalars (`s128`, `u128`, `float16`, `float128`) are left out: they were added after programs had
/// declared types of those names, so a declaration of one shadows the builtin, like `Type` does.
pub(super) fn is_builtin_type_name(word: &str) -> bool {
    BUILTIN_TYPE_NAMES.contains(&word)
}

/// The names of the types the parser will not let a file-level declaration take.
const BUILTIN_TYPE_NAMES: [&str; 17] = [
    "int", "float", "bool", "string", "void", "Any", "Code", "s8", "s16", "s32", "s64", "u8",
    "u16", "u32", "u64", "float32", "float64",
];

/// Which spellings `reject_keyword_name` has anything to say about, found from a symbol's number
/// instead of from its text.
mod words {
    use std::sync::OnceLock;

    use super::{BUILTIN_TYPE_NAMES, stmt};
    use crate::intern::Sym;

    /// One flag per symbol number that is one of the words, from the table below; symbols made
    /// after the table was built are not.
    pub(super) fn flags() -> &'static [bool] {
        static FLAGS: OnceLock<Vec<bool>> = OnceLock::new();

        FLAGS.get_or_init(|| {
            let mut flags = Vec::new();
            let words = crate::lexicon::reserved()
                .chain(BUILTIN_TYPE_NAMES)
                .chain(stmt::Keyword::WORDS)
                .chain(["then", "else", "null", "true", "false"]);

            for word in words {
                let at = Sym::intern(word).index() as usize;

                if at >= flags.len() {
                    flags.resize(at + 1, false);
                }

                flags[at] = true;
            }

            flags
        })
    }

    /// Whether `name` is a reserved word, a built-in type name, a statement keyword, or one of
    /// `then`, `else`, `null`, `true` and `false`.
    pub(super) fn is_special(name: Sym) -> bool {
        flags().get(name.index() as usize).copied().unwrap_or(false)
    }
}

#[cfg(test)]
mod word_tests {
    use super::{BUILTIN_TYPE_NAMES, stmt, words};
    use crate::intern::Sym;

    #[test]
    fn the_words_are_found_by_symbol() {
        let words_listed = crate::lexicon::reserved()
            .chain(BUILTIN_TYPE_NAMES)
            .chain(stmt::Keyword::WORDS)
            .chain(["then", "else", "null", "true", "false"]);

        for word in words_listed {
            assert!(words::is_special(Sym::intern(word)), "{word}");
        }

        for word in ["foo", "x", "Basic", "string_", "S32", "elsewhere_", "main"] {
            assert!(!words::is_special(Sym::intern(word)), "{word}");
        }
    }

    #[test]
    fn statement_keywords_are_all_known_to_the_keyword_table() {
        for word in stmt::Keyword::WORDS {
            assert!(stmt::Keyword::of(word).is_some(), "{word}");
        }
    }
}
