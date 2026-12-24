//! The tree of debugging information entries of one compile unit, and its encoding as `.debug_info`
//! and `.debug_abbrev` (DWARF 4, section 7.5).
//!
//! The entries live in flat vectors: an entry's attributes are a slice of one vector, its children
//! a linked list of indices, so building a unit allocates nothing per entry. Every attribute has
//! the form this crate always writes it in.
#![allow(
    clippy::disallowed_methods,
    reason = "DWARF sections are little-endian by what this crate writes (every target here is), whatever the host"
)]
use jaic::fxhash::HashMap;

use crate::consts::{
    At, DW_AT_STMT_LIST, DW_FORM_ADDR, DW_FORM_EXPRLOC, DW_FORM_FLAG_PRESENT, DW_FORM_REF4,
    DW_FORM_SDATA, DW_FORM_SEC_OFFSET, DW_FORM_STRING, DW_FORM_UDATA, DW_OP_ADDR, DW_TAG_BASE_TYPE,
    Tag,
};
use crate::{Relocation, RelocationTarget, SectionId};

/// The value of an attribute.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Val<'a> {
    /// An unsigned constant (`DW_FORM_udata`): sizes, lines, file numbers, encodings.
    Udata(u64),
    /// A signed constant (`DW_FORM_sdata`).
    Sdata(i64),
    /// A string written in place.
    Str(&'a str),
    /// A string made while describing, by its place in [`Tree::pool`].
    Pooled(u32),
    /// A code address: symbol number and addend.
    Addr(u32, i64),
    /// The address zero, with no relocation.
    Zero,
    /// A reference to another entry of the unit.
    Ref(u32),
    /// A location expression held in [`Tree::exprs`]: start and length.
    Expr(u32, u32),
    /// The expression `DW_OP_addr` of a symbol and addend.
    ExprAddr(u32, i64),
    /// A flag that is set (`DW_FORM_flag_present`).
    Flag,
    /// An offset into another section (`DW_FORM_sec_offset`), relocated by the writer of the
    /// object: the line program of the unit, or a list in `.debug_ranges`.
    Section(SectionId, u32),
}

/// The index of an entry.
pub(crate) type DieId = u32;

const NONE: u32 = u32::MAX;

struct Die {
    tag: Tag,
    parent: u32,
    first_child: u32,
    last_child: u32,
    next: u32,
    attrs: u32,
    len: u8,
    cap: u8,
}

/// The attributes an entry of `tag` can get at most, so its slice is made once.
fn capacity(tag: Tag) -> u8 {
    use crate::consts::{
        DW_TAG_BASE_TYPE, DW_TAG_COMPILE_UNIT, DW_TAG_ENUMERATION_TYPE, DW_TAG_FORMAL_PARAMETER,
        DW_TAG_LEXICAL_BLOCK, DW_TAG_MEMBER, DW_TAG_STRUCTURE_TYPE, DW_TAG_SUBPROGRAM,
        DW_TAG_UNION_TYPE, DW_TAG_VARIABLE,
    };

    match tag {
        DW_TAG_COMPILE_UNIT => 7,
        DW_TAG_SUBPROGRAM => 8,
        DW_TAG_VARIABLE | DW_TAG_MEMBER => 6,
        DW_TAG_FORMAL_PARAMETER => 5,
        DW_TAG_LEXICAL_BLOCK => 4,
        DW_TAG_STRUCTURE_TYPE | DW_TAG_UNION_TYPE | DW_TAG_ENUMERATION_TYPE => 3,
        DW_TAG_BASE_TYPE => 3,
        _ => 3,
    }
}

/// The entries of one unit.
pub(crate) struct Tree<'a> {
    dies: Vec<Die>,
    attrs: Vec<(At, Val<'a>)>,
    /// Strings made while describing (`enum_flags <base>`).
    pub(crate) pool: Vec<String>,
    /// Location expressions, one after another.
    pub(crate) exprs: Vec<u8>,
}

