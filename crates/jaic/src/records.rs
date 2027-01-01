//! Neutral data records handed from the compiler to metaprograms.
//!
//! The compiler cannot write Jai structs into the metaprogram's memory while
//! the metaprogram runs (the metaprogram's interpreter borrows its own
//! compiler), and the target workspace's types are not the metaprogram's
//! types anyway. So syntax trees, type descriptors and messages are exported
//! as records: a tag naming the Jai struct to build (`Code_Ident`,
//! `Type_Info_Struct`, `Message_Import`...) and named fields. Jai code in
//! `stdlib/Compiler/records.jai` turns a record into the struct by reflection,
//! matching fields to members by name.
//!
//! Record ids are global to a top-level compilation, start at 1, and 0 means
//! null. Records live until the compilation ends, so a record id (and the
//! struct the metaprogram built from it) keeps its identity across messages.
use std::cell::{Cell, RefCell};
use std::hash::BuildHasherDefault;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{OnceLock, PoisonError, RwLock};

use crate::builtin_keys::SyntaxKey;
use crate::fxhash::HashMap;
use crate::shared::Shared;

/// One value in a list field, or a scalar field.
#[derive(Clone, Debug)]
pub enum Item {
    /// Integers, enums, bools; floats as their raw bits.
    Int(i64),
    Str(Arc<[u8]>),
    /// Another record (0 = null).
    Ref(i64),
}

/// A field's value, as given to [`Record::set`].
#[derive(Clone, Debug)]
pub enum Field {
    Item(Item),
    List(Vec<Item>),
}

/// A field's value as read back: strings and lists are borrowed from the record.
#[derive(Clone, Copy, Debug)]
pub enum FieldRef<'a> {
    Int(i64),
    Str(&'a Arc<[u8]>),
    /// A record id (0 = null).
    Ref(i64),
    List(List<'a>),
}

/// A list field as read back.
#[derive(Clone, Copy, Debug)]
pub enum List<'a> {
    Items(&'a [Item]),
    /// A list of record ids, kept as plain ids: most lists are.
    Refs(&'a [i64]),
}

impl List<'_> {
    /// The number of elements.
    pub fn len(self) -> usize {
        match self {
            List::Items(items) => items.len(),
            List::Refs(ids) => ids.len(),
        }
    }

    /// Whether there are no elements.
    pub fn is_empty(self) -> bool {
        self.len() == 0
    }

    /// The element at `index`, or `None` past the end.
    pub fn get(self, index: usize) -> Option<Item> {
        match self {
            List::Items(items) => items.get(index).cloned(),
            List::Refs(ids) => ids.get(index).map(|&id| Item::Ref(id)),
        }
    }

    /// The elements in order.
    pub fn iter(self) -> impl Iterator<Item = Item> {
        (0..self.len()).filter_map(move |i| self.get(i))
    }
}

impl FieldRef<'_> {
    /// The value as an [`Item`]; `None` for a list.
    pub fn item(self) -> Option<Item> {
        match self {
            FieldRef::Int(v) => Some(Item::Int(v)),
            FieldRef::Ref(v) => Some(Item::Ref(v)),
            FieldRef::Str(s) => Some(Item::Str(s.clone())),
            FieldRef::List(_) => None,
        }
    }
}

/// A field name, interned in one table for the whole process. Records hold `Rc`s and stay on
/// the thread that made them, but a record can be made on any thread a compile-time run
/// started, so the names must mean the same everywhere.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Name(u16);

struct Names {
    list: Vec<&'static str>,
    by_text: HashMap<&'static str, Name>,
}

static NAMES: RwLock<Names> = RwLock::new(Names {
    list: Vec::new(),
    by_text: HashMap::with_hasher(BuildHasherDefault::new()),
});

/// What this thread has seen of `NAMES`, so that after warm-up no lookup takes the lock: names by
/// text, and a copy of the spellings for `as_str`.
#[derive(Default)]
struct Seen {
    by_text: HashMap<&'static str, Name>,
    list: Vec<&'static str>,
}

/// How many literals [`Name::of`] remembers, one per place. The compiler has a few hundred.
const LITERALS: usize = 1024;

