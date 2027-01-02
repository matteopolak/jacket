//! The words of the language as the editors and linters see them: keywords, built-in types,
//! directives and the languages a here-string terminator can name. One table here replaces
//! the copies in the language server, the linter and the editor grammars; the grammars are
//! generated from `editors/lexicon.json`, which `to_json` writes and a test keeps current.
//!
//! The lexer itself treats keywords as plain identifiers (the parser gives them meaning), so
//! these lists describe, they do not decide how a file is read.
//!
//! `jaic::lexicon` is the one table of the language's words as tools see them: keywords by class, built-in types, directives by role, and here-string language tags. The language server, linter and editor grammars read it instead of keeping copies.
//!
//! ## Words and directives
//!
//! - The lexer treats keywords as identifiers and the parser gives them meaning, so the lexicon describes and doesn't decide.
//! - `WORDS` gives each word a class and a `reserved` flag (rename refusal, keyword completion). `DIRECTIVES` gives each directive a role and a one-line description for completion and hover; no description means it isn't offered.
//! - `lexicon::directive::*` (bare name) and `lexicon::spelled::*` (with `#`) name directives tools match on. Use them instead of string literals.
//! - `lexer::LANGUAGE_TAGS` lives in the lexer, which owns the here-string header (`#string,cr TAG`).
//! - `editors/lexicon.json` is `lexicon::to_json()`, checked in. The VS Code `TextMate` grammar and the word lists in `editors/nvim/syntax/jai.vim` and `editors/emacs/jai-mode.el` are generated from it.
//!
//! ## Changing the lexicon
//!
//! 1. Edit `crates/jaic-syntax/src/lexicon.rs` (or `LANGUAGE_TAGS` in `lexer/here.rs`).
//! 2. `INSTA_UPDATE=always cargo test -p jaic --test integration lexicon_json` rewrites `editors/lexicon.json`.
//! 3. `node editors/vscode/scripts/build-grammar.ts` regenerates the grammar and the Neovim and Emacs lists.
//!
//! Keep `DIRECTIVES` sorted by name. A new here-string language also needs an `EMBEDDED_LANGUAGES` entry in the grammar script.
use crate::lexer::LANGUAGE_TAGS;

/// How an editor groups a word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WordClass {
    Conditional,
    Repeat,
    /// Statements and statement modifiers, `using` among them.
    Statement,
    /// `struct`, `enum`, `operator`, `inline` and the other declaration words.
    Declaration,
    /// `cast` and `xx`.
    Operator,
    Boolean,
    Constant,
    /// `it`, `it_index` and `context`.
    Variable,
    /// `size_of` and the other compiler functions written like calls.
    Intrinsic,
}

impl WordClass {
    /// Every class.
    pub const ALL: [WordClass; 9] = [
        WordClass::Conditional,
        WordClass::Repeat,
        WordClass::Statement,
        WordClass::Declaration,
        WordClass::Operator,
        WordClass::Boolean,
        WordClass::Constant,
        WordClass::Variable,
        WordClass::Intrinsic,
    ];

    /// The class's name in the generated lexicon.
    pub fn name(self) -> &'static str {
        match self {
            WordClass::Conditional => "conditional",
            WordClass::Repeat => "repeat",
            WordClass::Statement => "statement",
            WordClass::Declaration => "declaration",
            WordClass::Operator => "operator",
            WordClass::Boolean => "boolean",
            WordClass::Constant => "constant",
            WordClass::Variable => "variable",
            WordClass::Intrinsic => "intrinsic",
        }
    }
}

#[derive(Clone, Copy, Debug)]
/// A keyword-like word and how editors treat it.
pub struct Word {
    pub name: &'static str,
    pub class: WordClass,
    /// Whether the name cannot be used for a declaration the user writes (renames refuse it,
    /// completion offers it as a keyword).
    pub reserved: bool,
}

