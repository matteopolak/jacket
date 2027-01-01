//! What bounds the real children of a trusted host, on every system that starts them.

use std::time::Duration;

/// How long a child may run.
pub(super) const LIMIT: Duration = Duration::from_secs(5);

/// How many bytes one run may read from its children.
pub(super) const OUTPUT_CAP: usize = 1 << 20;