/// A literal by its address and length, and its name. No literal is at address 0.
type Literal = (usize, usize, Name);

thread_local! {
    static SEEN: RefCell<Seen> = RefCell::default();
    static BY_ADDRESS: [Cell<Literal>; LITERALS] =
        const { [const { Cell::new((0, 0, Name(0))) }; LITERALS] };
}

fn names() -> std::sync::RwLockReadGuard<'static, Names> {
    NAMES.read().unwrap_or_else(PoisonError::into_inner)
}

impl Name {
    /// The name `name`, interned on first use.
    #[inline]
    pub fn of(name: &'static str) -> Name {
        let (at, len) = (name.as_ptr().addr(), name.len());

        BY_ADDRESS.with(|places| {
            // Literals lie one after another, so the low bits tell them apart.
            let place = &places[(at ^ (at >> 10)) % LITERALS];
            let (known_at, known_len, id) = place.get();

            if known_at == at && known_len == len {
                return id;
            }

            Name::first_of(name, place)
        })
    }

    /// `Name::of` for a literal that is not at its `place`.
    #[cold]
    fn first_of(name: &'static str, place: &Cell<Literal>) -> Name {
        let id = Name::find(name).unwrap_or_else(|| Name::add(name));

        place.set((name.as_ptr().addr(), name.len(), id));
        id
    }

    /// The name's position in the table: small, dense, the same on every thread.
    pub fn index(self) -> usize {
        self.0 as usize
    }

    /// The name `name` if any field was ever given it.
    pub fn find(name: &str) -> Option<Name> {
        if let Some(id) = SEEN.with_borrow(|seen| seen.by_text.get(name).copied()) {
            return Some(id);
        }

        let (&text, &id) = names().by_text.get_key_value(name)?;

        crate::placement::long_lived(|| SEEN.with_borrow_mut(|seen| seen.by_text.insert(text, id)));
        Some(id)
    }

    /// The name `name`, interned on first use: for names that are not literals, from a
    /// small set (a leaked copy is kept).
    pub fn intern(name: &str) -> Name {
        Name::find(name)
            .unwrap_or_else(|| Name::add(crate::placement::long_lived(|| Box::leak(name.into()))))
    }

    fn add(name: &'static str) -> Name {
        let mut names = NAMES.write().unwrap_or_else(PoisonError::into_inner);

        if let Some(&id) = names.by_text.get(name) {
            return id;
        }

        let id = Name(u16::try_from(names.list.len()).expect("too many record field names"));

        crate::placement::long_lived(|| {
            names.list.push(name);
            names.by_text.insert(name, id);
        });
        id
    }

    /// The text of the name.
    pub fn as_str(self) -> &'static str {
        SEEN.with_borrow_mut(|seen| {
            let at = self.0 as usize;

            if at >= seen.list.len() {
                let names = names();
                let known = seen.list.len();

                crate::placement::long_lived(|| seen.list.extend_from_slice(&names.list[known..]));
            }

            seen.list[at]
        })
    }

    /// The field a syntax attribute is stored in (`__syntax_` and the key's name).
    pub fn syntax(key: SyntaxKey) -> Name {
        static SYNTAX_NAMES: OnceLock<Vec<Name>> = OnceLock::new();
        SYNTAX_NAMES.get_or_init(|| {
            // For the process: not made among the blocks of the compile that asks first.
            crate::placement::long_lived(|| {
                SyntaxKey::ALL
                    .iter()
                    .map(|key| {
                        let member = format!("{key:?}");
                        let mut field = String::from("__syntax_");

                        for (at, c) in member.chars().enumerate() {
                            if c.is_ascii_uppercase() && at > 0 {
                                field.push('_');
                            }

                            field.push(c.to_ascii_lowercase());
                        }

                        Name::intern(&field)
                    })
                    .collect()
            })
        })[key as usize]
    }
}

/// What names a record field: a literal, or a typed syntax attribute.
pub trait FieldKey: Copy {
    /// The interned field name.
    fn name(self) -> Name;
}

impl FieldKey for &'static str {
    fn name(self) -> Name {
        Name::of(self)
    }
}

