//! A document's syntax tree as separately shared top-level items.
//!
//! An item is what one turn of the file-level loop reads: one statement of the top level (with
//! the declarations its expressions hoist before it), or the damaged text one recovery skips. An
//! item's tree is its own `Arc`, and the positions in it are relative to where the item starts,
//! so it holds still when text before it changes length. After an edit only the items the edit
//! touches are read again; every other item of the new [`Tree`] is the old one (the same `Arc`)
//! with a new start, so nothing is freed or built for it and a reader of the old tree keeps it.
//!
//! The tree is what a parse of the whole text gives, whichever way it was made: an item is
//! kept only when the tokens it was read from, and the ones it looked at past its end, are the
//! tokens a parse of the new text would read it from, and only a clean item (read without
//! recovering from an error) is kept, as a recovery looks at the braces of the whole text.
use std::sync::Arc;

use super::{Parser, Splice, TokenList};
use crate::ast::{File, ParsedLeniency, Stmt, relocate};
use crate::diagnostics::Diagnostic;
use crate::source::{FileId, Span};

thread_local! {
    static ITEMS_READ: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// How many items this thread has read from tokens so far, by any read: a tree made whole or
/// from an edit, or [`Syntax::items_file`](super::Syntax::items_file). Take the difference
/// around a piece of work to see how many items it read.
///
/// ```
/// # use jaic_syntax::parser::{Syntax, items_read};
/// # use jaic_syntax::source::FileId;
/// let before = items_read();
/// let _ = Syntax::new(FileId(0), "a :: 1;\nb :: 2;\n");
///
/// assert_eq!(items_read() - before, 2);
/// ```
pub fn items_read() -> u64 {
    ITEMS_READ.with(std::cell::Cell::get)
}

/// The file the spans of an item's tree name, so one that is read as an offset of the document
/// without its [`Frame`] is a file nobody has.
pub const ITEM_FILE: FileId = FileId(u32::MAX - 2);

/// Where the spans of an item's tree are: relative to where the item starts. Every position read
/// from an item's tree goes through [`Frame::span`] before it is a position of the document.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Frame {
    /// Where the item starts; `None` for a tree whose spans are the document's already.
    base: Option<(u32, FileId)>,
}

impl Frame {
    /// The frame of a tree read whole: its spans are the document's.
    pub const WHOLE: Frame = Frame {
        base: None,
    };

    /// The span in the document of `span`, a span of a tree read in this frame.
    ///
    /// ```
    /// # use jaic_syntax::parser::Tree;
    /// # use jaic_syntax::source::FileId;
    /// let tree = Tree::new(FileId(0), "a :: 1;\nb :: 22;\n");
    /// let item = &tree.items()[1];
    /// let stmt = &item.stmts()[0];
    /// let span = item.frame().span(stmt.span);
    ///
    /// assert_eq!((span.start, span.end), (8, 15));
    /// ```
    pub fn span(self, span: Span) -> Span {
        match self.base {
            None => span,
            Some((base, file)) => {
                debug_assert!(
                    span.file == ITEM_FILE || span == Span::NONE,
                    "a span of the document was read through an item's frame"
                );

                if span == Span::NONE {
                    return span;
                }

                Span {
                    file,
                    start: span.start.wrapping_add(base),
                    end: span.end.wrapping_add(base),
                }
            }
        }
    }

    /// The offset in the document of `span`'s start.
    pub fn start(self, span: Span) -> usize {
        self.span(span).start as usize
    }
}

/// The tree of an item, shared by every [`Tree`] that holds the item.
struct ItemNode {
    stmts: Vec<Stmt>,
    lenient: Vec<ParsedLeniency>,
}

/// One top-level item of a [`Tree`].
#[derive(Clone)]
pub struct Item {
    /// Where the item starts in the text: its first token's start. A span of its tree adds this.
    base: u32,
    file: FileId,
    /// The tokens the item was read from, `first..end`, and the token after the last one the
    /// read looked at, in the token list of the tree's text.
    first: u32,
    end: u32,
    reads_to: u32,
    /// Read without recovering from an error.
    clean: bool,
    node: Arc<ItemNode>,
}

