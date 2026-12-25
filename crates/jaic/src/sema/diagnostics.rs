//! What this compile has to report besides its first error: warnings, the reasons deferred items
//! failed, and what each declaration was found to depend on.
use std::sync::Arc;

use crate::diagnostics::Diagnostic;
use crate::fxhash::HashMap;
use crate::sema::dependencies;

/// An operator that nothing in reach declares for its operands.
#[derive(PartialEq, Eq, Hash)]
pub(in crate::sema) struct MissingOperator {
    pub text: String,
    /// The struct names of its operands.
    pub names: Vec<String>,
    /// The modules those structs live in.
    pub homes: Vec<String>,
    /// The modules whose overloads do not take the operands: importing them helps nothing.
    pub tried: Vec<String>,
}

/// What the compile has to report besides its first error.
#[derive(Default)]
pub struct Diagnostics {
    /// Warnings found so far.
    pub warnings: Vec<Diagnostic>,
    /// Why each deferred item failed; shown with a later error if it is never retried.
    pub deferred_errors: Vec<Box<Diagnostic>>,
    pub(in crate::sema) dependencies: dependencies::Dependencies,
    /// The operators that errors with `Data::Operator` are about.
    pub(in crate::sema) missing_operators: Vec<Arc<MissingOperator>>,
    missing_operator_indices: HashMap<Arc<MissingOperator>, u32>,
}

impl Diagnostics {
    /// The index of `missing` for `Data::Operator`. A check that goes on for a whole editing
    /// session meets the same ones again and again.
    pub(in crate::sema) fn note_missing_operator(&mut self, missing: MissingOperator) -> u32 {
        if let Some(&known) = self.missing_operator_indices.get(&missing) {
            return known;
        }

        let index = self.missing_operators.len() as u32;
        let missing = Arc::new(missing);

        self.missing_operators.push(missing.clone());
        self.missing_operator_indices.insert(missing, index);
        index
    }
}