impl<'a> Tree<'a> {
    /// A tree holding only the root entry, tagged `tag`.
    pub(crate) fn new(tag: Tag) -> Self {
        let mut tree = Tree {
            dies: Vec::new(),
            attrs: Vec::new(),
            pool: Vec::new(),
            exprs: Vec::new(),
        };

        tree.push(tag);
        tree
    }

    fn push(&mut self, tag: Tag) -> DieId {
        let cap = capacity(tag);
        let attrs = self.attrs.len() as u32;

        self.attrs
            .extend(std::iter::repeat_n((0, Val::Flag), usize::from(cap)));
        self.dies.push(Die {
            tag,
            parent: NONE,
            first_child: NONE,
            last_child: NONE,
            next: NONE,
            attrs,
            len: 0,
            cap,
        });
        (self.dies.len() - 1) as u32
    }

    /// The root entry.
    pub(crate) fn root(&self) -> DieId {
        0
    }

    /// A new last child of `parent`.
    pub(crate) fn add(&mut self, parent: DieId, tag: Tag) -> DieId {
        let id = self.push(tag);

        self.dies[id as usize].parent = parent;
        let p = &mut self.dies[parent as usize];

        match std::mem::replace(&mut p.last_child, id) {
            NONE => p.first_child = id,
            last => self.dies[last as usize].next = id,
        }

        id
    }

    /// Sets attribute `at` of `id`: in its place when it has one, else after the others.
    pub(crate) fn set(&mut self, id: DieId, at: At, val: Val<'a>) {
        let d = &mut self.dies[id as usize];
        let slice = &mut self.attrs[d.attrs as usize..d.attrs as usize + usize::from(d.len)];

        if let Some(have) = slice.iter_mut().find(|(a, _)| *a == at) {
            have.1 = val;
            return;
        }

        assert!(
            d.len < d.cap,
            "entry {:#x} has more attributes than it has room for",
            d.tag
        );
        self.attrs[(d.attrs + u32::from(d.len)) as usize] = (at, val);
        d.len += 1;
    }

    /// Makes `text` a string value.
    pub(crate) fn pooled(&mut self, text: String) -> Val<'a> {
        self.pool.push(text);
        Val::Pooled((self.pool.len() - 1) as u32)
    }

    /// Appends an expression made by `write` to the pool: its value.
    pub(crate) fn expr(&mut self, write: impl FnOnce(&mut Vec<u8>)) -> Val<'a> {
        let start = self.exprs.len();

        write(&mut self.exprs);
        Val::Expr(start as u32, (self.exprs.len() - start) as u32)
    }
}

pub(crate) fn uleb(out: &mut Vec<u8>, mut v: u64) {
    loop {
        let byte = (v & 0x7f) as u8;

        v >>= 7;

        if v == 0 {
            out.push(byte);
            return;
        }

        out.push(byte | 0x80);
    }
}

pub(crate) fn sleb(out: &mut Vec<u8>, mut v: i64) {
    loop {
        let byte = (v & 0x7f) as u8;

        v >>= 7;

        if (v == 0 && byte & 0x40 == 0) || (v == -1 && byte & 0x40 != 0) {
            out.push(byte);
            return;
        }

        out.push(byte | 0x80);
    }
}

fn uleb_len(v: u64) -> u32 {
    (64 - (v | 1).leading_zeros()).div_ceil(7)
}

fn sleb_len(v: i64) -> u32 {
    let significant = 65
        - (if v < 0 {
            !v
        } else {
            v
        } as u64
            | 1)
        .leading_zeros();

    significant.div_ceil(7)
}

/// What encoding a unit made: its `.debug_info` and `.debug_abbrev` bytes and their relocations.
pub(crate) struct Encoded {
    pub(crate) info: Vec<u8>,
    pub(crate) info_relocs: Vec<Relocation>,
    pub(crate) abbrev: Vec<u8>,
}

impl<'a> Tree<'a> {
    fn string(&self, v: &Val<'_>) -> usize {
        match *v {
            Val::Str(s) => s.len(),
            Val::Pooled(i) => self.pool[i as usize].len(),
            _ => unreachable!("not a string"),
        }
    }