impl FieldKey for Name {
    fn name(self) -> Name {
        self
    }
}

impl FieldKey for SyntaxKey {
    fn name(self) -> Name {
        Name::syntax(self)
    }
}

/// One field: an integer or record id inline, a string or list by index into the record's
/// `extra`. 16 bytes, where a name and a [`Field`] took 48: syntax trees exported to a
/// metaprogram are most of its compiler's memory.
#[derive(Clone, Copy, Debug)]
struct Slot {
    name: Name,
    kind: u8,
    value: i64,
}

#[derive(Clone, Debug)]
enum Extra {
    Str(Arc<[u8]>),
    List(Vec<Item>),
    Refs(Box<[i64]>),
}

/// Declares [`RecordTag`] from `Variant = "Jai_Struct_Name"` pairs.
macro_rules! record_tags {
    ($($variant:ident = $name:literal,)*) => {
        /// The Jai struct a [`Record`] becomes, named by the struct's own name.
        ///
        /// `stdlib/Compiler/contract-records.jai` (and the prelude's reflection types) define
        /// the structs; the `every_tag_names_a_stdlib_struct` test keeps the two in step.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum RecordTag {
            $($variant,)*
        }

        impl RecordTag {
            /// Every tag.
            pub const ALL: &'static [RecordTag] = &[$(RecordTag::$variant,)*];

            /// The Jai struct's name.
            pub const fn name(self) -> &'static str {
                match self {
                    $(RecordTag::$variant => $name,)*
                }
            }
        }
    };
}

record_tags! {
    BytecodeReport = "Bytecode_Report",
    CodeArgument = "Code_Argument",
    CodeArrayLiteralInfo = "Code_Array_Literal_Info",
    CodeAsm = "Code_Asm",
    CodeBinaryOperator = "Code_Binary_Operator",
    CodeBlock = "Code_Block",
    CodeCase = "Code_Case",
    CodeCast = "Code_Cast",
    CodeCommaSeparatedArgument = "Code_Comma_Separated_Argument",
    CodeCommaSeparatedArguments = "Code_Comma_Separated_Arguments",
    CodeCompoundDeclaration = "Code_Compound_Declaration",
    CodeContext = "Code_Context",
    CodeDeclaration = "Code_Declaration",
    CodeDefer = "Code_Defer",
    CodeDirectiveAddContext = "Code_Directive_Add_Context",
    CodeDirectiveBake = "Code_Directive_Bake",
    CodeDirectiveBindScope = "Code_Directive_Bind_Scope",
    CodeDirectiveBytes = "Code_Directive_Bytes",
    CodeDirectiveCode = "Code_Directive_Code",
    CodeDirectiveExists = "Code_Directive_Exists",
    CodeDirectiveGetScope = "Code_Directive_Get_Scope",
    CodeDirectiveImport = "Code_Directive_Import",
    CodeDirectiveInsert = "Code_Directive_Insert",
    CodeDirectiveLoad = "Code_Directive_Load",
    CodeDirectiveLocation = "Code_Directive_Location",
    CodeDirectiveModify = "Code_Directive_Modify",
    CodeDirectiveModuleParameters = "Code_Directive_Module_Parameters",
    CodeDirectiveOverlay = "Code_Directive_Overlay",
    CodeDirectiveProcedureName = "Code_Directive_Procedure_Name",
    CodeDirectiveRun = "Code_Directive_Run",
    CodeDirectiveSetScope = "Code_Directive_Set_Scope",
    CodeDirectiveThrough = "Code_Directive_Through",
    CodeEnum = "Code_Enum",
    CodeFor = "Code_For",
    CodeIdent = "Code_Ident",
    CodeIf = "Code_If",
    CodeLiteral = "Code_Literal",
    CodeLoopControl = "Code_Loop_Control",
    CodeNode = "Code_Node",
    CodeNote = "Code_Note",
    CodePointerLiteralInfo = "Code_Pointer_Literal_Info",
    CodeProcedureBody = "Code_Procedure_Body",
    CodeProcedureCall = "Code_Procedure_Call",
    CodeMakeVarargs = "Code_Make_Varargs",
    CodeProcedureHeader = "Code_Procedure_Header",
    CodePushContext = "Code_Push_Context",
    CodeReturn = "Code_Return",
    CodeStruct = "Code_Struct",
    CodeStructLiteralInfo = "Code_Struct_Literal_Info",
    CodeTypeInstantiation = "Code_Type_Instantiation",
    CodeUnaryOperator = "Code_Unary_Operator",
    CodeUsing = "Code_Using",
    CodeWhile = "Code_While",
    DistinctPolymorph = "Distinct_Polymorph",
    MessageFailedImport = "Message_Failed_Import",
    MessageFile = "Message_File",
    MessageImport = "Message_Import",
    MessagePerformanceReport = "Message_Performance_Report",
    MessageTypechecked = "Message_Typechecked",
    PolymorphReport = "Polymorph_Report",
    Record = "Record",
    RunDirectiveReport = "Run_Directive_Report",
    SourceCodeLocation = "Source_Code_Location",
    TimeReport = "Time_Report",
    TypeInfo = "Type_Info",
    TypeInfoArray = "Type_Info_Array",
    TypeInfoEnum = "Type_Info_Enum",
    TypeInfoFloat = "Type_Info_Float",
    TypeInfoInteger = "Type_Info_Integer",
    TypeInfoPointer = "Type_Info_Pointer",
    TypeInfoProcedure = "Type_Info_Procedure",
    TypeInfoString = "Type_Info_String",
    TypeInfoStruct = "Type_Info_Struct",
    TypeInfoStructMember = "Type_Info_Struct_Member",
    TypeInfoVariant = "Type_Info_Variant",
    Typechecked = "Typechecked",
}

