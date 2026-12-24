//! Replacing the part of a kept compile that an edit lies in.
use std::path::{Path, PathBuf};
use std::sync::Arc;

use jaic::source::{FileId, Span};

use super::body_edit::{
    BodyEdit, DeclarationEdit, body_edit, declaration_edit, leaves_program_alone,
};
use super::fallback::DeclarationFallback;
use super::inputs::Inputs;
use super::trivia::Trivia;
use super::{Cache, CompileKind, CompileRecord};
use crate::semantic::jobs::open_calls;
use crate::semantic::{Analysis, Buffers, common_ends};

impl Cache {
    /// Keeps `parse`, made ahead of the text with `key`, for a body of it to be replaced from.
    pub(crate) fn offer_edit_parse(&mut self, key: (u64, usize), parse: jaic::ide::EditParse) {
        const KEPT: usize = 4;

        self.edit_parses.retain(|(kept, _)| *kept != key);
        self.edit_parses.push((key, parse));

        if self.edit_parses.len() > KEPT {
            self.edit_parses.remove(0);
        }
    }

    /// The parse made ahead of `text`, once.
    fn take_edit_parse(&mut self, text: &str) -> Option<jaic::ide::EditParse> {
        if self.edit_parses.is_empty() {
            return None;
        }

        let key = crate::semantic::text_key(text);
        let at = self.edit_parses.iter().position(|(kept, _)| *kept == key)?;

        Some(self.edit_parses.remove(at).1)
    }

    /// Make a kept compile of `root` answer for `inputs` by replacing the one procedure body
    /// they edited, and where it is now: the newest whose text differs from `inputs` in one
    /// body that `Compiler::ide_replace_body` takes (a newer compile of a completion's trial
    /// text may differ outside any body). Otherwise `None` and nothing is changed.
    pub(super) fn replace_body(
        &mut self,
        root: &Path,
        dirs: &[PathBuf],
        given: &Buffers,
        inputs: &Inputs,
    ) -> Option<usize> {
        let (
            at,
            BodyEdit {
                program,
                id,
                block,
                block_now,
                growth,
                new_text,
                mut edits,
            },
        ) = (0..self.entries.len()).rev().find_map(|at| {
            let a = &self.entries[at];
            let kept = a.takes_edits_in_place(root, dirs);

            Some((at, kept.then(|| body_edit(a, inputs)).flatten()?))
        })?;
        let ahead = self.take_edit_parse(&new_text);
        let entry = &mut self.entries[at];

        // The program the file is in answers: it is edited as the answering one is.
        if let Some(program) = program {
            entry.answer_from(program);
        }

        // Cut off half way, the body would stay half checked in a compile that is kept.
        let replaced = match jaic::interrupt::shielded(|| {
            entry
                .compiler
                .ide_replace_body_with(id, &new_text, block_now.0..block_now.1, ahead)
        }) {
            Ok(replaced) => replaced,
            // The compile took in part of the new body: it answers for neither text.
            Err(refused) => {
                if refused.changed_compile() {
                    self.entries.remove(at);
                }

                return None;
            }
        };

        edits.map.replace(block_now, growth, replaced.segment);
        edits.text = new_text;
        entry.edits.set(edits);
        let mut taken_back = replaced.taken_back;

        self.reaching += usize::from(replaced.reaches_beyond);

        taken_back.extend(entry.handed.remove(&id).unwrap_or_default());
        entry.handed.insert(id, replaced.errors.clone());
        entry.forget_suggestions(&[], true, &[block]);
        settle_replaced(entry, block, &[], replaced.errors, &taken_back);

        entry.enriched = None;
        entry.lints.clear();
        entry.complete = entry.errors.is_empty();
        entry.key = inputs.key;
        entry.files = inputs.files.clone();
        entry.quick = Some((inputs.quick, given.clone()));
        let record = CompileRecord {
            root: root.to_path_buf(),
            kind: CompileKind::Body,
            files: block_path(&entry.compiler, block.file)
                .into_iter()
                .collect(),
            seconds: 0.0,
        };

        self.log_replacement(|| record);
        Some(at)
    }