    fn form(v: &Val<'_>) -> u8 {
        match v {
            Val::Udata(_) => DW_FORM_UDATA,
            Val::Sdata(_) => DW_FORM_SDATA,
            Val::Str(_) | Val::Pooled(_) => DW_FORM_STRING,
            Val::Addr(..) | Val::Zero => DW_FORM_ADDR,
            Val::Ref(_) => DW_FORM_REF4,
            Val::Expr(..) | Val::ExprAddr(..) => DW_FORM_EXPRLOC,
            Val::Flag => DW_FORM_FLAG_PRESENT,
            Val::Section(..) => DW_FORM_SEC_OFFSET,
        }
    }

    fn size(&self, v: &Val<'_>, address_size: u8) -> u32 {
        match *v {
            Val::Udata(x) => uleb_len(x),
            Val::Sdata(x) => sleb_len(x),
            Val::Str(_) | Val::Pooled(_) => self.string(v) as u32 + 1,
            Val::Addr(..) | Val::Zero => u32::from(address_size),
            Val::Ref(_) | Val::Section(..) => 4,
            Val::Expr(_, len) => uleb_len(u64::from(len)) + len,
            Val::ExprAddr(..) => {
                let len = 1 + u32::from(address_size);

                uleb_len(u64::from(len)) + len
            }
            Val::Flag => 0,
        }
    }

    /// Calls `visit(id, false)` for each entry in the order they are written, and `visit(id, true)`
    /// after the last child of each entry that has children (where its terminating zero byte goes).
    fn walk(&self, mut visit: impl FnMut(u32, bool)) {
        let mut id = 0_u32;

        loop {
            visit(id, false);
            let d = &self.dies[id as usize];

            if d.first_child != NONE {
                id = d.first_child;
                continue;
            }

            // A leaf: the next sibling, or the end of each parent that had no more children.
            let mut at = id;

            loop {
                let next = self.dies[at as usize].next;

                if next != NONE {
                    id = next;
                    break;
                }

                let parent = self.dies[at as usize].parent;

                if parent == NONE {
                    return;
                }

                visit(parent, true);
                at = parent;
            }
        }
    }

    /// Moves the base types among the root's children to the front, as the output has always had
    /// them (so that typed stack operations could name them by a short offset), keeping the
    /// order within each group.
    fn base_types_first(&mut self) {
        let mut children = Vec::new();
        let mut c = self.dies[0].first_child;

        while c != NONE {
            children.push(c);
            c = self.dies[c as usize].next;
        }

        let (base, rest): (Vec<u32>, Vec<u32>) = children
            .iter()
            .partition(|&&c| self.dies[c as usize].tag == DW_TAG_BASE_TYPE);
        let mut order = base;

        order.extend(rest);

        let mut previous = NONE;

        for &c in &order {
            self.dies[c as usize].next = NONE;

            if previous == NONE {
                self.dies[0].first_child = c;
            } else {
                self.dies[previous as usize].next = c;
            }

            previous = c;
        }

        self.dies[0].last_child = previous;
    }