impl std::fmt::Display for RecordTag {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

/// The fields of one compiler object, handed to a metaprogram as the Jai struct that `tag` names.
#[derive(Clone, Debug)]
pub struct Record {
    pub tag: RecordTag,
    slots: Vec<Slot>,
    extra: Vec<Extra>,
}

impl Record {
    /// An empty record.
    pub fn new(tag: RecordTag) -> Self {
        Record {
            tag,
            slots: Vec::new(),
            extra: Vec::new(),
        }
    }

    /// A record with room for `fields` fields, for one whose size is known up front.
    pub fn with_capacity(tag: RecordTag, fields: usize) -> Self {
        Record {
            tag,
            slots: Vec::with_capacity(fields),
            extra: Vec::new(),
        }
    }

    /// Gives back the room reserved for fields that were never set. A record is kept for the
    /// whole compile, so what it reserved but left empty is held that long too.
    fn fit(&mut self) {
        // Within a quarter of the room is not worth a copy: the allocator rounds sizes up anyway.
        if self.slots.capacity() - self.slots.len() > self.slots.len() / 4 {
            self.slots = self.slots.clone();
        }

        if self.extra.capacity() > self.extra.len() {
            let mut exact = Vec::with_capacity(self.extra.len());

            exact.append(&mut self.extra);
            self.extra = exact;
        }
    }

    fn push(&mut self, name: Name, kind: i64, value: i64) {
        // A reader takes the first field of a name, so a second one is lost.
        debug_assert!(
            self.slots.iter().all(|slot| slot.name != name),
            "a {} was given the field `{}` twice",
            self.tag,
            NAMES.read().unwrap().list[usize::from(name.0)]
        );
        self.slots.push(Slot {
            name,
            kind: kind as u8,
            value,
        });
    }

    fn push_extra(&mut self, extra: Extra) -> i64 {
        self.extra.push(extra);
        self.extra.len() as i64 - 1
    }

    /// Adds an integer field. A name is added once; use `set` to replace its value.
    pub fn int(&mut self, name: impl FieldKey, v: i64) -> &mut Self {
        self.push(name.name(), KIND_INT, v);
        self
    }

    /// Adds a string field.
    pub fn str(&mut self, name: impl FieldKey, s: &[u8]) -> &mut Self {
        let at = self.push_extra(Extra::Str(s.into()));

        self.push(name.name(), KIND_STRING, at);
        self
    }

