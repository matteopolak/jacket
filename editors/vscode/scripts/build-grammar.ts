// Writes syntaxes/jai.tmLanguage.json (and the word lists of ../nvim/syntax/jai.vim and ../emacs/jai-mode.el). The grammar is written here, in JavaScript, so the
// identifier and keyword patterns are spelled once and shared by the rules that need them.
//
//   node scripts/build-grammar.ts           # regenerate
//   node scripts/build-grammar.ts --check   # fail if the committed package.json, vim and emacs word lists are stale
// The grammar JSON itself is generated, not committed.
import { readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const output = join(root, "syntaxes", "jai.tmLanguage.json");

// Identifiers: ASCII letters, digits and `_`, plus any non-ASCII character (as jaic's lexer).
const ID_START = "A-Za-z_\\x{80}-\\x{10FFFF}";
const ID_CHAR = "A-Za-z0-9_\\x{80}-\\x{10FFFF}";
const ID = `[${ID_START}][${ID_CHAR}]*`;
// The flags of a here-string header (`,cr`, `,\%`). Atomic, so a terminator named `cr` is never
// split into the flag `,c` and the name `r`.
const HERE_FLAGS = `(?>(?:\\s*,\\s*(?:\\\\.|${ID}))*)`;
// Not inside a longer identifier: `\b` does not know about non-ASCII letters or `$`.
const B = `(?<![${ID_CHAR}$])`;
const E = `(?![${ID_CHAR}])`;
const words = (list: string[]) => `${B}(?:${list.join("|")})${E}`;
// A list of names before a declaration operator: `a, b :=`.
const namesThen = (op: string) => `(?=(?:\\s*,\\s*${ID})*\\s*${op})`;

// The word lists come from jaic (`crates/jaic-syntax/src/lexicon.rs`, written to editors/lexicon.json
// by `INSTA_UPDATE=always cargo test -p jaic --lib lexicon`); only how they are grouped is chosen here.
const lexicon: {
  words: Record<string, string[]>;
  reserved: string[];
  types: string[];
  cast_flags: string[];
  directives: Record<string, string[]>;
  here_string_languages: string[];
} = JSON.parse(readFileSync(join(root, "..", "lexicon.json"), "utf8"));

const CONTROL = [...lexicon.words.conditional, ...lexicon.words.repeat, ...lexicon.words.statement.filter((w) => w !== "using")];
const BUILTIN_TYPES = lexicon.types;
const BUILTIN_FUNCTIONS = lexicon.words.intrinsic;
const CAST_FLAGS = lexicon.cast_flags;

// Directives by role; anything else spelled `#name` is still a directive.
const IMPORT_DIRECTIVES = lexicon.directives.import;
const CONDITIONAL_DIRECTIVES = lexicon.directives.conditional;
const MODIFIER_DIRECTIVES = lexicon.directives.modifier;
const VALUE_DIRECTIVES = lexicon.directives.value;

// Here-strings whose terminator names a language: `#string WGSL` ... `WGSL` highlights the body
// as WGSL. The terminator is compared with `tags` ignoring case; any other terminator (END,
// DONE, ...) stays a plain string. `scopes` are the grammars included for the body, the first
// that exists winning where they overlap: VS Code's built-in ones, or for languages it does not
// ship, the usual scope of a grammar extension plus, where we have one, our own bundled grammar.
// `language` is the VS Code language ID the body gets (comments, brackets, snippets), written to
// package.json's `embeddedLanguages`; an ID no installed extension registers is ignored.
//
// The tags are the lexicon's `here_string_languages` (jailsp leaves these here-strings to the
// grammar; this script fails when the lists differ). Where the languages overlap, keep them in
// step with the playground's table (EMBEDDED_LANGUAGES in the portfolio's
// src/lib/jai/embedded-languages.ts).
const EMBEDDED_LANGUAGES = [
  { tags: ["WGSL"], name: "wgsl", scopes: ["source.wgsl", "source.wgsl.jai-embedded"], language: "wgsl" },
  { tags: ["GLSL", "VERT", "FRAG", "COMP", "GEOM", "TESC", "TESE"], name: "glsl", scopes: ["source.glsl"], language: "glsl" },
  { tags: ["HLSL"], name: "hlsl", scopes: ["source.hlsl"], language: "hlsl" },
  { tags: ["MSL", "METAL"], name: "metal", scopes: ["source.metal"], language: "metal" },
  { tags: ["SQL"], name: "sql", scopes: ["source.sql"], language: "sql" },
  { tags: ["JSON"], name: "json", scopes: ["source.json"], language: "json" },
  { tags: ["HTML"], name: "html", scopes: ["text.html.basic"], language: "html" },
  { tags: ["CSS"], name: "css", scopes: ["source.css"], language: "css" },
  { tags: ["JS", "JAVASCRIPT"], name: "javascript", scopes: ["source.js"], language: "javascript" },
  { tags: ["TS", "TYPESCRIPT"], name: "typescript", scopes: ["source.ts"], language: "typescript" },
  { tags: ["PY", "PYTHON"], name: "python", scopes: ["source.python"], language: "python" },
  { tags: ["SH", "BASH", "SHELL"], name: "shellscript", scopes: ["source.shell"], language: "shellscript" },
  { tags: ["C"], name: "c", scopes: ["source.c"], language: "c" },
  { tags: ["CPP"], name: "cpp", scopes: ["source.cpp"], language: "cpp" },
  { tags: ["OBJC"], name: "objc", scopes: ["source.objc"], language: "objective-c" },
  { tags: ["RS", "RUST"], name: "rust", scopes: ["source.rust"], language: "rust" },
  { tags: ["XML"], name: "xml", scopes: ["text.xml"], language: "xml" },
  { tags: ["YAML", "YML"], name: "yaml", scopes: ["source.yaml"], language: "yaml" },
  { tags: ["TOML"], name: "toml", scopes: ["source.toml", "source.toml.jai-settings"], language: "toml" },
  { tags: ["MD", "MARKDOWN"], name: "markdown", scopes: ["text.html.markdown"], language: "markdown" },
  { tags: ["LUA"], name: "lua", scopes: ["source.lua"], language: "lua" },
  { tags: ["JAI"], name: "jai", scopes: ["source.jai"], language: "jai" },
];

// The lexicon's tags must all have a rule here, or jailsp would leave a body to a grammar that
// does not highlight it (or the reverse).
{
  const theirs = lexicon.here_string_languages.toSorted();
  const ours = EMBEDDED_LANGUAGES.flatMap((l) => l.tags).toSorted();
  if (theirs.join() !== ours.join()) {
    console.error(`here_string_languages in lexicon.json differs from EMBEDDED_LANGUAGES:\n  lexicon: ${theirs.join(" ")}\n  here: ${ours.join(" ")}`);
    process.exit(1);
  }
}

// `#string,cr TAG` with TAG naming a language. The outer rule looks ahead to capture the tag for
// its end pattern; the inner rule takes the header and then *continues while* a line does not
// start with the tag, so an embedded construct left open (an unclosed `/*`) cannot run past the
// terminator. The rest of the header line is not part of the body, as in the lexer.
function embeddedHereString({ tags, name, scopes }: { tags: string[]; name: string; scopes: string[] }) {
  const flags = HERE_FLAGS;
  return {
    name: `meta.here-string.${name}.jai`,
    begin: `(?=#string${flags}\\s*((?i:${tags.join("|")}))(?![${ID_CHAR}]))`,
    end: `^[ \\t]*(\\1)(?![${ID_CHAR}])`,
    endCaptures: { 1: { name: "entity.name.tag.here-string.jai" } },
    patterns: [
      {
        begin: `\\G(#string)(${flags})\\s*(${ID})(.*)`,
        beginCaptures: {
          1: { name: "keyword.other.directive.here-string.jai" },
          2: { name: "storage.modifier.here-string.jai" },
          3: { name: "entity.name.tag.here-string.jai" },
          4: { name: "string.unquoted.here-string.body.jai" },
        },
        while: `^(?![ \\t]*\\3(?![${ID_CHAR}]))`,
        contentName: `meta.embedded.block.${name}`,
        patterns: scopes.map((scope: string) => ({ include: scope })),
      },
    ],
  };
}

// `<lead> *[..] Type`: the type named after a declaration's colon or a procedure's arrow.
function typeAfter(lead: string, leadScope: string) {
  return {
    match: `${lead}\\s*((?:\\*\\s*|\\[[^\\]\\n]*\\]\\s*)*)(?:(\\$)(${ID})|(${ID}))?`,
    captures: {
      1: { name: leadScope },
      2: { patterns: [{ include: "#type-prefix" }] },
      3: { name: "punctuation.definition.polymorph.jai" },
      4: { name: "entity.name.type.parameter.jai" },
      5: {
        patterns: [
          { include: "#keyword" },
          { name: "entity.name.type.jai", match: ".+" },
        ],
      },
    },
  };
}

const grammar = {
  $schema: "https://raw.githubusercontent.com/martinring/tmlanguage/master/tmlanguage.json",
  name: "Jai",
  scopeName: "source.jai",
  fileTypes: ["jai"],
  patterns: [{ include: "#code" }],
  repository: {
    code: {
      patterns: [
        { include: "#comments" },
        { include: "#here-string" },
        { include: "#char" },
        { include: "#string" },
        { include: "#note" },
        { include: "#directive" },
        { include: "#number" },
        { include: "#for-header" },
        { include: "#procedure-declaration" },
        { include: "#type-declaration" },
        { include: "#declaration" },
        { include: "#type-annotation" },
        { include: "#return-type" },
        { include: "#keyword" },
        { include: "#polymorph" },
        { include: "#call" },
        { include: "#member" },
        { include: "#operator" },
        { include: "#punctuation" },
      ],
    },

    comments: {
      patterns: [
        { include: "#block-comment" },
        // A run of whole-line comments is one rule, so the doc-comment injection grammar
        // (syntaxes/jai-doc-comments.tmLanguage.json) can keep state across its lines: a fenced
        // code block spans several `//` lines. It adds no styling of its own.
        {
          name: "meta.comment-run.jai",
          begin: "^(?=[ \\t]*//)",
          end: "^(?![ \\t]*//)",
          patterns: [{ include: "#line-comment" }],
        },
        { include: "#line-comment" },
      ],
    },
    "line-comment": {
      name: "comment.line.double-slash.jai",
      begin: "//",
      beginCaptures: { 0: { name: "punctuation.definition.comment.jai" } },
      end: "$",
    },
    // Block comments nest: `/* a /* b */ still a comment */`.
    "block-comment": {
      name: "comment.block.jai",
      begin: "/\\*",
      beginCaptures: { 0: { name: "punctuation.definition.comment.begin.jai" } },
      end: "\\*/",
      endCaptures: { 0: { name: "punctuation.definition.comment.end.jai" } },
      patterns: [{ include: "#block-comment" }],
    },

    "here-string": {
      patterns: [
        ...EMBEDDED_LANGUAGES.map(embeddedHereString),
        { include: "#plain-here-string" },
        { include: "#here-string-header" },
      ],
    },
    // `#string` and its flags with the terminator on a later line (the line ends, or a comment
    // follows). TextMate matches one line at a time, so it cannot read the name from a later line:
    // only the header is scoped here and the body is left as ordinary code.
    "here-string-header": {
      match: `(#string)(${HERE_FLAGS})(?=\\s*(?:$|//|/\\*))`,
      captures: {
        1: { name: "keyword.other.directive.here-string.jai" },
        2: { name: "storage.modifier.here-string.jai" },
      },
    },
    // `#string TAG` (flags such as `,cr` or `,\%` allowed) up to a line that starts with TAG.
    // The rest of the opening line is not code: the body starts on the next line.
    "plain-here-string": {
      name: "string.unquoted.here-string.jai",
      begin: `(#string)(${HERE_FLAGS})\\s*(${ID})`,
      beginCaptures: {
        1: { name: "keyword.other.directive.here-string.jai" },
        2: { name: "storage.modifier.here-string.jai" },
        3: { name: "entity.name.tag.here-string.jai" },
      },
      end: `^\\s*(\\3)(?![${ID_CHAR}])`,
      endCaptures: { 1: { name: "entity.name.tag.here-string.jai" } },
      contentName: "string.unquoted.here-string.body.jai",
    },

    char: {
      match: `(#char)\\s*("(?:[^"\\\\]|\\\\.)*")`,
      captures: {
        1: { name: "keyword.other.directive.char.jai" },
        2: { name: "string.quoted.double.char.jai", patterns: [{ include: "#escape" }] },
      },
    },

    // Strings may span lines.
    string: {
      name: "string.quoted.double.jai",
      begin: '"',
      beginCaptures: { 0: { name: "punctuation.definition.string.begin.jai" } },
      end: '"',
      endCaptures: { 0: { name: "punctuation.definition.string.end.jai" } },
      patterns: [{ include: "#escape" }],
    },
    escape: {
      patterns: [
        {
          name: "constant.character.escape.jai",
          match: "\\\\(?:[nrt0eabfv%\\\\\"'\\n]|x[0-9A-Fa-f]{2}|d[0-9]{3}|u[0-9A-Fa-f]{4}|U[0-9A-Fa-f]{8})",
        },
        { name: "invalid.illegal.unknown-escape.jai", match: "\\\\." },
      ],
    },

    // `@note` and `@"note"` attach to declarations.
    note: {
      name: "storage.modifier.note.jai",
      match: `@(?:${ID}|"(?:[^"\\\\]|\\\\.)*")`,
    },

    directive: {
      patterns: [
        {
          name: "keyword.control.import.directive.jai",
          match: `#(?:${IMPORT_DIRECTIVES.join("|")})${E}`,
        },
        {
          name: "keyword.control.conditional.directive.jai",
          match: `#(?:${CONDITIONAL_DIRECTIVES.join("|")})${E}`,
        },
        {
          name: "storage.modifier.directive.jai",
          match: `#(?:${MODIFIER_DIRECTIVES.join("|")})${E}`,
        },
        {
          name: "support.constant.directive.jai",
          match: `#(?:${VALUE_DIRECTIVES.join("|")})${E}`,
        },
        { name: "keyword.other.directive.jai", match: `#${ID}` },
      ],
    },

    number: {
      patterns: [
        { name: "constant.numeric.integer.hexadecimal.jai", match: `${B}0[xX][0-9A-Fa-f_]+${E}` },
        { name: "constant.numeric.integer.binary.jai", match: `${B}0[bB][01_]+${E}` },
        // `0h` spells a float by its bit pattern.
        { name: "constant.numeric.float.hexadecimal.jai", match: `${B}0[hH][0-9A-Fa-f_]+${E}` },
        // `1.5`, `1.`, `1e9`, `1_000.25e-3`, `.5`; not the `1` of `1..2` or `1.foo`.
        {
          name: "constant.numeric.float.decimal.jai",
          match: `${B}(?:[0-9][0-9_]*(?:\\.(?!\\.)(?![${ID_START}])[0-9_]*)(?:[eE][+-]?[0-9][0-9_]*)?|[0-9][0-9_]*[eE][+-]?[0-9][0-9_]*)${E}`,
        },
        { name: "constant.numeric.float.decimal.jai", match: `(?<![${ID_CHAR}.)\\]])\\.[0-9][0-9_]*(?:[eE][+-]?[0-9][0-9_]*)?${E}` },
        { name: "constant.numeric.integer.decimal.jai", match: `${B}[0-9][0-9_]*${E}` },
      ],
    },

    // `for x: xs`, `for <*x, i: xs`: the loop variables, so the `:` is not a type annotation.
    "for-header": {
      match: `${B}(for)${E}(?:\\s*(<))?(?:\\s*(\\*))?(?:\\s*(${ID})\\s*(?:(,)\\s*(${ID})\\s*)?(:)(?![:=]))?`,
      captures: {
        1: { name: "keyword.control.loop.jai" },
        2: { name: "keyword.operator.reverse.jai" },
        3: { name: "keyword.operator.pointer.jai" },
        4: { name: "variable.other.declaration.jai" },
        5: { name: "punctuation.separator.comma.jai" },
        6: { name: "variable.other.declaration.jai" },
        7: { name: "punctuation.separator.colon.jai" },
      },
    },

    // `name :: (args) -> ret {`, `name :: inline (...)`. A parenthesised constant
    // (`N :: (A + B) * 2;`) is told apart by what follows the closing parenthesis.
    "procedure-declaration": {
      match: `(${ID})\\s*(::)\\s*(?=(?:(?:inline|no_inline)\\s+)?\\((?:[^()]|\\((?:[^()]|\\([^()]*\\))*\\))*\\)\\s*(?:->|\\{|#|@|$|//|/\\*))`,
      captures: {
        1: { name: "entity.name.function.jai" },
        2: { name: "keyword.operator.declaration.constant.jai" },
      },
    },

    // `Name :: struct`, `Name :: enum u8`, `Name :: #type (...)`.
    "type-declaration": {
      match: `(${ID})\\s*(::)\\s*(?=(?:struct|union|enum|enum_flags)${E}|#type${E})`,
      captures: {
        1: { name: "entity.name.type.jai" },
        2: { name: "keyword.operator.declaration.constant.jai" },
      },
    },

    // Names declared with `::`, `:=` or `: Type`, one or several (`a, b := f();`).
    declaration: {
      patterns: [
        { name: "variable.other.constant.declaration.jai", match: `${B}(?!(?:${CONTROL.join("|")}|using)${E})${ID}${namesThen("::")}` },
        { name: "variable.other.declaration.jai", match: `${B}(?!(?:${CONTROL.join("|")}|using)${E})${ID}${namesThen(":=")}` },
        // A typed constant, `N : u32 : 5`. Types holding parens or colons (procedure types) fall through.
        { name: "variable.other.constant.declaration.jai", match: `${B}(?!(?:${CONTROL.join("|")}|using)${E})${ID}${namesThen(":(?![:=])[^:=;,(){}\\n]+:(?![:=])")}` },
        { name: "variable.other.declaration.jai", match: `${B}(?!(?:${CONTROL.join("|")}|using)${E})${ID}${namesThen(":(?![:=])")}` },
      ],
    },

    // `: Type`, `: *[..] Type`, `: $T`: the type named after a declaration's colon.
    "type-annotation": typeAfter("(:)(?![:=])", "punctuation.separator.colon.jai"),
    // `-> Type`: the (first) return type.
    // Not a named result (`-> ok: bool`), whose name the declaration rule takes.
    "return-type": typeAfter(`(->)(?!\\s*${ID}\\s*:(?![:=]))`, "keyword.operator.arrow.jai"),
    "type-prefix": {
      patterns: [{ name: "keyword.operator.pointer.jai", match: "\\*" }, { include: "#code" }],
    },

    keyword: {
      patterns: [
        { name: "keyword.control.jai", match: words(CONTROL) },
        { name: "keyword.other.using.jai", match: words(["using"]) },
        {
          // `cast(T) x`, `cast,no_check(T) x`, `xx x`, `xx,trunc x`.
          match: `${B}(cast|xx)${E}((?:\\s*,\\s*(?:${CAST_FLAGS.join("|")})${E})*)`,
          captures: {
            1: { name: "keyword.operator.cast.jai" },
            2: { name: "storage.modifier.cast.jai" },
          },
        },
        {
          // `x >>,logical 1`, `x >>=,logical 1`.
          match: `(?<=>>|>>=)\\s*,\\s*(logical)${E}`,
          captures: { 1: { name: "storage.modifier.shift.jai" } },
        },
        { name: "storage.type.jai", match: words(["struct", "union", "enum", "enum_flags"]) },
        { name: "storage.type.function.operator.jai", match: words(["operator"]) },
        { name: "storage.modifier.jai", match: words(["inline", "no_inline", "interface"]) },
        { name: "variable.language.it.jai", match: words(["it", "it_index"]) },
        { name: "variable.language.context.jai", match: words(["context"]) },
        { name: "constant.language.jai", match: words(["null", "true", "false"]) },
        { name: "support.type.builtin.jai", match: words(BUILTIN_TYPES) },
        { name: "support.function.builtin.jai", match: `${words(BUILTIN_FUNCTIONS)}(?=\\s*\\()` },
      ],
    },

    // `$T` introduces a type variable, `$$x` a value that is baked when constant.
    polymorph: {
      patterns: [
        {
          match: `(\\$\\$)(${ID})`,
          captures: {
            1: { name: "punctuation.definition.polymorph.jai" },
            2: { name: "variable.parameter.baked.jai" },
          },
        },
        {
          match: `(\\$)(${ID})`,
          captures: {
            1: { name: "punctuation.definition.polymorph.jai" },
            2: { name: "entity.name.type.parameter.jai" },
          },
        },
      ],
    },

    call: {
      match: `(${ID})(?=\\s*\\()`,
      captures: { 1: { name: "entity.name.function.call.jai" } },
    },

    // `.member`, `.ENUM_VALUE`; `.{` and `.[` literals are punctuation.
    member: {
      match: `(\\.)(${ID})`,
      captures: {
        1: { name: "punctuation.accessor.jai" },
        2: { name: "variable.other.member.jai" },
      },
    },

    operator: {
      patterns: [
        { name: "constant.language.uninitialized.jai", match: "---" },
        { name: "keyword.operator.declaration.constant.jai", match: "::" },
        { name: "keyword.operator.declaration.jai", match: ":=" },
        { name: "keyword.operator.arrow.jai", match: "->|=>" },
        { name: "keyword.operator.range.jai", match: "\\.\\." },
        { name: "keyword.operator.dereference.jai", match: "\\.\\*" },
        { name: "keyword.operator.backtick.jai", match: "`" },
        { name: "keyword.operator.comparison.jai", match: "==|!=|<=|>=" },
        { name: "keyword.operator.logical.jai", match: "&&|\\|\\||!" },
        { name: "keyword.operator.assignment.compound.jai", match: "(?:<<<|>>>|<<|>>|[-+*/%&|^~])=" },
        { name: "keyword.operator.bitwise.shift.jai", match: "<<<|>>>|<<|>>" },
        { name: "keyword.operator.comparison.jai", match: "<|>" },
        { name: "keyword.operator.assignment.jai", match: "=" },
        { name: "keyword.operator.arithmetic.jai", match: "[-+*/%]" },
        { name: "keyword.operator.bitwise.jai", match: "[&|^~]" },
      ],
    },

    punctuation: {
      patterns: [
        { name: "punctuation.terminator.statement.jai", match: ";" },
        { name: "punctuation.separator.comma.jai", match: "," },
        { name: "punctuation.separator.colon.jai", match: ":" },
        { name: "punctuation.accessor.jai", match: "\\." },
      ],
    },
  },
};

// package.json maps each embedded body's scope to its language ID.
const manifestPath = join(root, "package.json");
const manifestText = readFileSync(manifestPath, "utf8");
const manifest = JSON.parse(manifestText);
manifest.contributes.grammars.find((g: { scopeName: string }) => g.scopeName === "source.jai").embeddedLanguages = Object.fromEntries(
  EMBEDDED_LANGUAGES.map(({ name, language }) => [`meta.embedded.block.${name}`, language]),
);
const manifestOut = JSON.stringify(manifest, null, 2) + "\n";

const text = JSON.stringify(grammar, null, 2) + "\n";

// Neovim's fallback syntax file takes the same word lists between its GENERATED markers.
const vimPath = join(root, "..", "nvim", "syntax", "jai.vim");
const vimText = readFileSync(vimPath, "utf8");
const vimWords = (group: string, list: string[]) => `syn keyword ${group} ${list.join(" ")}`;
const vimAlternatives = (list: string[]) => list.join("\\|");
const generated = [
  vimWords("jaiConditional", lexicon.words.conditional),
  vimWords("jaiRepeat", lexicon.words.repeat),
  vimWords("jaiStatement", lexicon.words.statement),
  vimWords("jaiKeyword", lexicon.words.declaration),
  vimWords("jaiOperator", lexicon.words.operator),
  `syn match jaiCastFlag +\\%(\\<\\%(${vimAlternatives(lexicon.words.operator)}\\)\\>\\s*\\)\\@<=,\\s*\\%(${vimAlternatives(CAST_FLAGS)}\\)\\>+`,
  `syn match jaiCastFlag +\\%(>>=\\=\\s*\\)\\@<=,\\s*logical\\>+`,
  vimWords("jaiBoolean", lexicon.words.boolean),
  vimWords("jaiConstant", lexicon.words.constant),
  vimWords("jaiBuiltin", lexicon.words.variable),
  vimWords("jaiType", BUILTIN_TYPES),
  `syn match jaiBuiltinFunc +\\<\\%(${vimAlternatives(BUILTIN_FUNCTIONS)}\\)\\>\\ze\\s*(+`,
  "",
  "\" #import and friends, conditional directives, modifiers, and any other #name.",
  "syn match jaiDirective +#\\h\\w*+",
  `syn match jaiInclude +#\\%(${vimAlternatives(IMPORT_DIRECTIVES)}\\)\\>+`,
  `syn match jaiPreCondit +#\\%(${vimAlternatives(CONDITIONAL_DIRECTIVES)}\\)\\>+`,
  `syn match jaiRun +#\\%(${vimAlternatives(lexicon.directives.run)}\\)\\>+`,
  `syn match jaiSpecialDirective +#\\%(${vimAlternatives(VALUE_DIRECTIVES)}\\)\\>+`,
].join("\n");
const vimBegin = '" BEGIN GENERATED (editors/vscode/scripts/build-grammar.ts, from editors/lexicon.json)\n';
const vimEnd = '\n" END GENERATED';
const vimStart = vimText.indexOf(vimBegin);
const vimStop = vimText.indexOf(vimEnd);
if (vimStart < 0 || vimStop < vimStart) {
  console.error("nvim/syntax/jai.vim lost its GENERATED markers");
  process.exit(1);
}
const vimOut = vimText.slice(0, vimStart + vimBegin.length) + generated + vimText.slice(vimStop);

// Emacs's major mode takes the word lists between the GENERATED markers of jai-mode.el.
const elispPath = join(root, "..", "emacs", "jai-mode.el");
const elispText = readFileSync(elispPath, "utf8");
const elispList = (name: string, doc: string, list: string[]) =>
  `(defconst ${name}\n  '(${list.map((w) => JSON.stringify(w)).join(" ")})\n  "${doc}")`;
const elispGenerated = [
  elispList("jai--control-words", "Control flow and statement keywords.", [...lexicon.words.conditional, ...lexicon.words.repeat, ...lexicon.words.statement]),
  elispList("jai--declaration-words", "Keywords that start a type or procedure modifier.", lexicon.words.declaration),
  elispList("jai--operator-words", "Operators written as words.", lexicon.words.operator),
  elispList("jai--constant-words", "Literal constants.", [...lexicon.words.boolean, ...lexicon.words.constant]),
  elispList("jai--variable-words", "Names the compiler gives to the implicit variables.", lexicon.words.variable),
  elispList("jai--type-words", "Built-in types.", BUILTIN_TYPES),
  elispList("jai--intrinsic-words", "Built-in procedures.", BUILTIN_FUNCTIONS),
  elispList("jai--cast-flags", "Flags after `cast,` and `xx,`.", CAST_FLAGS),
].join("\n\n");
const elispBegin = ";; BEGIN GENERATED (editors/vscode/scripts/build-grammar.ts, from editors/lexicon.json)\n";
const elispEnd = "\n;; END GENERATED";
const elispStart = elispText.indexOf(elispBegin);
const elispStop = elispText.indexOf(elispEnd);
if (elispStart < 0 || elispStop < elispStart) {
  console.error("emacs/jai-mode.el lost its GENERATED markers");
  process.exit(1);
}
const elispOut = elispText.slice(0, elispStart + elispBegin.length) + elispGenerated + elispText.slice(elispStop);

if (process.argv.includes("--check")) {
  if (manifestText !== manifestOut) {
    console.error("package.json's embeddedLanguages are stale: run `node scripts/build-grammar.ts`");
    process.exit(1);
  }
  if (vimText !== vimOut) {
    console.error("nvim/syntax/jai.vim's generated word lists are stale: run `node scripts/build-grammar.ts`");
    process.exit(1);
  }
  if (elispText !== elispOut) {
    console.error("emacs/jai-mode.el's generated word lists are stale: run `node scripts/build-grammar.ts`");
    process.exit(1);
  }
} else {
  writeFileSync(output, text);
  writeFileSync(elispPath, elispOut);
  writeFileSync(manifestPath, manifestOut);
  writeFileSync(vimPath, vimOut);
}