    /// Make a kept compile of `root` answer for `inputs` when they differ from what it read only
    /// in the white space and comments of one open file: the compile's spans move to the new
    /// text and nothing is checked again. Otherwise `None`.
    pub(super) fn replace_trivia(
        &mut self,
        root: &Path,
        dirs: &[PathBuf],
        given: &Buffers,
        inputs: &Inputs,
    ) -> Option<usize> {
        let (at, path, edit, new) = (0..self.entries.len()).rev().find_map(|at| {
            let a = &self.entries[at];

            if !a.takes_edits_in_place(root, dirs) || !a.files.keys().eq(inputs.files.keys()) {
                return None;
            }

            let mut differing = inputs.files.iter().filter(|(path, new)| {
                let old = &a.files[*path];

                !(Arc::ptr_eq(old, new) || old == *new)
            });
            let (path, new) = differing.next()?;

            // A program a metaprogram built from the file is checked again.
            if differing.next().is_some()
                || a.reads.borrow().read_by_code(path)
                || a.others
                    .iter()
                    .any(|p| crate::semantic::compile::find_file(&p.compiler, path).is_some())
            {
                return None;
            }

            let old = std::str::from_utf8(&a.files[path]).ok()?;
            let edit = Trivia::between(old, std::str::from_utf8(new).ok()?)?;

            Some((at, path.clone(), edit, new.clone()))
        })?;
        let new = std::str::from_utf8(&new).ok()?;
        let entry = &mut self.entries[at];
        let file = entry.file(&path)?;

        // What earlier edits replaced goes into the file first.
        if !settle(entry) {
            self.entries.remove(at);

            return None;
        }

        let old = entry.compiler.src.sources.get(file).text.clone();

        if old.as_bytes() != &*entry.files[&path] {
            return None;
        }

        let from = common_ends(old.as_bytes(), new.as_bytes()).0 as u32;

        // Lines and columns below the edit that compile-time code was given stay as they were.
        if let Some((was, now)) = edit.token_from(from)
            && jaic::source::LineIndex::new(&old).line_byte_col(was as usize)
                != jaic::source::LineIndex::new(new).line_byte_col(now as usize)
            && entry.compiler.ide_location_read_from(file, from)
        {
            return None;
        }

        // Settling retired the file's segments: only spans of the file itself are left.
        let to_new = |id, offset| (id == file).then(|| edit.to_new(offset));

        match entry
            .compiler
            .ide_rebase_file(file, Arc::from(new), &to_new)
        {
            Ok(()) => {}
            Err(jaic::ide::RebaseRefused::NoTree) => return None,
            // Some spans moved and some did not.
            Err(jaic::ide::RebaseRefused::Lost) => {
                self.entries.remove(at);

                return None;
            }
        }

        for error in entry
            .errors
            .iter_mut()
            .chain(entry.handed.values_mut().flatten())
        {
            error.spans_mut(&mut |span| {
                if span.file == file {
                    span.start = edit.to_new(span.start);
                    span.end = edit.to_new(span.end);
                }
            });
        }

        // The calls resolved beside the compile name places in the file as it was.
        let compilers =
            std::iter::once(&entry.compiler).chain(entry.others.iter().map(|p| &p.compiler));

        entry.calls = open_calls(compilers, entry.calls.keys());
        entry.enriched = None;
        entry.lints.clear();
        entry.summaries.moved(file);
        entry.found.borrow_mut().clear();
        entry.key = inputs.key;
        entry.files = inputs.files.clone();
        entry.quick = Some((inputs.quick, given.clone()));
        self.log_replacement(|| CompileRecord {
            root: root.to_path_buf(),
            kind: CompileKind::Trivia,
            files: vec![path],
            seconds: 0.0,
        });
        Some(at)
    }