    /// A pointer field; `0` (null) is left out.
    pub fn ptr(&mut self, name: impl FieldKey, id: i64) -> &mut Self {
        if id != 0 {
            self.push(name.name(), KIND_REF, id);
        }

        self
    }

    /// Adds a list field of `items`.
    pub fn list(&mut self, name: impl FieldKey, items: Vec<Item>) -> &mut Self {
        let at = self.push_extra(Extra::List(items));

        self.push(name.name(), KIND_LIST, at);
        self
    }

    /// Adds a list field of record ids.
    pub fn refs(&mut self, name: impl FieldKey, ids: impl IntoIterator<Item = i64>) -> &mut Self {
        let at = self.push_extra(Extra::Refs(ids.into_iter().collect()));

        self.push(name.name(), KIND_LIST, at);
        self
    }

    fn value(&self, slot: &Slot) -> FieldRef<'_> {
        match (slot.kind as i64, &self.extra.get(slot.value as usize)) {
            (KIND_STRING, Some(Extra::Str(s))) => FieldRef::Str(s),
            (KIND_LIST, Some(Extra::List(items))) => FieldRef::List(List::Items(items)),
            (KIND_LIST, Some(Extra::Refs(ids))) => FieldRef::List(List::Refs(ids)),
            (KIND_REF, _) => FieldRef::Ref(slot.value),
            _ => FieldRef::Int(slot.value),
        }
    }

    /// The field named `name`, or `None` when it is not set.
    pub fn field(&self, name: &str) -> Option<FieldRef<'_>> {
        self.field_named(Name::find(name)?)
    }

    /// How many fields the record has set (a field set twice counts twice).
    pub fn slot_count(&self) -> usize {
        self.slots.len()
    }

    /// The name of the `i`th field in the order they were added.
    pub fn slot_name(&self, i: usize) -> Name {
        self.slots[i].name
    }

    /// The value of the `i`th field in the order they were added.
    pub fn slot_value(&self, i: usize) -> FieldRef<'_> {
        self.value(&self.slots[i])
    }

    /// The first field with `name`, or `None`.
    pub fn field_named(&self, name: Name) -> Option<FieldRef<'_>> {
        let slot = self.slots.iter().find(|s| s.name == name)?;
        Some(self.value(slot))
    }

    /// Sets the field `name` to `field`, replacing an existing field of that name.
    pub fn set(&mut self, name: impl FieldKey, field: Field) {
        let (kind, value) = match field {
            Field::Item(Item::Int(v)) => (KIND_INT, v),
            Field::Item(Item::Ref(v)) => (KIND_REF, v),
            Field::Item(Item::Str(s)) => (KIND_STRING, self.push_extra(Extra::Str(s))),
            Field::List(items) => (KIND_LIST, self.push_extra(Extra::List(items))),
        };
        let id = name.name();

        match self.slots.iter_mut().find(|s| s.name == id) {
            Some(slot) => {
                slot.kind = kind as u8;
                slot.value = value;
            }
            None => self.push(id, kind, value),
        }
    }
}

/// How a field slot's value is stored.
pub const KIND_INT: i64 = 1;

/// A field slot holding the index of a string.
pub const KIND_STRING: i64 = 2;
/// A field slot holding a record id.
pub const KIND_REF: i64 = 3;
/// A field slot holding the index of a list.
pub const KIND_LIST: i64 = 4;

/// How many records one block of the table holds (56 KiB).
const BLOCK: usize = 1024;

/// Every record of one compilation, by id (1, 2, ...).
///
/// Ids are dense and never reused: `stdlib/Compiler` builds each record's struct once and
/// keeps it in an array indexed by id for the rest of the compilation. An exporter takes
/// the records out of the registry while it runs ([`Records::lend`]), because resolving
/// names may run compile-time code that reads and makes records of its own; that code gets
/// a part that draws ids from the same counter, merged back by [`Records::give_back`].
#[derive(Default)]
pub struct Records {
    /// Records by `id - 1 - first`, [`BLOCK`] to a block, so that a table of many thousands never
    /// moves to grow. Every block but the last is full. `None`: an id the other side of a lend
    /// gave out.
    blocks: Vec<Vec<Option<Record>>>,
    /// Ids up to this belong to the records this part was lent from.
    first: usize,
    /// The last id given out, shared by all parts.
    last: Arc<AtomicUsize>,
    /// Mutations of existing record identities, shared across temporary lends.
    changes: Shared<Vec<i64>>,
}