impl Item {
    /// The statements of the item, with spans relative to the item: read them through
    /// [`Item::frame`].
    pub fn stmts(&self) -> &[Stmt] {
        &self.node.stmts
    }

    /// The constructs of the item that are read although the compiler rejects them, in
    /// [`Item::frame`].
    pub fn lenient(&self) -> &[ParsedLeniency] {
        &self.node.lenient
    }

    /// Where the item starts in the text.
    pub fn start(&self) -> usize {
        self.base as usize
    }

    /// What turns a span of the item's tree into a span of the document.
    pub fn frame(&self) -> Frame {
        Frame {
            base: Some((self.base, self.file)),
        }
    }

    /// Whether `self` and `other` are one tree in memory.
    pub fn shared_with(&self, other: &Item) -> bool {
        Arc::ptr_eq(&self.node, &other.node)
    }
}

/// A text's syntax as a list of items.
pub struct Tree {
    items: Vec<Item>,
    /// The items read to make this tree; the others were kept from the tree before.
    reparsed: usize,
    /// A multiline literal was scanned again, so the tokens the items were read from are not
    /// those of a lexing of the text.
    rescanned: bool,
}

/// What reading a text's tokens as a tree made.
pub(super) struct Built {
    pub tree: Tree,
    pub tokens: TokenList,
    /// The syntax errors, in order.
    pub diagnostics: Vec<Diagnostic>,
    pub rescans: Vec<u32>,
}

impl Tree {
    /// The tree of `text`, read from a lexing of it.
    pub fn new(file: FileId, text: &str) -> Self {
        let tokens = crate::lexer::lex_ide(file, text).0;

        Self::build(file, text, tokens, None)
            .expect("a parse of the whole text keeps no items")
            .tree
    }

    /// The items, in the order of the text.
    pub fn items(&self) -> &[Item] {
        &self.items
    }

    /// How many items were read to make this tree: the others are the ones of the tree it was
    /// made from, unchanged.
    pub fn reparsed(&self) -> usize {
        self.reparsed
    }

    /// Every item was read without recovering from an error: the strict parser reads the text.
    pub fn clean(&self) -> bool {
        self.items.iter().all(|item| item.clean)
    }

    /// The tokens the items were read from are not a lexing of the text, so an edit cannot start
    /// from this tree.
    pub fn rescanned(&self) -> bool {
        self.rescanned
    }

    /// The item that holds the byte `offset` of the text, or the one before the text that holds
    /// it (the white space and comments before an item are part of the previous one's end).
    pub fn item_at(&self, offset: usize) -> Option<&Item> {
        let next = self.items.partition_point(|item| item.start() <= offset);

        next.checked_sub(1).map(|i| &self.items[i])
    }

    /// The indexes of the items that hold the bytes `start..=end` of the text: the item at
    /// `start` (or the one before it, see [`Tree::item_at`]) through the one at `end`.
    fn range_at(&self, start: usize, end: usize) -> std::ops::Range<usize> {
        let upto = |offset: usize| self.items.partition_point(|item| item.start() <= offset);
        let from = upto(start).saturating_sub(1);

        from..upto(end.max(start)).max(from)
    }

    /// The items that hold the bytes `start..=end`, read again from `tokens` (the ones the tree
    /// was read from) as one file whose spans are the text's. Only those items are read.
    pub(super) fn read_range(
        &self,
        file: FileId,
        text: &str,
        tokens: &TokenList,
        (start, end): (usize, usize),
    ) -> File {
        let mut parser = Parser::new(text, tokens.clone());
        let mut diagnostics = Errors::default();
        let mut read = File {
            file,
            stmts: Vec::new(),
            lenient: Vec::new(),
        };

        for item in &self.items[self.range_at(start, end)] {
            parser.begin_item(item.first as usize);

            let raw = parser.parse_raw_item(&mut diagnostics);

            read.stmts.extend(raw.stmts);
            read.lenient.extend(raw.lenient);
        }

        read
    }