/// Every keyword-like word, grouped by class.
pub const WORDS: &[Word] = &[
    Word {
        name: "if",
        class: WordClass::Conditional,
        reserved: true,
    },
    Word {
        name: "ifx",
        class: WordClass::Conditional,
        reserved: true,
    },
    Word {
        name: "then",
        class: WordClass::Conditional,
        reserved: true,
    },
    Word {
        name: "else",
        class: WordClass::Conditional,
        reserved: true,
    },
    Word {
        name: "case",
        class: WordClass::Conditional,
        reserved: true,
    },
    Word {
        name: "for",
        class: WordClass::Repeat,
        reserved: true,
    },
    Word {
        name: "while",
        class: WordClass::Repeat,
        reserved: true,
    },
    Word {
        name: "break",
        class: WordClass::Statement,
        reserved: true,
    },
    Word {
        name: "continue",
        class: WordClass::Statement,
        reserved: true,
    },
    Word {
        name: "return",
        class: WordClass::Statement,
        reserved: true,
    },
    Word {
        name: "remove",
        class: WordClass::Statement,
        reserved: true,
    },
    Word {
        name: "defer",
        class: WordClass::Statement,
        reserved: true,
    },
    Word {
        name: "push_context",
        class: WordClass::Statement,
        reserved: true,
    },
    Word {
        name: "using",
        class: WordClass::Statement,
        reserved: true,
    },
    Word {
        name: "struct",
        class: WordClass::Declaration,
        reserved: true,
    },
    Word {
        name: "union",
        class: WordClass::Declaration,
        reserved: true,
    },
    Word {
        name: "enum",
        class: WordClass::Declaration,
        reserved: true,
    },
    Word {
        name: "enum_flags",
        class: WordClass::Declaration,
        reserved: true,
    },
    Word {
        name: "operator",
        class: WordClass::Declaration,
        reserved: true,
    },
    Word {
        name: "inline",
        class: WordClass::Declaration,
        reserved: true,
    },
    Word {
        name: "no_inline",
        class: WordClass::Declaration,
        reserved: true,
    },
    Word {
        name: "interface",
        class: WordClass::Declaration,
        reserved: true,
    },
    Word {
        name: "cast",
        class: WordClass::Operator,
        reserved: true,
    },
    Word {
        name: "xx",
        class: WordClass::Operator,
        reserved: true,
    },
    Word {
        name: "true",
        class: WordClass::Boolean,
        reserved: true,
    },
    Word {
        name: "false",
        class: WordClass::Boolean,
        reserved: true,
    },
    Word {
        name: "null",
        class: WordClass::Constant,
        reserved: true,
    },
    Word {
        name: "it",
        class: WordClass::Variable,
        reserved: false,
    },
    Word {
        name: "it_index",
        class: WordClass::Variable,
        reserved: false,
    },
    Word {
        name: "context",
        class: WordClass::Variable,
        reserved: true,
    },
    Word {
        name: "size_of",
        class: WordClass::Intrinsic,
        reserved: true,
    },
    Word {
        name: "type_of",
        class: WordClass::Intrinsic,
        reserved: true,
    },
    Word {
        name: "code_of",
        class: WordClass::Intrinsic,
        reserved: true,
    },
    Word {
        name: "type_info",
        class: WordClass::Intrinsic,
        reserved: true,
    },
    Word {
        name: "initializer_of",
        class: WordClass::Intrinsic,
        reserved: true,
    },
    Word {
        name: "is_constant",
        class: WordClass::Intrinsic,
        reserved: true,
    },
    Word {
        name: "align_of",
        class: WordClass::Intrinsic,
        reserved: false,
    },
    Word {
        name: "offset_of",
        class: WordClass::Intrinsic,
        reserved: false,
    },
];

/// The words of `class`.
pub fn words_of(class: WordClass) -> impl Iterator<Item = &'static str> {
    WORDS
        .iter()
        .filter(move |w| w.class == class)
        .map(|w| w.name)
}

/// The reserved words, in table order.
pub fn reserved() -> impl Iterator<Item = &'static str> {
    WORDS.iter().filter(|w| w.reserved).map(|w| w.name)
}

/// The class of keyword `name`.
pub fn class_of(name: &str) -> Option<WordClass> {
    WORDS.iter().find(|w| w.name == name).map(|w| w.class)
}

/// What a word is to a reader of code: how an editor or a rendered page colours it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lexeme {
    /// A reserved word other than a compiler function: `for`, `struct`, `cast`, `true`.
    Keyword,
    /// One of [`TYPES`].
    Type,
    /// A compiler function written like a call: `size_of`, `type_of`.
    Intrinsic,
    /// Any other word.
    Plain,
}