impl Records {
    /// Reserve an id now and fill the record later (records may refer to themselves).
    pub fn reserve(&mut self, tag: RecordTag) -> i64 {
        self.add(Record::new(tag))
    }

    /// Adds `record` and returns its new id.
    pub fn add(&mut self, mut record: Record) -> i64 {
        record.fit();
        let id = self.last.load(Relaxed) + 1;

        self.last.store(id, Relaxed);
        self.put(id, record);
        id as i64
    }

    /// Adds `record` with its own id as the field `name` and returns that id.
    pub fn add_numbered(&mut self, mut record: Record, name: impl FieldKey) -> i64 {
        record.int(name, self.last.load(Relaxed) as i64 + 1);
        self.add(record)
    }

    /// [`Self::add_numbered`] for a copy of a numbered record: the copy's `name` is its own id.
    pub fn add_renumbered(&mut self, mut record: Record, name: impl FieldKey) -> i64 {
        record.set(
            name,
            Field::Item(Item::Int(self.last.load(Relaxed) as i64 + 1)),
        );
        self.add(record)
    }

    /// Makes `record` the contents of `id`, which [`Records::reserve`] gave.
    ///
    /// # Panics
    /// When there is no record `id` here.
    pub fn fill(&mut self, id: i64, mut record: Record) {
        record.fit();
        *self.get_mut(id).expect("a reserved record") = record;
    }

    fn put(&mut self, id: usize, record: Record) {
        let at = id - 1 - self.first;

        let (block, place) = (at / BLOCK, at % BLOCK);

        while self.blocks.len() <= block {
            if let Some(last) = self.blocks.last_mut() {
                last.resize_with(BLOCK, || None);
            }

            // The first grows as it fills: the part left behind by a lend often gets a few.
            let room = if self.blocks.is_empty() {
                0
            } else {
                BLOCK
            };

            self.blocks.push(Vec::with_capacity(room));
        }

        let block = &mut self.blocks[block];

        if block.len() <= place {
            block.resize_with(place + 1, || None);
        }

        block[place] = Some(record);
    }

    fn index(&self, id: i64) -> Option<usize> {
        (id as usize).checked_sub(1 + self.first).filter(|_| id > 0)
    }

    /// Every record here with its id, in the order the ids were given out.
    pub fn iter(&self) -> impl Iterator<Item = (i64, &Record)> {
        let first = self.first;

        // Every block but the last is full, so a record's place among them all is its id's.
        self.blocks
            .iter()
            .flatten()
            .enumerate()
            .filter_map(move |(at, record)| Some(((first + at + 1) as i64, record.as_ref()?)))
    }

    /// The record with `id`, or `None` when there is none here.
    pub fn get(&self, id: i64) -> Option<&Record> {
        let at = self.index(id)?;

        self.blocks.get(at / BLOCK)?.get(at % BLOCK)?.as_ref()
    }

    /// The record with `id` for modification, which counts as a change to it in `changes_since`;
    /// `None` when there is none here.
    pub fn get_mut(&mut self, id: i64) -> Option<&mut Record> {
        let at = self.index(id)?;
        let record = self
            .blocks
            .get_mut(at / BLOCK)?
            .get_mut(at % BLOCK)?
            .as_mut()?;

        self.changes.borrow_mut().push(id);
        Some(record)
    }

    /// The number of changes so far and the ids changed since `cursor` (a number a previous call
    /// returned, or 0), repeats included.
    pub fn changes_since(&self, cursor: usize) -> (usize, Vec<i64>) {
        let changes = self.changes.borrow();
        (changes.len(), changes[cursor..].to_vec())
    }

    /// What tells one table's ids from another's: parts lent from a table share it.
    pub fn numbering(&self) -> Arc<AtomicUsize> {
        self.last.clone()
    }