    /// Why `other` is not the tree of the same text (`None` when it is): the items are read in
    /// the same places and have the same statements, whichever way each tree was made.
    pub fn difference(&self, other: &Tree) -> Option<String> {
        if self.items.len() != other.items.len() {
            return Some(format!(
                "{} items against {}",
                self.items.len(),
                other.items.len()
            ));
        }

        for (at, (a, b)) in self.items.iter().zip(&other.items).enumerate() {
            if a.base != b.base {
                return Some(format!("item {at} starts at {} against {}", a.base, b.base));
            }

            let same = a.stmts().len() == b.stmts().len()
                && a.stmts()
                    .iter()
                    .zip(b.stmts())
                    .all(|(x, y)| super::same_shape(x, y))
                && a.lenient() == b.lenient();

            if !same {
                return Some(format!(
                    "item {at} (at byte {}) has other statements",
                    a.base
                ));
            }
        }

        None
    }

    /// Reads `tokens`, the lexing of `text`, into a tree. With `before`, the tree of the text
    /// the edit started from and where the edit replaced its tokens, an item of it that
    /// reads to the same tree is kept instead of read again.
    ///
    /// `None` when the read scanned a literal again, which changes the tokens and so the items
    /// kept: only a read of the whole text goes on after that.
    pub(super) fn build(
        file: FileId,
        text: &str,
        tokens: TokenList,
        before: Option<(&Tree, Splice)>,
    ) -> Option<Built> {
        let mut parser = Parser::new(text, tokens);
        let mut items: Vec<Item> =
            Vec::with_capacity(before.map_or(64, |(old, _)| old.items.len() + 8));
        let mut diagnostics = Errors::default();
        let mut reparsed = 0;
        // The next item of the old tree that may be kept.
        let mut next = 0;

        while !parser.at_eof() {
            if let Some((old, splice)) = before {
                while next < old.items.len()
                    && keeps(&old.items[next], splice).is_none_or(|kept| kept.first < parser.pos)
                {
                    next += 1;
                }

                if let Some(item) = old.items.get(next)
                    && let Some(kept) = keeps(item, splice)
                    && kept.first == parser.pos
                {
                    parser.begin_item(kept.end);
                    items.push(Item {
                        base: kept.base,
                        file,
                        first: kept.first as u32,
                        end: kept.end as u32,
                        reads_to: kept.reads_to as u32,
                        clean: true,
                        node: item.node.clone(),
                    });
                    next += 1;

                    continue;
                }
            }

            let raw = parser.parse_raw_item(&mut diagnostics);
            let base = raw.base;
            let (mut stmts, mut lenient) = (raw.stmts, raw.lenient);

            relocate::to_item_frame(&mut stmts, &mut lenient, base);
            reparsed += 1;
            items.push(Item {
                base,
                file,
                first: raw.first as u32,
                end: raw.end as u32,
                reads_to: raw.reads_to as u32,
                clean: raw.clean,
                node: Arc::new(ItemNode {
                    stmts,
                    lenient,
                }),
            });

            if before.is_some() && !parser.ide_rescans.is_empty() {
                return None;
            }
        }

        let rescanned = !parser.ide_rescans.is_empty();

        Some(Built {
            tree: Tree {
                items,
                reparsed,
                rescanned,
            },
            rescans: std::mem::take(&mut parser.ide_rescans),
            tokens: TokenList::from_parts(parser.toks, parser.lits),
            diagnostics: diagnostics.list,
        })
    }
}

/// The syntax errors of a text, each once: reading the same unfinished construct again (a cast
/// or call whose arguments run into the end of the file, then the statement they swallowed) does
/// not report it twice.
#[derive(Default)]
pub(super) struct Errors {
    pub list: Vec<Diagnostic>,
    seen: crate::fxhash::HashSet<(Span, String)>,
}

impl Errors {
    fn add(&mut self, error: Diagnostic) {
        if self.seen.insert((error.span, error.message.clone())) {
            self.list.push(error);
        }
    }
}

/// Where an item of the old tree is in the new one.
struct Kept {
    base: u32,
    first: usize,
    end: usize,
    reads_to: usize,
}