/// How `word` reads: a keyword, a built-in type, a compiler function or none of them.
///
/// ```
/// use jaic_syntax::lexicon::{Lexeme, classify};
///
/// assert_eq!(classify("while"), Lexeme::Keyword);
/// assert_eq!(classify("string"), Lexeme::Type);
/// assert_eq!(classify("size_of"), Lexeme::Intrinsic);
/// assert_eq!(classify("trim"), Lexeme::Plain);
/// ```
pub fn classify(word: &str) -> Lexeme {
    if TYPES.contains(&word) {
        return Lexeme::Type;
    }

    match WORDS.iter().find(|w| w.reserved && w.name == word) {
        Some(w) if w.class == WordClass::Intrinsic => Lexeme::Intrinsic,
        Some(_) => Lexeme::Keyword,
        None => Lexeme::Plain,
    }
}

/// Whether `name` is a reserved word. Asked of every identifier an editor colours, so it is
/// one lookup rather than a pass over [`WORDS`].
pub fn is_reserved(name: &str) -> bool {
    static RESERVED: std::sync::OnceLock<crate::fxhash::HashSet<&str>> = std::sync::OnceLock::new();

    RESERVED.get_or_init(|| reserved().collect()).contains(name)
}

/// Whether `c` can continue an identifier: the lexer takes every non-ASCII character as one,
/// but the no-break space, which is a blank.
pub fn is_identifier_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || !c.is_ascii() && c != '\u{a0}'
}

/// Whether `name` lexes as one identifier (it may still be a reserved word).
pub fn is_identifier(name: &str) -> bool {
    name.starts_with(|c: char| !c.is_ascii_digit()) && name.chars().all(is_identifier_char)
}

/// The names of the types the language provides.
pub const TYPES: &[&str] = &[
    "bool", "int", "float", "float16", "float32", "float64", "float128", "string", "void", "s8",
    "s16", "s32", "s64", "s128", "u8", "u16", "u32", "u64", "u128", "Type", "Any", "Code",
];

/// The flags `cast` and `xx` take after a comma (`cast,no_check(T) x`), each with what it does.
pub const CAST_FLAGS: &[(&str, &str)] = &[
    (
        "no_check",
        "skips the check that the value fits the target type",
    ),
    (
        "trunc",
        "keeps the low bits of a value too large for the target type",
    ),
    (
        "truncate",
        "keeps the low bits of a value too large for the target type",
    ),
    (
        "force",
        "reinterprets the bits as the target type, which has the same size",
    ),
];

/// Whether `word` is a cast flag: `is_cast_flag("trunc")` is true.
pub fn is_cast_flag(word: &str) -> bool {
    cast_flag_about(word).is_some()
}

/// What cast flag `word` does, or `None` when it is not one.
pub fn cast_flag_about(word: &str) -> Option<&'static str> {
    CAST_FLAGS
        .iter()
        .find(|(name, _)| *name == word)
        .map(|(_, about)| *about)
}

/// The filters `using` takes after a comma (`using,only(a, b) x`), each with what it does.
pub const USING_FILTERS: &[(&str, &str)] = &[
    ("only", "exposes only the selected names"),
    ("except", "exposes all names except the selected names"),
    ("map", "exposes selected members under new names"),
    (
        "no_parameters",
        "exposes the members of a struct but not its parameters",
    ),
];

/// Whether `word` is a `using` filter: `is_using_filter("except")` is true.
pub fn is_using_filter(word: &str) -> bool {
    using_filter_about(word).is_some()
}

/// What `using` filter `word` does, or `None` when it is not one.
pub fn using_filter_about(word: &str) -> Option<&'static str> {
    USING_FILTERS
        .iter()
        .find(|(name, _)| *name == word)
        .map(|(_, about)| *about)
}

/// What a directive does, for highlighting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DirectiveRole {
    /// `#import`, `#load` and the library directives.
    Import,
    /// `#if`, `#else` and friends.
    Conditional,
    /// A flag on the declaration that follows (`#c_call`, `#expand`, `#scope_file`).
    Modifier,
    /// Evaluates to a value (`#file`, `#line`, `#this`).
    Value,
    /// Runs or inserts code, or takes a literal (`#run`, `#insert`, `#string`, `#char`).
    Run,
}

impl DirectiveRole {
    /// Every role.
    pub const ALL: [DirectiveRole; 5] = [
        DirectiveRole::Import,
        DirectiveRole::Conditional,
        DirectiveRole::Modifier,
        DirectiveRole::Value,
        DirectiveRole::Run,
    ];

