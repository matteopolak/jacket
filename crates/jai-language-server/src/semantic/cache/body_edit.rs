//! The body edit of a kept analysis: the one body an edit to its inputs lies in.
use std::sync::Arc;

use jaic::sema::ProcId;
use jaic::source::Span;

use super::Inputs;
use crate::semantic::Analysis;
use crate::semantic::doc_map::{DocMap, Place};
use crate::semantic::edited::Edits;
use crate::semantic::shift::common_ends;

/// Bodies of one file replaced in a compile before the next edit checks the program again.
const MAX_REPLACED: usize = 64;

/// The one body of a kept compile that an edit to `inputs` lies in, and where it is now.
pub(super) struct BodyEdit {
    pub(super) id: ProcId,
    /// The body's block as the compile has it.
    pub(super) block: Span,
    /// The block's byte range in the text now.
    pub(super) block_now: (usize, usize),
    pub(super) growth: isize,
    pub(super) new_text: Arc<str>,
    /// The analysis' replaced bodies, before this one.
    pub(super) edits: Edits,
}

/// Where the one edit an analysis' inputs differ by lies in the compile: the file it is in
/// (`target`: the file, or the segment of a body or declaration replaced before) and the range
/// there, and what the document is now.
pub(super) struct Located {
    pub(super) target: jaic::source::FileId,
    pub(super) from: u32,
    pub(super) to: u32,
    pub(super) growth: isize,
    pub(super) new: Arc<[u8]>,
    pub(super) edits: Edits,
}

/// Where the edit that makes `entry` answer for `inputs` lies: when a single open file differs
/// from what it read, inside text the compile still has (not in a replaced part's old text).
pub(super) fn locate(entry: &Analysis, inputs: &Inputs) -> Option<Located> {
    if !entry.files.keys().eq(inputs.files.keys()) {
        return None;
    }

    let mut differing = inputs.files.iter().filter(|(path, new)| {
        let old = &entry.files[*path];

        !(Arc::ptr_eq(old, new) || old == *new)
    });
    let (path, new) = differing.next()?;

    if differing.next().is_some() {
        return None;
    }

    // A metaprogram that loaded the file too (it is among the programs beside the answering
    // one) may have built the program from its text: an edit then checks the program again.
    if (entry.others.iter())
        .any(|p| crate::semantic::compile::find_file(&p.compiler, path).is_some())
    {
        return None;
    }

    let old = &entry.files[path];
    let file = entry.file(path)?;
    let (prefix, suffix) = common_ends(old, new);
    let (start, old_end) = (prefix, old.len() - suffix);
    let growth = new.len() as isize - old.len() as isize;

    // Parts replaced in another file, or many in this one: a check of the program starts the
    // map over.
    if (entry.edits.as_ref()).is_some_and(|e| e.file != file || e.map.len() >= MAX_REPLACED) {
        return None;
    }

    let edits = entry.edits.clone().unwrap_or_else(|| Edits {
        file,
        map: DocMap::default(),
        text: Arc::from(""),
    });
    let (target, from, to) = match (edits.map.to_compile(start), edits.map.to_compile(old_end)) {
        (Place::Checked(from), Place::Checked(to)) => (file, from, to),
        (Place::Replaced(a, from), Place::Replaced(b, to)) if a == b => (a, from, to),
        _ => return None,
    };

    Some(Located {
        target,
        from: from as u32,
        to: to as u32,
        growth,
        new: new.clone(),
        edits,
    })
}

/// The body edit (see `Cache::replace_body`) that makes `entry` answer for `inputs`: when a
/// single open file differs from what it read, inside one body it checked.
pub(super) fn body_edit(entry: &Analysis, inputs: &Inputs) -> Option<BodyEdit> {
    let Located {
        target,
        from,
        to,
        growth,
        new,
        edits,
    } = locate(entry, inputs)?;
    let (id, block) = entry.compiler.ide_body_containing(target, from, to)?;
    let (block_start, block_end) = edits.place(block)?;

    // A body inside a replaced declaration is part of that declaration's block: replacing it
    // there would make two blocks overlap. The declaration is replaced whole instead.
    if target != edits.file && edits.map.segment_start(target) != Some(block_start) {
        return None;
    }

    Some(BodyEdit {
        id,
        block,
        block_now: (block_start, block_end.wrapping_add_signed(growth)),
        growth,
        new_text: Arc::from(std::str::from_utf8(&new).ok()?),
        edits,
    })
}

/// The one top-level declaration of a kept compile that an edit to its inputs lies in.
pub(super) struct DeclarationEdit {
    /// The declaration as the compile has it.
    pub(super) span: Span,
    pub(super) block_now: (usize, usize),
    pub(super) growth: isize,
    pub(super) new_text: Arc<str>,
    pub(super) edits: Edits,
}

/// The declaration edit (see `Cache::replace_declaration`) that makes `entry` answer for
/// `inputs`: when a single open file differs from what it read, inside one top-level declaration.
pub(super) fn declaration_edit(entry: &Analysis, inputs: &Inputs) -> Option<DeclarationEdit> {
    let Located {
        target,
        from,
        to,
        growth,
        new,
        edits,
    } = locate(entry, inputs)?;
    let span = entry
        .compiler
        .ide_declaration_containing(target, from, to)?;
    let (start, end) = edits.place(span)?;

    Some(DeclarationEdit {
        span,
        block_now: (start, end.wrapping_add_signed(growth)),
        growth,
        new_text: Arc::from(std::str::from_utf8(&new).ok()?),
        edits,
    })
}
