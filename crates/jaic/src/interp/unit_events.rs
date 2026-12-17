//! What compile-time code did that a cached module could not replay, for the module cache's
//! detector ([module cache](../../../../docs/maintainers/compiler/module-cache.md#detection)). The interpreter
//! records each kind at the place it happens; the compiler drains the events after a run and
//! attributes them to the module the run belongs to (`sema::cache_report`).

use crate::ir::ForeignId;

/// Something a run did that makes its module uncacheable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnitEvent {
    /// A foreign call outside the pure allow-list (`is_pure_foreign`).
    HostCall(ForeignId),
    /// A `Compiler` operation that changes state or waits (`Operation::is_effect`), by name.
    CompilerApi(&'static str),
    /// A syntax tree or type was handed to compile-time code (`compiler_get_nodes`, `get_code`).
    CodeExport,
}

/// Foreign procedures whose result depends only on their arguments and the program's memory:
/// memory, strings and math. Anything else may read or change the world outside the compiler.
pub fn is_pure_foreign(symbol: &str) -> bool {
    matches!(
        symbol,
        "malloc"
            | "calloc"
            | "realloc"
            | "free"
            | "posix_memalign"
            | "aligned_alloc"
            | "memcpy"
            | "memmove"
            | "memset"
            | "memcmp"
            | "memchr"
            | "strlen"
            | "strcmp"
            | "strncmp"
            | "strchr"
            | "strrchr"
            | "strstr"
            | "sin"
            | "cos"
            | "tan"
            | "asin"
            | "acos"
            | "atan"
            | "atan2"
            | "sinh"
            | "cosh"
            | "tanh"
            | "sqrt"
            | "cbrt"
            | "pow"
            | "exp"
            | "exp2"
            | "log"
            | "log2"
            | "log10"
            | "floor"
            | "ceil"
            | "round"
            | "trunc"
            | "fabs"
            | "fmod"
            | "sinf"
            | "cosf"
            | "tanf"
            | "sqrtf"
            | "powf"
            | "expf"
            | "logf"
            | "floorf"
            | "ceilf"
            | "fabsf"
            | "fmodf"
    )
}

/// The events of the run in progress, newest last, with each foreign procedure noted once.
#[derive(Default)]
pub struct UnitEvents {
    events: Vec<UnitEvent>,
    /// Foreign procedures already noted since the last drain, by `ForeignId`.
    noted: Vec<bool>,
    /// Every event noted since the run began, whatever was drained: what tells a run that noted
    /// none from one that did.
    ever: u64,
}

impl UnitEvents {
    /// Notes a call of a foreign procedure that is not pure, once per drain.
    pub fn host_call(&mut self, id: ForeignId) {
        let i = id.0 as usize;

        if self.noted.len() <= i {
            self.noted.resize(i + 1, false);
        }

        if !std::mem::replace(&mut self.noted[i], true) {
            self.ever += 1;
            self.events.push(UnitEvent::HostCall(id));
        }
    }

    pub fn compiler_api(&mut self, operation: &'static str) {
        self.push_once(UnitEvent::CompilerApi(operation));
    }

    pub fn code_export(&mut self) {
        self.push_once(UnitEvent::CodeExport);
    }

    fn push_once(&mut self, event: UnitEvent) {
        self.ever += 1;

        if !self.events.contains(&event) {
            self.events.push(event);
        }
    }

    /// Sets aside what an enclosing run has noted, so a run started inside it notes its own
    /// events only. Give the result to [`UnitEvents::leave`] when the inner run is over.
    #[must_use]
    pub fn enter(&mut self) -> UnitEvents {
        let ever = self.ever;
        let outer = std::mem::take(self);

        self.ever = ever;
        outer
    }

    /// How many events were noted so far, drained or not.
    pub fn noted_so_far(&self) -> u64 {
        self.ever
    }

    /// Puts back what [`UnitEvents::enter`] set aside. The inner run's events must have been
    /// drained by now.
    pub fn leave(&mut self, outer: UnitEvents) {
        let ever = self.ever;

        *self = outer;
        self.ever = ever;
    }

    /// Takes the events noted so far; later calls are noted again.
    pub fn drain(&mut self) -> Vec<UnitEvent> {
        self.noted.iter_mut().for_each(|n| *n = false);
        std::mem::take(&mut self.events)
    }
}