    /// The role's name in the generated lexicon.
    pub fn name(self) -> &'static str {
        match self {
            DirectiveRole::Import => "import",
            DirectiveRole::Conditional => "conditional",
            DirectiveRole::Modifier => "modifier",
            DirectiveRole::Value => "value",
            DirectiveRole::Run => "run",
        }
    }
}

#[derive(Clone, Copy, Debug)]
/// A directive the tools know about.
pub struct Directive {
    /// The name without the `#`.
    pub name: &'static str,
    /// How an editor groups the directive.
    pub role: Option<DirectiveRole>,
    /// One line for completion and hover; directives without one are not offered.
    pub about: Option<&'static str>,
}

/// The directives the compiler knows, sorted by name. Any other `#name` is still lexed as a
/// directive; this list only drives completion, hover and the editor grammars.
pub const DIRECTIVES: &[Directive] = &[
    Directive {
        name: "add_context",
        role: Some(DirectiveRole::Modifier),
        about: Some("Add a member to the Context"),
    },
    Directive {
        name: "align",
        role: Some(DirectiveRole::Modifier),
        about: Some("Alignment of a struct, union, member or variable"),
    },
    Directive {
        name: "as",
        role: Some(DirectiveRole::Modifier),
        about: Some("Allow implicit conversion to this member"),
    },
    Directive {
        name: "asm",
        role: None,
        about: Some("Inline assembly"),
    },
    Directive {
        name: "assert",
        role: None,
        about: Some("Compile-time assertion"),
    },
    Directive {
        name: "bake_arguments",
        role: Some(DirectiveRole::Run),
        about: Some("A procedure with some arguments fixed"),
    },
    Directive {
        name: "bake_constants",
        role: Some(DirectiveRole::Run),
        about: Some("A procedure with polymorphic constants fixed"),
    },
    Directive {
        name: "bytes",
        role: Some(DirectiveRole::Value),
        about: Some("Literal bytes in the instruction stream"),
    },
    Directive {
        name: "c_call",
        role: Some(DirectiveRole::Modifier),
        about: Some("C calling convention"),
    },
    Directive {
        name: "caller_code",
        role: Some(DirectiveRole::Value),
        about: Some("The call site as a Code value"),
    },
    Directive {
        name: "caller_location",
        role: Some(DirectiveRole::Value),
        about: Some("The call site's source location"),
    },
    Directive {
        name: "char",
        role: Some(DirectiveRole::Run),
        about: Some("The value of a one-character string"),
    },
    Directive {
        name: "code",
        role: Some(DirectiveRole::Run),
        about: Some("A piece of code as a Code value"),
    },
    Directive {
        name: "compile_time",
        role: Some(DirectiveRole::Value),
        about: Some("True while running at compile time"),
    },
    Directive {
        name: "compiler",
        role: Some(DirectiveRole::Modifier),
        about: Some("Implemented by the compiler"),
    },
    Directive {
        name: "complete",
        role: Some(DirectiveRole::Conditional),
        about: Some("Require every enum value in an if-case"),
    },
    Directive {
        name: "cpp_method",
        role: Some(DirectiveRole::Modifier),
        about: Some("C++ method calling convention"),
    },
    Directive {
        name: "cpp_return_type_is_non_pod",
        role: Some(DirectiveRole::Modifier),
        about: Some("C++ non-POD return type"),
    },
    Directive {
        name: "deprecated",
        role: Some(DirectiveRole::Modifier),
        about: Some("Warn when used"),
    },
    Directive {
        name: "discard",
        role: Some(DirectiveRole::Modifier),
        about: Some("Ignore the value"),
    },
    Directive {
        name: "distinct",
        role: Some(DirectiveRole::Modifier),
        about: None,
    },
    Directive {
        name: "dump",
        role: None,
        about: Some("Print the procedure's compiled code"),
    },
    Directive {
        name: "dynamic_specialize",
        role: Some(DirectiveRole::Run),
        about: Some("A polymorphic struct made with arguments known while compile-time code runs"),
    },
    Directive {
        name: "else",
        role: Some(DirectiveRole::Conditional),
        about: Some("The other branch of a static if"),
    },
    Directive {
        name: "elsewhere",
        role: Some(DirectiveRole::Modifier),
        about: Some("Defined in another compilation unit"),
    },
    Directive {
        name: "endif",
        role: Some(DirectiveRole::Conditional),
        about: None,
    },
    Directive {
        name: "entry_point",
        role: None,
        about: Some("The procedure the program starts at"),
    },
    Directive {
        name: "exists",
        role: Some(DirectiveRole::Value),
        about: Some("Whether a name is defined"),
    },
    Directive {
        name: "expand",
        role: Some(DirectiveRole::Modifier),
        about: Some("A macro, expanded at the call site"),
    },
    Directive {
        name: "file",
        role: Some(DirectiveRole::Value),
        about: Some("The path of this file"),
    },
    Directive {
        name: "filepath",
        role: Some(DirectiveRole::Value),
        about: Some("The directory of this file"),
    },
    Directive {
        name: "foreign",
        role: Some(DirectiveRole::Modifier),
        about: Some("A procedure from a native library"),
    },
    Directive {
        name: "foreign_library",
        role: Some(DirectiveRole::Import),
        about: Some("A foreign library to link (alias of `#library`)"),
    },
    Directive {
        name: "foreign_system_library",
        role: Some(DirectiveRole::Import),
        about: Some("A system library to link (alias of `#system_library`)"),
    },
    Directive {
        name: "if",
        role: Some(DirectiveRole::Conditional),
        about: Some("Compile-time condition"),
    },
    Directive {
        name: "ifdef",
        role: Some(DirectiveRole::Conditional),
        about: None,
    },
    Directive {
        name: "ifx",
        role: Some(DirectiveRole::Conditional),
        about: Some("Compile-time choice between two expressions"),
    },
    Directive {
        name: "import",
        role: Some(DirectiveRole::Import),
        about: Some("Import a module"),
    },
    Directive {
        name: "insert",
        role: Some(DirectiveRole::Run),
        about: Some("Insert code (a Code value or a string) here"),
    },
    Directive {
        name: "intrinsic",
        role: Some(DirectiveRole::Modifier),
        about: Some("A compiler intrinsic"),
    },
    Directive {
        name: "isa",
        role: Some(DirectiveRole::Modifier),
        about: None,
    },
    Directive {
        name: "library",
        role: Some(DirectiveRole::Import),
        about: Some("Declare a library"),
    },
    Directive {
        name: "line",
        role: Some(DirectiveRole::Value),
        about: Some("The current line number"),
    },
    Directive {
        name: "load",
        role: Some(DirectiveRole::Import),
        about: Some("Load another source file into this scope"),
    },
    Directive {
        name: "location",
        role: Some(DirectiveRole::Value),
        about: Some("The source location of a Code value"),
    },
    Directive {
        name: "modify",
        role: Some(DirectiveRole::Modifier),
        about: Some("Check or change polymorphic parameters"),
    },
    Directive {
        name: "module_parameters",
        role: Some(DirectiveRole::Modifier),
        about: Some("Parameters of this module"),
    },
    Directive {
        name: "must",
        role: Some(DirectiveRole::Modifier),
        about: Some("The return value must be used"),
    },
    Directive {
        name: "no_abc",
        role: Some(DirectiveRole::Modifier),
        about: Some("No array bounds checks"),
    },
    Directive {
        name: "no_alias",
        role: None,
        about: Some("Pointer parameters do not alias"),
    },
    Directive {
        name: "no_aoc",
        role: Some(DirectiveRole::Modifier),
        about: Some("No arithmetic overflow checks"),
    },
    Directive {
        name: "no_call",
        role: Some(DirectiveRole::Modifier),
        about: Some("Not callable at run time"),
    },
    Directive {
        name: "no_context",
        role: Some(DirectiveRole::Modifier),
        about: Some("The procedure takes no context"),
    },
    Directive {
        name: "no_debug",
        role: Some(DirectiveRole::Modifier),
        about: Some("No debug information for this procedure"),
    },
    Directive {
        name: "no_padding",
        role: Some(DirectiveRole::Modifier),
        about: Some("Struct without padding"),
    },
    Directive {
        name: "no_reset",
        role: Some(DirectiveRole::Modifier),
        about: Some("Keep the value compile-time code left in this global"),
    },
    Directive {
        name: "overlay",
        role: Some(DirectiveRole::Modifier),
        about: Some("Place the next member at the offset of another"),
    },
    Directive {
        name: "place",
        role: Some(DirectiveRole::Modifier),
        about: Some("Place the next members at the offset of another"),
    },
    Directive {
        name: "placeholder",
        role: Some(DirectiveRole::Value),
        about: Some("A name a metaprogram will define"),
    },
    Directive {
        name: "poke_name",
        role: Some(DirectiveRole::Modifier),
        about: Some("Make a name visible inside another module"),
    },
    Directive {
        name: "procedure_name",
        role: Some(DirectiveRole::Value),
        about: Some("The name of the enclosing procedure"),
    },
    Directive {
        name: "procedure_of_call",
        role: Some(DirectiveRole::Value),
        about: Some("The procedure a call resolves to"),
    },
    Directive {
        name: "program_export",
        role: Some(DirectiveRole::Modifier),
        about: Some("Export a symbol from the executable"),
    },
    Directive {
        name: "run",
        role: Some(DirectiveRole::Run),
        about: Some("Run code at compile time"),
    },
    Directive {
        name: "runtime_support",
        role: Some(DirectiveRole::Modifier),
        about: Some("Part of the runtime support"),
    },
    Directive {
        name: "scope_bind",
        role: Some(DirectiveRole::Run),
        about: Some("Makes the named declarations visible in a Scope"),
    },
    Directive {
        name: "scope_caller",
        role: Some(DirectiveRole::Value),
        about: Some("The scope of a macro's caller as a Scope value"),
    },
    Directive {
        name: "scope_current",
        role: Some(DirectiveRole::Value),
        about: Some("The scope it is written in as a Scope value"),
    },
    Directive {
        name: "scope_export",
        role: Some(DirectiveRole::Modifier),
        about: Some("Following declarations are exported"),
    },
    Directive {
        name: "scope_file",
        role: Some(DirectiveRole::Modifier),
        about: Some("Following declarations are private to this file"),
    },
    Directive {
        name: "scope_ident",
        role: Some(DirectiveRole::Value),
        about: Some("The scope that declares a name as a Scope value"),
    },
    Directive {
        name: "scope_make",
        role: Some(DirectiveRole::Value),
        about: Some("A new empty Scope inside another"),
    },
    Directive {
        name: "scope_module",
        role: Some(DirectiveRole::Modifier),
        about: Some("Following declarations are private to this module"),
    },
    Directive {
        name: "scope_parent",
        role: Some(DirectiveRole::Value),
        about: Some("The scope enclosing a Scope or a Code value"),
    },
    Directive {
        name: "specified",
        role: Some(DirectiveRole::Modifier),
        about: Some("Enum values must be given explicitly"),
    },
    Directive {
        name: "string",
        role: Some(DirectiveRole::Run),
        about: Some("A raw multi-line string literal"),
    },
    Directive {
        name: "symmetric",
        role: Some(DirectiveRole::Modifier),
        about: Some("Operator with either argument order"),
    },
    Directive {
        name: "system_library",
        role: Some(DirectiveRole::Import),
        about: Some("Declare a system library"),
    },
    Directive {
        name: "target_features",
        role: Some(DirectiveRole::Modifier),
        about: Some("Compile a procedure for extra CPU features"),
    },
    Directive {
        name: "this",
        role: Some(DirectiveRole::Value),
        about: Some("The enclosing procedure, struct or scope"),
    },
    Directive {
        name: "through",
        role: Some(DirectiveRole::Conditional),
        about: Some("Fall through to the next case"),
    },
    Directive {
        name: "type",
        role: Some(DirectiveRole::Run),
        about: Some("Parse what follows as a type"),
    },
    Directive {
        name: "type_info_no_size_complaint",
        role: Some(DirectiveRole::Modifier),
        about: Some("Allow large type info"),
    },
    Directive {
        name: "type_info_none",
        role: Some(DirectiveRole::Modifier),
        about: Some("Emit no type info for this struct"),
    },
    Directive {
        name: "type_info_procedures_are_void_pointers",
        role: Some(DirectiveRole::Modifier),
        about: Some("Procedure members' type info as void pointers"),
    },
];

