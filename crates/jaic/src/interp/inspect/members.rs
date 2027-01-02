//! What a value is made of, as the program names it: the members `using` lends to a struct, the
//! member the tag of a tagged union selects, the members of the context, and the entries of a
//! table.
use super::{Child, Field, Memory, Place, Shape, TypeRef, Types, le, sign_extend, summary};

/// Which member of a tagged union holds a value, by what its tag member holds.
#[derive(Clone, Debug)]
pub struct Tags {
    /// The tag, an index into the fields.
    pub tag: usize,
    /// Each tag value and the index of the field it selects. A value can select several.
    pub cases: Vec<(TagValue, usize)>,
}

/// A value of a tagged union's tag.
#[derive(Clone, Copy, Debug)]
pub enum TagValue {
    /// The bytes of an enum or integer tag, or of a `Type` tag read from `Type_Info`.
    Bits(u64),
    /// The type a `Type` tag holds.
    Type(TypeRef),
}

/// Whether the tag at `place` holds `value`. `None` when the tag cannot be read.
fn holds(types: &impl Types, memory: &impl Memory, place: Place, value: TagValue) -> Option<bool> {
    let size = (types.size(place.ty) as usize).clamp(1, 8);
    let read = le(&memory.read(place.addr, size)?);

    Some(match value {
        TagValue::Bits(bits) => read == bits & (u64::MAX >> (64 - 8 * size)),
        // Two descriptions of one type: the tag's `Type_Info` and the debug type of the case.
        TagValue::Type(ty) => {
            read != 0 && {
                let info = super::INFO | read;

                types.name(info) == types.name(ty) && types.size(info) == types.size(ty)
            }
        }
    })
}

/// The members of the struct at `place` that it is shown with: of a tagged union, those the tag
/// selects; of the context, what `using` lends it in place of the member itself.
pub(super) fn shown(types: &impl Types, memory: &impl Memory, place: Place) -> Vec<Child> {
    let Shape::Struct {
        fields,
        tags,
        ..
    } = types.shape(place.ty)
    else {
        return Vec::new();
    };
    let selected = |at: usize| {
        let Some(tags) = &tags else {
            return true;
        };
        let Some(tag) = fields.get(tags.tag) else {
            return true;
        };
        let tag = Place {
            addr: place.addr + tag.offset,
            ty: tag.ty,
        };
        let mut cases = tags
            .cases
            .iter()
            .filter(|(_, field)| *field == at)
            .peekable();

        // A member no tag value selects is there whatever the tag holds.
        cases.peek().is_none()
            || cases.any(|&(value, _)| holds(types, memory, tag, value).unwrap_or(true))
    };
    let context = types.name(place.ty) == "Context";
    let mut members = Vec::new();

    for (at, field) in fields.iter().enumerate() {
        if !selected(at) {
            continue;
        }

        let child = Child {
            name: field.name.clone(),
            place: Place {
                addr: place.addr + field.offset,
                ty: field.ty,
            },
        };

        if context && field.using && matches!(types.shape(field.ty), Shape::Struct { .. }) {
            members.extend(shown(types, memory, child.place));
        } else {
            members.push(child);
        }
    }

    members
}

/// The members that lead from a struct of type `ty` to its member `name`: the member itself, or
/// the `using` members it is reached through, the shallowest way first.
pub fn path_to(types: &impl Types, ty: TypeRef, name: &str) -> Option<Vec<Field>> {
    let mut seen = vec![ty];
    let mut next = vec![(ty, Vec::new())];

    while !next.is_empty() {
        let mut deeper = Vec::new();

        for (ty, way) in next {
            let Shape::Struct {
                fields, ..
            } = types.shape(ty)
            else {
                continue;
            };

            if let Some(found) = fields.iter().find(|field| field.name == name) {
                let mut way = way;

                way.push(found.clone());

                return Some(way);
            }

            for field in fields.into_iter().filter(|field| field.using) {
                // A `using` pointer lends the members of what it points to.
                let mut holder = field.ty;

                while let Shape::Pointer(to) = types.shape(holder) {
                    holder = to;
                }

                if !seen.contains(&holder) {
                    seen.push(holder);

                    let mut way = way.clone();

                    way.push(field);
                    deeper.push((holder, way));
                }
            }
        }

        next = deeper;
    }

    None
}

/// The smallest hash of a table's entry that holds a value (`stdlib/Hash_Table`).
const FIRST_VALID_HASH: u64 = 2;

/// The most bytes of a table's slots that are looked through.
const MOST_SLOT_BYTES: u64 = 16 << 20;

/// A `Table`: how many entries it says it has, and how its slots are laid out.
pub(super) struct Table {
    pub count: u64,
    slots: u64,
    data: u64,
    size: u64,
    hash: Field,
    key: Field,
    value: Field,
}

impl Table {
    pub(super) fn at(types: &impl Types, memory: &impl Memory, place: Place) -> Option<Self> {
        let name = types.name(place.ty);

        if !(name.starts_with("Table(") && name.ends_with(')')) {
            return None;
        }

        let Shape::Struct {
            fields, ..
        } = types.shape(place.ty)
        else {
            return None;
        };
        let field = |fields: &[Field], name: &str| fields.iter().find(|f| f.name == name).cloned();
        let entries = field(&fields, "entries")?;
        let Shape::View(entry) = types.shape(entries.ty) else {
            return None;
        };
        let Shape::Struct {
            fields: members, ..
        } = types.shape(entry)
        else {
            return None;
        };
        let count = memory.read(place.addr + field(&fields, "count")?.offset, 8)?;
        let header = memory.read(place.addr + entries.offset, 16)?;

        Some(Self {
            count: sign_extend(le(&count), 8).max(0) as u64,
            slots: sign_extend(le(&header[..8]), 8).max(0) as u64,
            data: le(&header[8..]),
            size: types.size(entry),
            hash: field(&members, "hash")?,
            key: field(&members, "key")?,
            value: field(&members, "value")?,
        })
    }

    /// The entries from the `start`th on, at most `count`, each the value named by its key.
    pub(super) fn entries(
        &self,
        types: &impl Types,
        memory: &impl Memory,
        start: u64,
        count: u64,
    ) -> Vec<Child> {
        // Slots are read a block at a time: a read of the stopped program is a round trip.
        const BLOCK: u64 = 256;
        let slots = self.slots.min(MOST_SLOT_BYTES / self.size.max(1));
        let mut found = Vec::new();
        let mut skip = start;
        let mut left = count.min(self.count.saturating_sub(start));
        let mut from = 0;

        while left > 0 && from < slots {
            let here = BLOCK.min(slots - from);
            let Some(bytes) =
                memory.read(self.data + from * self.size, (here * self.size) as usize)
            else {
                break;
            };

            for slot in 0..here {
                let at = (slot * self.size + self.hash.offset) as usize;
                let occupied = bytes
                    .get(at..at + 4)
                    .is_some_and(|hash| le(hash) >= FIRST_VALID_HASH);

                if !occupied || left == 0 {
                    continue;
                }

                if skip > 0 {
                    skip -= 1;
                    continue;
                }

                let entry = self.data + (from + slot) * self.size;
                let key = Place {
                    addr: entry + self.key.offset,
                    ty: self.key.ty,
                };

                found.push(Child {
                    name: format!("[{}]", summary(types, memory, key)),
                    place: Place {
                        addr: entry + self.value.offset,
                        ty: self.value.ty,
                    },
                });
                left -= 1;
            }

            from += here;
        }

        found
    }
}