    fn attrs_of(&self, id: u32) -> &[(At, Val<'a>)] {
        let d = &self.dies[id as usize];

        &self.attrs[d.attrs as usize..d.attrs as usize + usize::from(d.len)]
    }

    /// The unit as `.debug_info` and `.debug_abbrev`; `lines` is the offset of its line program in
    /// `.debug_line`, which the root names last.
    pub(crate) fn encode(&mut self, address_size: u8, lines: u32) -> Encoded {
        self.set(
            0,
            DW_AT_STMT_LIST,
            Val::Section(SectionId::DebugLine, lines),
        );
        self.base_types_first();

        // Pass 1: abbreviations in the order they are first used, then each entry's offset.
        let mut codes: Vec<u32> = vec![0; self.dies.len()];
        let mut offsets: Vec<u32> = vec![0; self.dies.len()];
        let mut table: HashMap<Vec<u8>, u32> = HashMap::default();
        let mut abbrev = Vec::new();
        let mut key = Vec::new();
        let mut at = 11_u32;

        self.walk(|id, close| {
            if close {
                at += 1;
                return;
            }

            let d = &self.dies[id as usize];
            let attrs = self.attrs_of(id);

            key.clear();
            key.extend_from_slice(&d.tag.to_le_bytes());
            key.push(u8::from(d.first_child != NONE));

            for (a, v) in attrs {
                key.extend_from_slice(&a.to_le_bytes());
                key.push(Self::form(v));
            }

            let next = table.len() as u32 + 1;
            let code = if let Some(&code) = table.get(&key) {
                code
            } else {
                {
                    uleb(&mut abbrev, u64::from(next));
                    uleb(&mut abbrev, u64::from(d.tag));
                    abbrev.push(u8::from(d.first_child != NONE));

                    for (a, v) in attrs {
                        uleb(&mut abbrev, u64::from(*a));
                        uleb(&mut abbrev, u64::from(Self::form(v)));
                    }

                    abbrev.extend_from_slice(&[0, 0]);
                    table.insert(key.clone(), next);
                    next
                }
            };

            codes[id as usize] = code;
            offsets[id as usize] = at;
            at += uleb_len(u64::from(code));

            for (_, v) in attrs {
                at += self.size(v, address_size);
            }
        });
        abbrev.push(0);

        // Pass 2: the bytes.
        let mut info = Vec::with_capacity(at as usize);
        let mut relocs = Vec::new();

        info.extend_from_slice(&(at - 4).to_le_bytes());
        info.extend_from_slice(&4_u16.to_le_bytes());
        relocs.push(Relocation {
            offset: info.len(),
            size: 4,
            target: RelocationTarget::Section(SectionId::DebugAbbrev),
            addend: 0,
        });
        info.extend_from_slice(&[0; 4]);
        info.push(address_size);

        self.walk(|id, close| {
            if close {
                info.push(0);
                return;
            }

            uleb(&mut info, u64::from(codes[id as usize]));

            for (_, v) in self.attrs_of(id) {
                self.write(&mut info, &mut relocs, v, address_size, &offsets);
            }
        });

        debug_assert_eq!(info.len() as u32, at);
        Encoded {
            info,
            info_relocs: relocs,
            abbrev,
        }
    }

    fn write(
        &self,
        out: &mut Vec<u8>,
        relocs: &mut Vec<Relocation>,
        v: &Val<'_>,
        address_size: u8,
        offsets: &[u32],
    ) {
        let section_offset = |out: &mut Vec<u8>, relocs: &mut Vec<Relocation>, to, addend| {
            relocs.push(Relocation {
                offset: out.len(),
                size: 4,
                target: RelocationTarget::Section(to),
                addend,
            });
            out.extend_from_slice(&[0; 4]);
        };

        match *v {
            Val::Udata(x) => uleb(out, x),
            Val::Sdata(x) => sleb(out, x),
            Val::Str(s) => {
                out.extend_from_slice(s.as_bytes());
                out.push(0);
            }
            Val::Pooled(i) => {
                out.extend_from_slice(self.pool[i as usize].as_bytes());
                out.push(0);
            }
            Val::Addr(sym, addend) => {
                relocs.push(Relocation {
                    offset: out.len(),
                    size: address_size,
                    target: RelocationTarget::Symbol(sym as usize),
                    addend,
                });
                out.extend(std::iter::repeat_n(0, usize::from(address_size)));
            }
            Val::Zero => out.extend(std::iter::repeat_n(0, usize::from(address_size))),
            Val::Ref(die) => out.extend_from_slice(&offsets[die as usize].to_le_bytes()),
            Val::Expr(start, len) => {
                uleb(out, u64::from(len));
                out.extend_from_slice(&self.exprs[start as usize..(start + len) as usize]);
            }
            Val::ExprAddr(sym, addend) => {
                uleb(out, 1 + u64::from(address_size));
                out.push(DW_OP_ADDR);
                relocs.push(Relocation {
                    offset: out.len(),
                    size: address_size,
                    target: RelocationTarget::Symbol(sym as usize),
                    addend,
                });
                out.extend(std::iter::repeat_n(0, usize::from(address_size)));
            }
            Val::Flag => {}
            Val::Section(to, offset) => section_offset(out, relocs, to, i64::from(offset)),
        }
    }
}