    /// Make a kept compile of `root` answer for `inputs` by replacing the one top-level
    /// declaration they edited (`Compiler::ide_replace_declaration`), checking again the bodies
    /// that looked up its name. The newest kept compile whose text differs from `inputs` in one
    /// declaration. Otherwise `None` and nothing is changed.
    pub(super) fn replace_declaration(
        &mut self,
        root: &Path,
        dirs: &[PathBuf],
        given: &Buffers,
        inputs: &Inputs,
    ) -> Option<usize> {
        // The reason the newest kept compile that could take an edit did not.
        let mut why = None;
        let found = (0..self.entries.len()).rev().find_map(|at| {
            let a = &self.entries[at];

            if !a.is_candidate_for_edits(root, dirs) {
                return None;
            }

            if a.ran_failed {
                why.get_or_insert(DeclarationFallback::CompileTimeCodeFailed);

                return None;
            }

            if leaves_program_alone(a, inputs) {
                return Some((at, None));
            }

            match declaration_edit(a, inputs) {
                Ok(edit) => Some((at, Some(edit))),
                Err(reason) => {
                    why.get_or_insert(reason);
                    None
                }
            }
        });
        let Some((at, edit)) = found else {
            if let Some(reason) = why {
                self.fallbacks.note(reason);
            }

            return None;
        };
        // Nothing the program read changed: it answers for the new inputs as it is.
        let Some(DeclarationEdit {
            program,
            removed,
            after,
            block,
            block_now,
            growth,
            new_text,
            mut edits,
        }) = edit
        else {
            let entry = &mut self.entries[at];

            entry.key = inputs.key;
            entry.files = inputs.files.clone();
            entry.quick = Some((inputs.quick, given.clone()));

            return Some(at);
        };
        let entry = &mut self.entries[at];

        // The program the file is in answers: it is edited as the answering one is.
        if let Some(program) = program {
            entry.answer_from(program);
        }

        let replaced = jaic::interrupt::shielded(|| match after {
            Some(after) => {
                entry
                    .compiler
                    .ide_declare_after(after, block, &new_text, block_now.0..block_now.1)
            }
            None => entry.compiler.ide_replace_declarations(
                &removed,
                block,
                &new_text,
                block_now.0..block_now.1,
            ),
        });

        let replaced = match replaced {
            Ok(replaced) => replaced,
            // A refused edit changes nothing, unless the compile took in part of it: then it
            // answers for neither text.
            Err(refused) => {
                if entry.compiler.ide_half_edited() {
                    self.entries.remove(at);
                }

                self.fallbacks.note(refused.into());

                return None;
            }
        };

        // The block the compile took, narrower than the one asked for when the declarations at
        // its ends stayed as they were.
        let (block, now) = replaced
            .placed
            .clone()
            .unwrap_or((block, block_now.0..block_now.1));

        edits
            .map
            .replace((now.start, now.end), growth, replaced.segment);

        // What a pasted declaration was taken out of reads as the text the compile has again.
        let checked = entry.compiler.src.sources.get(edits.file).text.clone();

        // Declarations made again are in the new segment, not in the checked text, which they
        // read as: only a block that holds none goes back to it.
        if new_text
            .get(now.start..now.end)
            .is_some_and(|text| text.trim().is_empty())
        {
            edits.map.take_back(now.start, |compile, doc| {
                checked.get(compile.0..compile.1) == new_text.get(doc.0..doc.1)
            });
        }

        edits.text = new_text;
        entry.edits.set(edits);
        entry.declarations_edited = true;
        // What uses the declarations was checked again with them, wherever it lies.
        self.reaching += 1;
        let mut gone = replaced.spans.clone();

        gone.push(block);
        entry.forget_suggestions(&replaced.names, replaced.plain, &gone);
        settle_replaced(
            entry,
            block,
            &replaced.spans,
            replaced.errors,
            &replaced.taken_back,
        );
        entry.enriched = None;
        entry.lints.clear();
        entry.complete = entry.errors.is_empty();
        entry.key = inputs.key;
        entry.files = inputs.files.clone();
        entry.quick = Some((inputs.quick, given.clone()));
        let files = block_path(&entry.compiler, block.file)
            .into_iter()
            .collect();

        self.log_replacement(|| CompileRecord {
            root: root.to_path_buf(),
            kind: CompileKind::Declaration,
            files,
            seconds: 0.0,
        });
        Some(at)
    }
}

impl Analysis {
    /// Whether this is a compile of `root` an edit could be made in: the program for the
    /// editor's target, finished or stopped with its errors (stopped before it was done, facts
    /// are missing that an edit might need).
    fn is_candidate_for_edits(&self, root: &Path, dirs: &[PathBuf]) -> bool {
        self.os.is_none()
            && self.root == root
            && self.dirs == dirs
            && self.usable
            && (!self.errors.is_empty() || self.complete)
    }

    /// Whether a body or declaration can be replaced in this compile of `root`: it is a
    /// candidate, and compile-time code did not fail in it, since what that code would have done
    /// with the new text is not known without running it. Bodies and declarations share this.
    fn takes_edits_in_place(&self, root: &Path, dirs: &[PathBuf]) -> bool {
        self.is_candidate_for_edits(root, dirs) && !self.ran_failed
    }
}