/// Where `item` of the tree before an edit is in the tree after it, when it reads to the same
/// tree there. A clean item whose tokens, and the ones it looked at past them, come before the
/// replaced ones is where it was. One that starts after them, and not at them (a read may look
/// at the token before it), is moved by what the text grew and the tokens grew.
fn keeps(item: &Item, splice: Splice) -> Option<Kept> {
    if !item.clean {
        return None;
    }

    let (first, end, reads_to) = (
        item.first as usize,
        item.end as usize,
        item.reads_to as usize,
    );

    if reads_to <= splice.first {
        return Some(Kept {
            base: item.base,
            first,
            end,
            reads_to,
        });
    }

    if first > splice.old_next {
        let tokens = splice.new_next as isize - splice.old_next as isize;
        let moved = |at: usize| (at as isize + tokens) as usize;

        return Some(Kept {
            base: (i64::from(item.base) + splice.growth) as u32,
            first: moved(first),
            end: moved(end),
            reads_to: moved(reads_to),
        });
    }

    None
}

/// What one turn of the file-level loop read.
pub(super) struct RawItem {
    /// The statements, with the spans of the text.
    pub stmts: Vec<Stmt>,
    pub lenient: Vec<ParsedLeniency>,
    /// Where the first token starts.
    pub base: u32,
    pub first: usize,
    pub end: usize,
    pub reads_to: usize,
    pub clean: bool,
}

impl Parser<'_> {
    /// Reads the item at the current token: with the strict parser, and when that fails with the
    /// recovering one. Its syntax errors are added to `diagnostics`. The state the parse is in
    /// when an item starts does not depend on the items before it.
    pub(super) fn parse_raw_item(&mut self, diagnostics: &mut Errors) -> RawItem {
        let first = self.pos;
        let base = self.toks[first].span.start;
        let lenient = self.lenient.len();

        ITEMS_READ.with(|n| n.set(n.get() + 1));

        self.begin_item(first);
        self.recovery = None;

        if let Ok(Some(stmt)) = self.parse_stmt_recovering(None) {
            let mut stmts = std::mem::take(&mut self.hoisted);

            stmts.push(stmt);

            return RawItem {
                stmts,
                lenient: self.lenient.split_off(lenient),
                base,
                first,
                end: self.pos,
                reads_to: self.reads_to(),
                clean: true,
            };
        }

        self.lenient.truncate(lenient);
        self.recovery = Some(Vec::new());

        let mut stmts = Vec::new();

        loop {
            // A rescan of a literal changes the tokens and reads the item again from its start.
            self.begin_item(first);

            let stmt = self
                .parse_stmt_recovering(None)
                .expect("IDE statement recovery always progresses");

            if let Some(stmt) = stmt {
                stmts = std::mem::take(&mut self.hoisted);
                stmts.push(stmt);
            }

            if self.pos > first || !stmts.is_empty() {
                break;
            }

            // No progress: the tokens were rescanned (`recover_multiline_token`). The text is
            // finite, so this happens at most once for an item.
            if self.at_eof() {
                break;
            }
        }

        for d in self.recovery.take().unwrap_or_default() {
            diagnostics.add(d);
        }

        if self.pos == first {
            // Nothing was read: step over the token so the file-level loop ends.
            self.bump();
        }

        self.hoisted.clear();

        RawItem {
            stmts,
            lenient: self.lenient.split_off(lenient),
            base,
            first,
            end: self.pos,
            reads_to: self.reads_to(),
            clean: false,
        }
    }

    /// Puts the parse where it is at the start of a statement of the top level, at `at`.
    pub(super) fn begin_item(&mut self, at: usize) {
        self.pos = at;
        self.reading_items = true;
        self.reads.set(at);
        self.in_list = false;
        self.in_return_type = false;
        self.in_asm_size = false;
        self.array_size_at = usize::MAX;
        self.pending_operator = None;
        self.block_end = usize::MAX;
        self.unclosed_end = None;
        self.pending_notes.clear();
        self.hoisted.clear();
        self.in_code_stmt = false;
        self.assert_cond_has_body = false;
        self.code_in_args = false;
        self.in_aggregate_body = false;
        self.depth = 0;
        self.file_level_depth = 1;
        self.static_if_depth = 0;
    }
}
