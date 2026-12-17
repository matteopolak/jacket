//! Rules about what code means, answered from what the checker recorded: whether a name is
//! used, whether a declaration can be reached. They run behind a level gate (`LintSet`) so a
//! compile with them allowed does none of their work.
mod finding;
pub mod recorded;
pub mod render;
pub mod rules;
mod run;
mod set;
pub mod site;
mod state;

pub use finding::Finding;
pub use recorded::Recorded;
pub use run::{check, enable, judge_suppressions, render_lint};
pub use set::LintSet;
pub use site::{ProcSite, Site, header_is_poly};
pub use state::State;
