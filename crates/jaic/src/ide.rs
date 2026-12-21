//! Facts for editors. While `Compiler::ed` records, checking records what each identifier of the
//! user's files names and its type, and the extent of block and procedure scopes. The queries
//! below answer hover (`ide_hover`), completion (`ide_visible`, `ide_members`) and member
//! receivers (`ide_receiver`) from those facts and the compiler's scopes.
mod audit;
mod completion;
mod declarations;
pub(crate) use self::declarations::FailedIndex;
pub use self::declarations::{DeclarationEdit, DeclarationRefused, DeclarationsEdited};
mod definition;
mod describe;
mod doc_site;
mod editor;
mod facts;
mod hover;
pub mod interval;
pub mod lifetimes;
pub mod lint_compile;
pub mod marks;
mod member_notes;
pub mod meta;
mod never_returns;
pub mod note_readers;
mod owned;
mod position_index;
pub use self::note_readers::{NoteReader, share_note_reads};
mod polymorphs;
pub use self::polymorphs::{IdePolymorph, IdeSpecialization};
pub(crate) mod rebase;
pub use self::rebase::RebaseRefused;
mod ran;
mod recorder;
mod replace;
mod snapshot;
pub use self::replace::{EditParse, Refused, Replaced};
mod recording;
mod references_out;
pub use self::references_out::{StdlibReference, references_json_lines};
mod sketch;
mod span_index;
pub use self::span_index::Found;
mod values;
#[cfg(feature = "testing")]
pub mod verify;

pub use self::editor::Editor;
pub(crate) use self::editor::StmtRecovery;
pub use self::facts::{
    CompileTimeReach, IdeCall, IdeCast, IdeExprFact, IdeFacts, IdeFieldSite, IdeHover, IdeKind,
    IdeLayout, IdeName, IdeOperatorHome, IdeReceiver, IdeRef, IdeRoot, IdeWhat, SketchMark,
    SketchRun,
};
pub(crate) use self::member_notes::for_header_types;
pub use self::owned::{Contributions, Directive, OwnedLog, Owner};
pub(crate) use self::recorder::Recorder;
pub(crate) use self::values::{AInfo, Narrowing};