/// Takes the errors of the replaced part of a kept compile out of it and puts the new ones in.
fn settle_replaced(
    entry: &mut Analysis,
    block: jaic::source::Span,
    also: &[jaic::source::Span],
    errors: Vec<jaic::diagnostics::Diagnostic>,
    taken_back: &[jaic::diagnostics::Diagnostic],
) {
    // The old part's errors go, wherever they lie: one it made in a library's compile-time
    // code stays with that code otherwise.
    entry.errors.retain(|e| {
        let within = |span: jaic::source::Span| {
            span.file == block.file && block.start <= span.start && span.end <= block.end
        };
        // An error that points into the part (two procedures that cannot be told apart, with
        // the first one's declaration as its note) is made again by the checks of the new part
        // if it still holds.
        let in_block = within(e.span) || e.notes.iter().any(|(span, _)| within(*span));
        let taken_back = taken_back
            .iter()
            .any(|old| old.span == e.span && old.message == e.message);

        let in_also = also
            .iter()
            .any(|a| e.span.file == a.file && a.start <= e.span.start && e.span.end <= a.end);

        !(in_block || taken_back || in_also)
    });

    // A part that fails because of a declaration elsewhere (a constant it uses that does not
    // resolve) returns that declaration's error too, which the entry already holds: a check
    // of the program reports it once.
    for error in errors {
        let known = entry
            .errors
            .iter()
            .any(|e| e.span == error.span && e.message == error.message);

        if !known {
            entry.errors.push(error);
        }
    }
}

/// Make an analysis whose bodies were replaced (see `Cache::replace_body`) read as a fresh
/// compile of the text now: the compile's spans of the edited file move to the text
/// (`Compiler::ide_rebase_file`). Queries read an edited analysis through `Analysis::at` and
/// `Analysis::doc_span` and need none of this; the lints do, since they read the file's tree
/// and text whole, so it is done before them. `false` when the compile cannot be moved, and
/// the caller drops it.
pub(in crate::semantic) fn settle(analysis: &mut Analysis) -> bool {
    // Each program holds its own edits: the one answering, and those a metaprogram built.
    for at in 0..analysis.others.len() {
        if analysis.others[at].edits.is_empty() {
            continue;
        }

        analysis.answer_from(at);

        let settled = settle_answering(analysis);

        analysis.answer_from(at);

        if !settled {
            return false;
        }
    }

    settle_answering(analysis)
}

/// `settle` for the program that answers.
fn settle_answering(analysis: &mut Analysis) -> bool {
    let edited = analysis.edits.take();

    if edited.is_empty() {
        return true;
    }

    for edits in &edited {
        if !settle_file(analysis, edits) {
            return false;
        }
    }

    analysis.enriched = None;
    analysis.declarations_edited = false;
    analysis.lints.clear();

    // Only the summaries the replaced bodies and moved spans touch are solved again.
    for edits in &edited {
        analysis.summaries.moved(edits.file);
    }

    analysis.found.borrow_mut().clear();
    true
}

/// `settle_answering` for one file.
fn settle_file(analysis: &mut Analysis, edits: &crate::semantic::edited::Edits) -> bool {
    let to_doc = |file, offset| edits.to_doc(file, offset);

    if analysis
        .compiler
        .ide_rebase_file(edits.file, edits.text.clone(), &to_doc)
        .is_err()
    {
        return false;
    }

    // The errors kept beside the compile: a span of the file or of a body's segment moves.
    for error in analysis
        .errors
        .iter_mut()
        .chain(analysis.handed.values_mut().flatten())
    {
        error.spans_mut(&mut |span| {
            if let (Some(start), Some(end)) =
                (to_doc(span.file, span.start), to_doc(span.file, span.end))
            {
                *span = Span {
                    file: edits.file,
                    start,
                    end,
                };
            }
        });
    }

    true
}

/// The path of the file `id` of `compiler`, when it is one on disk.
fn block_path(compiler: &jaic::sema::Compiler, id: FileId) -> Option<PathBuf> {
    compiler
        .src
        .sources
        .get(id)
        .path
        .as_file()
        .map(Path::to_path_buf)
}