/// Whether the compiler knows `#name`.
pub(crate) fn is_directive(name: &str) -> bool {
    DIRECTIVES
        .binary_search_by_key(&name, |directive| directive.name)
        .is_ok()
}

/// The value of `#char` applied to the string `bytes`: the code point of a one-character
/// string, or the byte of a one-byte string that is not text. `None` for any other length.
///
/// ```
/// # use jaic_syntax::lexicon::char_literal_value;
/// assert_eq!(char_literal_value(b"0"), Some(48));
/// assert_eq!(char_literal_value("é".as_bytes()), Some(233));
/// assert_eq!(char_literal_value(b"ab"), None);
/// ```
pub fn char_literal_value(bytes: &[u8]) -> Option<u32> {
    match std::str::from_utf8(bytes) {
        Ok(text) if text.chars().count() == 1 => text.chars().next().map(|c| c as u32),
        Err(_) if bytes.len() == 1 => Some(u32::from(bytes[0])),
        _ => None,
    }
}

/// The directives with a description, as `(name, description)`.
pub fn described_directives() -> impl Iterator<Item = (&'static str, &'static str)> {
    DIRECTIVES.iter().filter_map(|d| Some((d.name, d.about?)))
}

/// The description of directive `name`.
pub fn directive_about(name: &str) -> Option<&'static str> {
    DIRECTIVES.iter().find(|d| d.name == name)?.about
}