    /// Take the records out of `slot`, leaving an empty part in their place that numbers
    /// new records after every id given out so far (on either side).
    pub fn lend(slot: &mut Records) -> Records {
        let part = Records {
            blocks: Vec::new(),
            first: slot.last.load(Relaxed),
            last: slot.last.clone(),
            changes: slot.changes.clone(),
        };
        std::mem::replace(slot, part)
    }

    /// Put `records` (from [`Records::lend`]) back in `slot`, with the records added to the
    /// part meanwhile.
    pub fn give_back(slot: &mut Records, records: Records) {
        let part = std::mem::replace(slot, records);

        for (at, record) in part.blocks.into_iter().flatten().enumerate() {
            if let Some(record) = record {
                slot.put(part.first + at + 1, record);
            }
        }
    }

    /// The field `name` of record `id`, or `None` when either is missing.
    pub fn field(&self, id: i64, name: &str) -> Option<FieldRef<'_>> {
        self.get(id)?.field(name)
    }

    /// The syntax attribute `key` of record `id`.
    pub fn syntax_field(&self, id: i64, key: SyntaxKey) -> Option<FieldRef<'_>> {
        self.get(id)?.field_named(key.field())
    }

    /// The item named `name`, or element `index` of the list named `name`.
    pub fn item(&self, id: i64, name: &str, index: Option<usize>) -> Option<Item> {
        match (self.field(id, name)?, index) {
            (FieldRef::List(items), Some(i)) => items.get(i),
            (single, None) => single.item(),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A metaprogram reading the typed tree of a large program makes a record for each node, 140
    /// thousand for a 96 thousand line project, each with about ten fields.
    #[test]
    fn a_record_added_holds_no_room_for_fields_it_never_got() {
        let mut registry = Records::default();
        let mut record = Record::with_capacity(RecordTag::CodeIf, 12);

        record.int("kind", 1).int("serial", 2).str("name", b"x");
        registry.add(record);

        let kept = registry.get(1).unwrap();

        assert_eq!((kept.slots.capacity(), kept.extra.capacity()), (3, 1));
    }

    #[test]
    fn iter_gives_every_record_with_its_id() {
        let mut registry = Records::default();
        let ids: Vec<i64> = (0..BLOCK + 3)
            .map(|_| registry.add(Record::new(RecordTag::CodeIf)))
            .collect();

        assert_eq!(registry.iter().map(|(id, _)| id).collect::<Vec<_>>(), ids);
    }

    /// A new record is no change to an existing one: whoever follows the changes would look at
    /// each node of a tree once more.
    #[test]
    fn a_record_added_with_its_own_number_is_exact_and_no_change() {
        let mut registry = Records::default();

        registry.add(Record::new(RecordTag::CodeIf));
        let mut record = Record::with_capacity(RecordTag::CodeIf, 12);

        record.int("kind", 1);
        let id = registry.add_numbered(record, "serial");
        let kept = registry.get(id).unwrap();

        assert_eq!(id, 2);
        assert!(matches!(kept.field("serial"), Some(FieldRef::Int(2))));
        assert_eq!(kept.slots.capacity(), 2);
        assert_eq!(registry.changes_since(0).0, 0);
    }

    #[test]
    fn the_table_of_records_never_moves_and_has_one_block_spare_at_most() {
        let mut registry = Records::default();

        for _ in 0..2 * BLOCK {
            registry.add(Record::new(RecordTag::CodeIf));
        }

        let early = std::ptr::from_ref(registry.get(BLOCK as i64 + 7).unwrap());

        // Miri reaches several blocks past the first, which is enough to move a list that grows by copying.
        let more = if cfg!(miri) {
            4 * BLOCK
        } else {
            100_000
        };

        for _ in 0..more {
            registry.add(Record::new(RecordTag::CodeIf));
        }

        let room: usize = registry.blocks.iter().map(Vec::capacity).sum();

        assert_eq!(
            early,
            std::ptr::from_ref(registry.get(BLOCK as i64 + 7).unwrap())
        );
        assert!(room < 2 * BLOCK + more + BLOCK, "room for {room}");
        assert!(registry.get(room as i64 + 1).is_none());
    }

    #[test]
    fn a_record_and_its_fields_stay_small() {
        assert!(
            size_of::<Record>() <= 56,
            "Record is {} bytes",
            size_of::<Record>()
        );
        assert!(
            size_of::<Slot>() <= 16,
            "Slot is {} bytes",
            size_of::<Slot>()
        );
        assert!(
            size_of::<Option<Record>>() <= 56,
            "an empty place for a record is {} bytes",
            size_of::<Option<Record>>()
        );
    }

    #[test]
    fn records_made_while_lent_keep_unique_ids() {
        // Found by the `lsp_edits` fuzz target: compile-time code run while `compiler_get_nodes`
        // exported a tree numbered its records from 1 again, and `stdlib/Compiler`, which
        // builds each record's struct once by id, handed it structs of other records.
        let mut registry = Records::default();
        let before = registry.add(Record::new(RecordTag::CodeIf));
        let mut lent = Records::lend(&mut registry);
        let outer = lent.reserve(RecordTag::CodeWhile);
        let nested = registry.add(Record::new(RecordTag::CodeFor));
        let mut deeper = Records::lend(&mut registry);
        let deepest = registry.add(Record::new(RecordTag::CodeBlock));
        let after_nested = deeper.add(Record::new(RecordTag::CodeCase));

        Records::give_back(&mut registry, deeper);
        let last = lent.add(Record::new(RecordTag::CodeCast));

        Records::give_back(&mut registry, lent);
        let ids = [before, outer, nested, deepest, after_nested, last];

        assert_eq!(ids, [1, 2, 3, 4, 5, 6]);

        for (id, tag) in ids.into_iter().zip([
            RecordTag::CodeIf,
            RecordTag::CodeWhile,
            RecordTag::CodeFor,
            RecordTag::CodeBlock,
            RecordTag::CodeCase,
            RecordTag::CodeCast,
        ]) {
            assert_eq!(registry.get(id).map(|r| r.tag), Some(tag), "record {id}");
        }

        assert!(registry.get(0).is_none() && registry.get(7).is_none());
    }

    /// Struct names defined in the Jai sources the tags draw from, nested ones included.
    fn stdlib_struct_names(files: &[&str]) -> std::collections::BTreeSet<String> {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../stdlib");
        let mut names = std::collections::BTreeSet::new();

        for file in files {
            let text = std::fs::read_to_string(root.join(file)).unwrap();

            for line in text.lines() {
                if let Some((name, rest)) = line.trim_start().split_once("::")
                    && rest.trim_start().starts_with("struct")
                {
                    names.insert(name.trim().to_string());
                }
            }
        }

        names
    }

    const TAG_SOURCES: &[&str] = &[
        "Compiler/contract-records.jai",
        "prelude/reflection.jai",
        "prelude/diagnostics.jai",
    ];

    #[test]
    fn every_tag_names_a_stdlib_struct() {
        let structs = stdlib_struct_names(TAG_SOURCES);

        for tag in RecordTag::ALL {
            assert!(
                structs.contains(tag.name()),
                "{tag} is not a struct in the stdlib"
            );
        }
    }

    /// The syntax-node structs the compiler has no export for yet.
    const UNEXPORTED_NODES: &[&str] = &[
        "Code_Directive_Context_Type",
        "Code_Directive_Library",
        "Code_Directive_Poke_Name",
        "Code_Directive_Wildcard",
        "Code_Expression_Query",
        "Code_Extract",
        "Code_Placeholder",
        "Code_Resolved_Overload",
        "Code_Scope_Entry",
        "Code_Type_Definition",
        "Code_Type_Query",
    ];

    #[test]
    fn every_stdlib_syntax_node_has_a_tag_or_is_listed_unexported() {
        let tags: std::collections::BTreeSet<_> = RecordTag::ALL.iter().map(|t| t.name()).collect();

        for name in stdlib_struct_names(&["Compiler/contract-records.jai"]) {
            if name.starts_with("Code_") {
                assert!(
                    tags.contains(name.as_str()) ^ UNEXPORTED_NODES.contains(&name.as_str()),
                    "{name} must be exactly one of a RecordTag and an unexported node"
                );
            }
        }
    }
}
