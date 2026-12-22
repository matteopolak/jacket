//! The body edit of a kept analysis: the one body an edit to its inputs lies in.
use std::sync::Arc;

use jaic::sema::ProcId;
use jaic::source::Span;

use super::Inputs;
use super::fallback::DeclarationFallback;
use crate::semantic::Analysis;
use crate::semantic::common_ends;
use crate::semantic::doc_map::{DocMap, Place};
use crate::semantic::edited::Edits;

/// Bodies of one file replaced in a compile before the next edit checks the program again.
const MAX_REPLACED: usize = 64;

/// The one body of a kept compile that an edit to `inputs` lies in, and where it is now.
pub(super) struct BodyEdit {
    /// The program the file is in: `None` for the one answering, else its place in
    /// `Analysis::others`.
    pub(super) program: Option<usize>,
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
    /// See `BodyEdit::program`.
    pub(super) program: Option<usize>,
    pub(super) target: jaic::source::FileId,
    pub(super) from: u32,
    pub(super) to: u32,
    pub(super) growth: isize,
    pub(super) new: Arc<[u8]>,
    /// Whether the text the edit puts in is only white space.
    pub(super) blank: bool,
    /// Whether the text the edit takes out is only white space.
    pub(super) cleared: bool,
    /// Whether the text the edit puts in holds more than white space and comments.
    pub(super) code: bool,
    pub(super) edits: Edits,
}

/// Where the edit that makes `entry` answer for `inputs` lies: when a single open file differs
/// from what it read, inside text the compile still has (not in a replaced part's old text).
pub(super) fn locate(entry: &Analysis, inputs: &Inputs, bodies: bool) -> Option<Located> {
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
    // A file only a program the metaprogram built has is edited there, when that is a body the
    // metaprogram did not read (`Compiler::ide_bodies_read_by_metaprogram`; `bodies`), or a
    // declaration of a kind it did not read (`Compiler::ide_replace_declarations`).
    let holders: Vec<usize> = (entry.others.iter().enumerate())
        .filter(|(_, p)| crate::semantic::compile::find_file(&p.compiler, path).is_some())
        .map(|(at, _)| at)
        .collect();
    let old = &entry.files[path];
    let (program, held) = match (entry.file(path), holders.as_slice()) {
        (Some(file), []) => (None, (file, entry.edits.of(file))),
        (None, [at]) if !bodies || !entry.others[*at].compiler.ide_bodies_read_by_metaprogram() => {
            let other = &entry.others[*at];
            let file = crate::semantic::compile::find_file(&other.compiler, path)?;

            (Some(*at), (file, other.edits.of(file)))
        }
        _ => return None,
    };
    let (file, held) = held;
    let (prefix, suffix) = common_ends(old, new);
    let (start, old_end) = (prefix, old.len() - suffix);
    let growth = new.len() as isize - old.len() as isize;

    // Many parts replaced in this file: a check of the program starts the map over.
    if held.is_some_and(|e| e.map.len() >= MAX_REPLACED) {
        return None;
    }

    let edits = held.cloned().unwrap_or_else(|| Edits {
        file,
        map: DocMap::default(),
        text: Arc::from(""),
    });
    let (target, from, to) = match (edits.map.place(start), edits.map.place(old_end)) {
        (Place::Checked(from), Place::Checked(to)) => (file, from, to),
        (Place::Replaced(a, from), Place::Replaced(b, to)) if a == b => (a, from, to),
        _ => return None,
    };

    Some(Located {
        program,
        target,
        from: from as u32,
        to: to as u32,
        growth,
        new: new.clone(),
        blank: new[prefix..new.len() - suffix]
            .iter()
            .all(u8::is_ascii_whitespace),
        cleared: old[prefix..old_end].iter().all(u8::is_ascii_whitespace),
        code: holds_code(&new[prefix..new.len() - suffix]),
        edits,
    })
}

/// Whether `inputs` differ from what `entry` read only in files its programs did not read: a
/// file that no `#import` or `#load` of the program reached (one whose import is gone now)
/// changes nothing the program was made from, unless compile-time code ran: it may have read
/// the open text of any file (`#run read_entire_file`).
pub(super) fn leaves_program_alone(entry: &Analysis, inputs: &Inputs) -> bool {
    if !entry.files.keys().eq(inputs.files.keys())
        || entry.compiler.ide_ran_compile_time_code()
        || entry
            .others
            .iter()
            .any(|p| p.compiler.ide_ran_compile_time_code())
    {
        return false;
    }

    let mut changed = false;

    for (path, new) in &inputs.files {
        let old = &entry.files[path];

        if Arc::ptr_eq(old, new) || old == new {
            continue;
        }

        let read = entry.file(path).is_some()
            || entry
                .others
                .iter()
                .any(|p| crate::semantic::compile::find_file(&p.compiler, path).is_some());

        if read {
            return false;
        }

        changed = true;
    }

    changed
}

