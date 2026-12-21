//! Bounded source analysis shared by native LSP and the actual WebAssembly bridge.
mod analysis;
mod asm;
mod auto_import;
mod call_snippets;
mod closing_hints;
mod compile_costs;
mod completion_wire;
mod config;
mod dependencies;
mod doc_view;
pub(crate) use jaic::docs;
mod document;
mod exports;
pub(crate) mod features;
pub(crate) mod format;
mod formatting;
pub mod framing;
mod hierarchy;
pub(crate) mod hover;
mod interpolation;
#[cfg(unix)]
pub mod large_alloc;
mod lexical_recovery;
pub mod lints;
pub mod manifest;
mod memory;
mod minimal_edits;
mod model;
mod module_arguments;
mod modules;
mod named_arguments;
pub mod pacing;
mod path_completion;
mod polymorphs;
mod position;
mod project;
mod protocol;
mod refactor;
pub mod region;
mod run_lenses;
mod scope_directive;
mod selection;
mod semantic;
#[cfg(not(target_arch = "wasm32"))]
pub mod services;
mod session;
mod struct_literal;
mod suggestion_fixes;
mod test_lenses;
mod type_hierarchy;
#[cfg(windows)]
pub mod windows_alloc;

pub use call_snippets::CallSnippets;
pub use document::{DocumentUri, TextChange, VirtualSources};
pub use manifest::dependencies::{
    Request as DependencyRequest, Source as DependencySource, Standing as DependencyStanding,
};
pub use model::{
    CallHierarchyCall, CallHierarchyItem, CodeAction, CodeLens, Command, CompletionData,
    CompletionItem, CompletionKind, CompletionList, Diagnostic, DiagnosticCode, DiagnosticSeverity,
    DocumentSymbol, Expansion, FoldingRange, Hover, InlayHint, InlayHintKind, Location,
    MarkupContent, MarkupKind, RelatedInformation, SelectionRange, SemanticToken,
    SemanticTokenKind, SignatureHelp, SignatureInformation, SnippetEdit, SymbolInformation,
    SymbolKind, TextEdit, TypeHierarchyItem,
};
pub use position::{Position, Range};
pub use protocol::{
    JsonSession, ProtocolError, RequestId, UpdateAvailable, current_step, message_too_large,
    oversized_replies,
};
pub use semantic::{
    CompileKind, CompileRecord, CompileWork, DeclarationFallback, DeclarationFallbacks,
    ProgramReads, TextWork,
};
pub use semantic::{Environment, SemanticAnalysisContext, SemanticCoverage, SemanticPath};
pub use session::{Session, Stage, verify_relexing};

const MIB: usize = 1024 * 1024;

/// Safety caps, not working limits: a document or message past one is refused and the user is
/// told, and the server itself never stops for it. The defaults are far above any source file
/// (generated bindings of several MiB are routine); `Limits::browser` is for the playground, which
/// shares one wasm heap with the page.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// Most documents open at once, `jacket.toml` files included.
    pub documents: usize,
    /// Largest text of one open document.
    pub document_bytes: usize,
    /// Total of every open document's text and URI.
    pub workspace_bytes: usize,
    /// Largest incoming JSON message.
    pub message_bytes: usize,
    /// Largest total of the messages sent in answer to one message.
    pub output_bytes: usize,
    /// Most tokens in one document; past it the document gets no syntax navigation.
    pub tokens: usize,
    /// The deepest bracket nesting plus the longest run of prefix operators a document may have
    /// before it is left unparsed (its tokens are still kept).
    pub recursive_tokens: usize,
    /// Most results of one workspace-symbol query.
    pub symbols: usize,
    /// Most items of one completion list. A list cut short is marked incomplete, so the editor
    /// asks again as more is typed; every item costs time to describe and send.
    pub completions: usize,
    /// Declarations recorded per document for navigation (symbols, rename, highlights).
    pub rows: usize,
    /// Most changes in one `didChange`.
    pub edits: usize,
    /// How many cancelled and completed request ids are remembered; 0 remembers none, so a
    /// cancellation arriving before its request is ignored.
    pub cancelled_requests: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            documents: 512,
            document_bytes: 32 * MIB,
            workspace_bytes: 256 * MIB,
            message_bytes: 64 * MIB,
            output_bytes: 128 * MIB,
            tokens: 64_000_000,
            recursive_tokens: 96,
            symbols: 1024,
            completions: 200,
            rows: 4_000_000,
            edits: 4096,
            cancelled_requests: 128,
        }
    }
}

impl Limits {
    /// Smaller caps for the browser build.
    pub fn browser() -> Self {
        Self {
            documents: 64,
            document_bytes: 4 * MIB,
            workspace_bytes: 32 * MIB,
            message_bytes: 16 * MIB,
            output_bytes: 32 * MIB,
            tokens: 4_000_000,
            rows: 500_000,
            ..Self::default()
        }
    }
}

/// Why the session refused a change: a malformed input, a limit, or a document in the wrong state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// The text says why the URI is not accepted.
    Uri(&'static str),
    /// The text says why the position is not valid.
    Position(&'static str),
    /// The text says which limit was exceeded.
    Limit(&'static str),
    MissingDocument,
    AlreadyOpen,
    StaleVersion,
    /// The text says why the edit is not valid.
    InvalidEdit(&'static str),
    /// The check a diagnostics pull needs was stopped, failed or deferred; asking again
    /// after newer input has settled gives the answer.
    CheckUnavailable,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let text = match self {
            Self::Uri(t) | Self::Position(t) | Self::Limit(t) | Self::InvalidEdit(t) => *t,
            Self::MissingDocument => "document is not open in this session",
            Self::AlreadyOpen => "document is already open",
            Self::StaleVersion => "document version must strictly increase",
            Self::CheckUnavailable => "the check did not finish",
        };
        f.write_str(text)
    }
}

impl std::error::Error for Error {
}

/// `macro` marks a procedure declared `#expand`; `documentation` marks code in a comment's Jai
/// code block; `deprecated` marks a use of something marked `#deprecated`; `test` marks a `@test`
/// or `@bench` note.
pub const TOKEN_MODIFIERS: &[&str] = &[
    "declaration",
    "readonly",
    "macro",
    "documentation",
    "deprecated",
    "test",
];

/// Hand the pages a compile freed back to the system: `large_alloc` on Unix, mimalloc on Windows.
pub fn release_free_memory() {
    #[cfg(unix)]
    large_alloc::release_free_memory();
    #[cfg(windows)]
    windows_alloc::release_free_memory();
}