/// The directives of `role`.
pub fn directives_of(role: DirectiveRole) -> impl Iterator<Item = &'static str> {
    DIRECTIVES
        .iter()
        .filter(move |d| d.role == Some(role))
        .map(|d| d.name)
}

macro_rules! known_directives {
    ($($id:ident => $name:literal),* $(,)?) => {
        /// The names (without the `#`) of directives the tools match on, as patterns and
        /// comparisons: `Tok::Directive(d)` carries one of these.
        pub mod directive {
            $(pub const $id: &str = $name;)*
            /// Every name above.
            pub const ALL: &[&str] = &[$($name),*];
        }

        /// The same directives as written in source, `#` included, for searching text.
        pub mod spelled {
            $(pub const $id: &str = concat!("#", $name);)*
        }
    };
}

known_directives! {
    ASM => "asm",
    ASSERT => "assert",
    CHAR => "char",
    EXPAND => "expand",
    IF => "if",
    IMPORT => "import",
    INSERT => "insert",
    LOAD => "load",
    MODULE_PARAMETERS => "module_parameters",
    NO_ABC => "no_abc",
    NO_AOC => "no_aoc",
    PLACEHOLDER => "placeholder",
    PROCEDURE_OF_CALL => "procedure_of_call",
    PROGRAM_EXPORT => "program_export",
    RUN => "run",
    TYPE => "type",
}

