//! The debug information of a stored function, named without the numbers of one compile.
use super::bodies::SymType;
use crate::ir;
use crate::sema::{Compiler, FileId, TypeId};

/// The debug information of a stored function (`ir::FuncDebug`) with its file and the types of
/// its variables named without the numbers of one compile.
#[derive(Clone, Debug, jaic_codec::Codec)]
pub struct StoredDebug {
    pub name: String,
    /// An index into `StoredBody::files`.
    pub file: u32,
    pub line: u32,
    /// The result's type, an index into `types`.
    pub result: Option<u32>,
    /// Each scope as its parent, line and column.
    pub scopes: Vec<(u32, u32, u32)>,
    pub vars: Vec<StoredVar>,
    /// The types the variables name.
    pub types: Vec<SymType>,
}

/// A variable of [`StoredDebug`].
#[derive(Clone, Debug, jaic_codec::Codec)]
pub struct StoredVar {
    pub name: String,
    /// An index into `StoredDebug::types`.
    pub ty: u32,
    pub addr: ir::Val,
    pub arg: u32,
    pub indirect: bool,
    pub scope: u32,
    pub lends: bool,
    /// An index into `StoredBody::files`.
    pub file: u32,
    pub line: u32,
    pub col: u32,
}

impl Compiler {
    /// `debug` with its file as a place in `seen` and the types of its variables named.
    pub(super) fn stored_debug(
        &mut self,
        debug: &ir::FuncDebug,
        seen: &[FileId],
    ) -> Option<StoredDebug> {
        let mut types: Vec<(u32, SymType)> = Vec::new();
        let mut vars = Vec::new();

        let mut place = |compiler: &mut Self, ty: u32| -> Option<u32> {
            let at = if let Some(at) = types.iter().position(|(t, _)| *t == ty) {
                at
            } else {
                types.push((ty, compiler.sym_type(TypeId(ty))?));
                types.len() - 1
            };

            Some(at as u32)
        };
        let result = match debug.result {
            Some(ty) => Some(place(self, ty)?),
            None => None,
        };

        for var in &debug.vars {
            vars.push(StoredVar {
                name: var.name.clone(),
                // The `context` variable's type is not known yet, and stays a marker.
                ty: if var.ty == ir::DebugVar::CONTEXT_TYPE {
                    var.ty
                } else {
                    place(self, var.ty)?
                },
                addr: var.addr,
                arg: var.arg,
                indirect: var.indirect,
                scope: var.scope,
                lends: var.lends,
                file: seen.iter().position(|f| f.0 == var.file)? as u32,
                line: var.line,
                col: var.col,
            });
        }

        Some(StoredDebug {
            name: debug.name.clone(),
            file: seen.iter().position(|f| f.0 == debug.file)? as u32,
            line: debug.line,
            result,
            scopes: debug
                .scopes
                .iter()
                .map(|s| (s.parent, s.line, s.col))
                .collect(),
            vars,
            types: types.into_iter().map(|(_, t)| t).collect(),
        })
    }
}
