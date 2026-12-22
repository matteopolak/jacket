//! Finding the struct field or enum member use at a position.
use super::IdeFacts;
use crate::fxhash::HashMap;
use crate::source::{FileId, Span};

/// `member_uses` by the file of the use, sorted by start, with the longest use's length.
#[derive(Default)]
pub(in crate::ide) struct MemberIndex {
    /// How many of `member_uses` are in the index: uses are only added, so a different count
    /// means it is rebuilt.
    pub(super) built: usize,
    pub(super) files: HashMap<FileId, (Vec<(Span, Span)>, u32)>,
}

impl IdeFacts {
    /// The narrowest use of a struct field or enum member holding `offset` in `file`, with the
    /// declaration it names.
    pub fn member_use_at(&self, file: FileId, offset: u32) -> Option<(Span, Span)> {
        let mut index = self.members_by_position.borrow_mut();

        if index.built != self.member_uses.len() {
            let mut files: HashMap<FileId, (Vec<(Span, Span)>, u32)> = HashMap::default();

            for &(u, d) in self.member_uses.iter() {
                let (uses, longest) = files.entry(u.file).or_default();

                uses.push((u, d));
                *longest = (*longest).max(u.end.saturating_sub(u.start));
            }

            for (uses, _) in files.values_mut() {
                uses.sort_unstable_by_key(|(u, d)| (u.start, u.end, d.file.0, d.start, d.end));
            }

            *index = MemberIndex {
                built: self.member_uses.len(),
                files,
            };
        }

        let (uses, longest) = index.files.get(&file)?;
        let past = uses.partition_point(|(u, _)| u.start <= offset);
        let earliest = offset.saturating_sub(*longest);

        // A use holding `offset` wins over one that only ends there (the cursor just after it).
        let found = uses[..past]
            .iter()
            .rev()
            .take_while(|(u, _)| u.start >= earliest)
            .filter(|(u, _)| offset <= u.end)
            .min_by_key(|(u, d)| (offset == u.end, u.end - u.start, u.start, d.file.0, d.start))
            .copied()?;

        drop(index);

        // A use that only ends at `offset` (an operator token) gives way to a name starting there:
        // in `-value` the cursor on `value` means `value`.
        let ends_here = offset == found.0.end && found.0.start < found.0.end;

        if ends_here
            && self
                .refs_at(file, offset)
                .iter()
                .any(|r| r.span.start <= offset && offset < r.span.end)
        {
            return None;
        }

        Some(found)
    }
}
