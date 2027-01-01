//! The tree a generated program should export: the generator writes each node's text and states
//! what its fields hold, and rendering gives every node its position.

/// A node of the expected tree.
pub type Id = usize;

/// One piece of a node's source text.
pub enum Part {
    Text(String),
    Node(Id),
}

impl From<&str> for Part {
    fn from(s: &str) -> Self {
        Part::Text(s.into())
    }
}

impl From<String> for Part {
    fn from(s: String) -> Self {
        Part::Text(s)
    }
}

impl From<Id> for Part {
    fn from(id: Id) -> Self {
        Part::Node(id)
    }
}

/// What a field of a record should hold.
#[derive(Clone)]
pub enum Expect {
    Int(i64),
    /// An integer of which only the bits in the second number are decided.
    Bits(i64, i64),
    Str(String),
    /// A pointer to this node, which is compared field by field.
    Node(Id),
    /// A list of these nodes, in order.
    Nodes(Vec<Id>),
    /// A pointer to the record of a node that is compared where it is written.
    Same(Id),
    /// A `resolved_declaration`: the declaration node with this name.
    Decl(Id),
    /// Any record of this tag.
    Tag(&'static str),
    /// Checked elsewhere, or not decided by the source.
    Skip,
}

/// How closely a node's position is decided by the contract and the spec.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// The text the node was written as. A closing `;` and, around a parenthesized operand, the
    /// parentheses may or may not be counted.
    Written,
    /// A `struct` or `enum` body: it starts on its first line no later than its `{`, and ends
    /// where written or after the notes that follow.
    Body,
    /// Nothing says where it starts or ends: only the rule that a node covers what it holds.
    Open,
}

/// A position in one file, counted from 1, with the end column after the last character.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Span {
    pub file: usize,
    pub l0: i64,
    pub c0: i64,
    pub l1: i64,
    pub c1: i64,
}

pub struct Node {
    pub tag: &'static str,
    pub parts: Vec<Part>,
    pub fields: Vec<(&'static str, Expect)>,
    /// The node's type as source text, when it has one.
    pub ty: Option<String>,
    /// `node_flags`, of the bits that say how the node was written.
    pub flags: i64,
    /// The name of a declaration.
    pub name: String,
    /// Written where a constant condition means it never runs.
    pub dead: bool,
    /// Written into a string: no node of the program.
    pub forgotten: bool,
    /// Only the tag and position are checked.
    pub opaque: bool,
    pub place: Place,
    pub span: Option<Span>,
}

/// The `node_flags` bits the source text decides.
pub const WRITTEN_FLAGS: i64 = 0x1 | 0x2 | 0x8 | 0x10 | 0x20;

#[derive(Default)]
pub struct Tree {
    pub nodes: Vec<Node>,
    /// How many branches that never run surround what is being written.
    pub dead: usize,
}

impl Tree {
    pub fn add(&mut self, tag: &'static str, parts: Vec<Part>) -> Id {
        self.nodes.push(Node {
            tag,
            parts,
            fields: Vec::new(),
            ty: None,
            flags: 0,
            name: String::new(),
            opaque: false,
            place: Place::Written,
            forgotten: false,
            dead: self.dead > 0,
            span: None,
        });
        self.nodes.len() - 1
    }

    pub fn field(&mut self, id: Id, name: &'static str, expect: Expect) -> Id {
        self.nodes[id].fields.push((name, expect));
        id
    }

    pub fn typed(&mut self, id: Id, ty: impl Into<String>) -> Id {
        self.nodes[id].ty = Some(ty.into());
        id
    }

    /// Whether `id` or anything it holds was written in parentheses.
    pub fn parenthesized(&self, id: Id) -> bool {
        self.nodes[id].flags & 0x10 != 0
            || self.nodes[id]
                .parts
                .iter()
                .any(|part| matches!(part, Part::Node(child) if self.parenthesized(*child)))
    }

    /// A node's source text.
    pub fn text(&self, id: Id) -> String {
        self.nodes[id]
            .parts
            .iter()
            .map(|part| match part {
                Part::Text(text) => text.clone(),
                Part::Node(child) => self.text(*child),
            })
            .collect()
    }

    /// Write `parts` (the file's top level) and give every node in them its position.
    pub fn render(&mut self, file: usize, parts: &[Part]) -> String {
        let mut out = Writer {
            text: String::new(),
            line: 1,
            column: 1,
        };

        self.write(file, parts, &mut out);
        out.text
    }

    fn write(&mut self, file: usize, parts: &[Part], out: &mut Writer) {
        for part in parts {
            match part {
                Part::Text(text) => out.push(text),
                Part::Node(id) => {
                    let (l0, c0) = (out.line, out.column);
                    let inner = std::mem::take(&mut self.nodes[*id].parts);
                    self.write(file, &inner, out);
                    let node = &mut self.nodes[*id];
                    node.parts = inner;
                    node.span = Some(Span {
                        file,
                        l0,
                        c0,
                        l1: out.line,
                        c1: out.column,
                    });
                }
            }
        }
    }
}

struct Writer {
    text: String,
    line: i64,
    column: i64,
}

impl Writer {
    /// Generated programs are ASCII, so a column is a byte.
    fn push(&mut self, text: &str) {
        for byte in text.bytes() {
            if byte == b'\n' {
                self.line += 1;
                self.column = 1;
            } else {
                self.column += 1;
            }
        }

        self.text.push_str(text);
    }
}