/// The body edit (see `Cache::replace_body`) that makes `entry` answer for `inputs`: when a
/// single open file differs from what it read, inside one body it checked.
pub(super) fn body_edit(entry: &Analysis, inputs: &Inputs) -> Option<BodyEdit> {
    let Located {
        program,
        target,
        from,
        to,
        growth,
        new,
        edits,
        ..
    } = locate(entry, inputs, true)?;
    let compiler = match program {
        None => &entry.compiler,
        Some(at) => &entry.others[at].compiler,
    };
    let (id, block) = compiler.ide_body_containing(target, from, to)?;
    let (block_start, block_end) = edits.place(block)?;

    // A body inside a replaced declaration is part of that declaration's block: replacing it
    // there would make two blocks overlap. The declaration is replaced whole instead.
    if target != edits.file && edits.map.segment_start(target) != Some(block_start) {
        return None;
    }

    Some(BodyEdit {
        program,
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
    /// The program the file is in: `None` for the one answering, else its place in
    /// `Analysis::others` (a program a metaprogram built).
    pub(super) program: Option<usize>,
    /// The declarations that go, as the compile has them, and the block from the start of the
    /// first to the end of the last (or the whole of the edit, when it lies between them).
    pub(super) removed: Vec<Span>,
    /// When `removed` is empty (the block holds no declaration, as after a deletion): the
    /// declaration before the block, which the new ones follow.
    pub(super) after: Option<Span>,
    pub(super) block: Span,
    pub(super) block_now: (usize, usize),
    pub(super) growth: isize,
    pub(super) new_text: Arc<str>,
    pub(super) edits: Edits,
}

/// The declaration edit (see `Cache::replace_declaration`) that makes `entry` answer for
/// `inputs`: when a single open file differs from what it read, inside one top-level declaration.
pub(super) fn declaration_edit(
    entry: &Analysis,
    inputs: &Inputs,
) -> Result<DeclarationEdit, DeclarationFallback> {
    let Located {
        program,
        target,
        from,
        to,
        growth,
        new,
        blank,
        cleared,
        code,
        edits,
    } = locate(entry, inputs, false).ok_or(DeclarationFallback::Placement)?;
    let compiler = match program {
        None => &entry.compiler,
        Some(at) => &entry.others[at].compiler,
    };

    // A declaration that was declared twice is left out of its scope, with the error, and two
    // procedures that cannot be told apart are reported where a body uses them: what an edit
    // does about the other one is not what a check of the text does.
    if entry.errors.iter().any(|e| {
        matches!(
            e.code,
            jaic::diagnostics::Code::AlreadyDeclaredScope
                | jaic::diagnostics::Code::ProcTwoProceduresName
        )
    }) {
        return Err(DeclarationFallback::Duplicate);
    }

    // A block replaced before is replaced whole: the declarations it holds, and its extent.
    let mut after = None;
    let (removed, hull) = if target == edits.file {
        compiler
            .ide_declarations_touching(target, from, to)
            .ok_or(DeclarationFallback::NoDeclarations)?
    } else {
        let (start, end) = edits
            .map
            .segment_extent(target)
            .ok_or(DeclarationFallback::Placement)?;
        let hull = Span {
            file: target,
            start: start as u32,
            end: end as u32,
        };
        let removed = if let Some((removed, _)) =
            compiler.ide_declarations_touching(target, hull.start, hull.end)
        {
            removed
        } else {
            // Every declaration of the block was taken out: what is typed there follows the
            // declaration before it in the text.
            let (at, _) = edits
                .place(Span {
                    end: hull.start,
                    ..hull
                })
                .ok_or(DeclarationFallback::Placement)?;

            after = compiler
                .ide_declaration_spans(edits.file)
                .into_iter()
                .filter_map(|d| Some((edits.place(d)?.1, d)))
                .filter(|&(end, _)| end <= at)
                .max_by_key(|&(end, _)| end)
                .map(|(_, d)| d);

            if after.is_none() {
                return Err(DeclarationFallback::NoDeclarations);
            }

            Vec::new()
        };

        (removed, hull)
    };
    // White space between two declarations changes nothing to declare.
    // Text between declarations that is not white space (a comment) is read with what follows
    // it: taking it out or changing it can change what the rest of the file is.
    let reaches = removed.iter().any(|d| d.start < to && from < d.end);

    // A declaration whose recovery left nothing (see `Compiler::ide_replace_declarations`) is
    // mended where its errors are.
    let mends = after.is_some() && entry.errors.iter().any(|e| e.span.file == target);

    if !reaches && !mends && (!cleared || !code) {
        return Err(DeclarationFallback::BesideDeclarations);
    }

    // Taking a declaration out is an edit of it; white space typed or taken out beside the
    // declarations is not.
    if blank && cleared && !removed.iter().any(|d| d.start < from && to < d.end) {
        return Err(DeclarationFallback::BesideDeclarations);
    }

    // The edit's own text counts: between declarations it lies outside all of them.
    let block = Span {
        file: target,
        start: hull.start.min(from),
        end: hull.end.max(to),
    };
    let (start, end) = edits.place(block).ok_or(DeclarationFallback::Placement)?;

    Ok(DeclarationEdit {
        program,
        removed,
        after,
        block,
        block_now: (start, end.wrapping_add_signed(growth)),
        growth,
        new_text: Arc::from(std::str::from_utf8(&new).map_err(|_| DeclarationFallback::Placement)?),
        edits,
    })
}

/// Whether `text` holds a token: more than white space and comments.
fn holds_code(text: &[u8]) -> bool {
    let Ok(text) = std::str::from_utf8(text) else {
        return false;
    };

    jaic::lexer::lex(jaic::source::FileId(0), text).is_ok_and(|tokens| {
        tokens
            .into_parts()
            .0
            .iter()
            .any(|t| !matches!(t.tok, jaic::lexer::Tok::Eof))
    })
}