/// The text of `editors/lexicon.json`.
pub fn to_json() -> String {
    use std::fmt::Write;
    let list = |names: &mut dyn Iterator<Item = &str>| {
        let names: Vec<String> = names.map(|n| format!("{n:?}")).collect();
        format!("[{}]", names.join(", "))
    };
    let mut out = String::from("{\n");

    out.push_str("  \"words\": {\n");

    for (at, class) in WordClass::ALL.iter().enumerate() {
        let comma = if at + 1 < WordClass::ALL.len() {
            ","
        } else {
            ""
        };
        let _ = writeln!(
            out,
            "    {:?}: {}{comma}",
            class.name(),
            list(&mut words_of(*class))
        );
    }

    out.push_str("  },\n");
    let _ = writeln!(out, "  \"reserved\": {},", list(&mut reserved()));
    let _ = writeln!(out, "  \"types\": {},", list(&mut TYPES.iter().copied()));
    let _ = writeln!(
        out,
        "  \"cast_flags\": {},",
        list(&mut CAST_FLAGS.iter().map(|(name, _)| *name))
    );

    out.push_str("  \"directives\": {\n");

    for role in DirectiveRole::ALL {
        let _ = writeln!(
            out,
            "    {:?}: {},",
            role.name(),
            list(&mut directives_of(role))
        );
    }

    let _ = writeln!(
        out,
        "    \"other\": {}",
        list(
            &mut DIRECTIVES
                .iter()
                .filter(|d| d.role.is_none())
                .map(|d| d.name)
        )
    );

    out.push_str("  },\n");
    let _ = writeln!(
        out,
        "  \"here_string_languages\": {}",
        list(&mut LANGUAGE_TAGS.iter().copied())
    );

    out.push_str("}\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn named_directives_are_in_the_table() {
        for name in directive::ALL {
            assert!(DIRECTIVES.iter().any(|d| d.name == *name), "{name}");
        }

        assert_eq!(spelled::INSERT, "#insert");
    }

    #[test]
    fn directives_are_sorted_and_unique() {
        assert!(DIRECTIVES.windows(2).all(|w| w[0].name < w[1].name));
    }

    #[test]
    fn words_are_unique() {
        let mut names: Vec<_> = WORDS.iter().map(|w| w.name).collect();

        names.sort_unstable();
        assert!(names.windows(2).all(|w| w[0] != w[1]));
    }
}
