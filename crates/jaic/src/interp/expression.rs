//! Expressions over a stopped program, shared by the compile-time debugger and `jacket debug`:
//! names, `.member`, `[index]`, `*p`, `p.*`, casts, literals, arithmetic, the comparisons and
//! `&&`, `||`, `!`, grouped as the language groups them. Evaluating reads memory and never calls
//! code.
use super::inspect::{self, Memory, Place, Scalar, Shape, TypeRef, Types};

/// What an expression came to.
#[derive(Clone, Debug)]
pub enum Value {
    /// A value in the program's memory.
    Place(Place),
    /// A computed value.
    Scalar(Scalar),
    /// A pointer a cast made: the address, and the type it now points to.
    Pointer {
        addr: u64,
        to: TypeRef,
    },
}

/// The value of `text`, with `local` naming the variables of the frame it is read in.
///
/// # Errors
/// What in the expression cannot be read, in words for the person who typed it.
pub fn evaluate(
    types: &impl Types,
    memory: &impl Memory,
    local: &dyn Fn(&str) -> Option<Place>,
    text: &str,
) -> Result<Value, String> {
    let tree = parse(text)?;

    Frame {
        types,
        memory,
        local,
    }
    .value(&tree)
}

/// Whether the condition `text` is true, not zero, not null or not empty.
///
/// # Errors
/// As [`evaluate`], and when the value is none of a number, a bool, a pointer or text.
pub fn holds(
    types: &impl Types,
    memory: &impl Memory,
    local: &dyn Fn(&str) -> Option<Place>,
    text: &str,
) -> Result<bool, String> {
    let tree = parse(text)?;
    let frame = Frame {
        types,
        memory,
        local,
    };

    frame.truthy(&frame.value(&tree)?)
}

/// A scalar as the debuggers show it.
pub fn scalar_text(scalar: &Scalar) -> String {
    match scalar {
        Scalar::Int(n) => n.to_string(),
        Scalar::Float(f) => f.to_string(),
        Scalar::Bool(b) => b.to_string(),
        Scalar::Text(t) => format!("{t:?}"),
        Scalar::Pointer(0) => "null".into(),
        Scalar::Pointer(p) => format!("{p:#x}"),
    }
}

/// An expression as written.
enum Tree {
    Literal(Scalar),
    Name(String),
    Not(Box<Tree>),
    Negate(Box<Tree>),
    Complement(Box<Tree>),
    Deref(Box<Tree>),
    Member(Box<Tree>, String),
    Index(Box<Tree>, Box<Tree>),
    Cast(Target, Box<Tree>),
    /// A call, which is read only to say that it is not run.
    Call(Box<Tree>),
    Binary(Op, Box<Tree>, Box<Tree>),
}

/// The type of a cast: how many `*`, then the name.
struct Target {
    stars: usize,
    name: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Op {
    Or,
    And,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    Add,
    Sub,
    Rem,
    Mul,
    Div,
    BitAnd,
    BitOr,
    BitXor,
    Shl,
    Shr,
}

/// The binary operators, longer spellings before their prefixes, each with how tightly it binds
/// (the language's levels: the bit operators bind tightest).
const OPERATORS: [(&str, Op, u8); 18] = [
    ("||", Op::Or, 1),
    ("&&", Op::And, 2),
    ("==", Op::Eq, 3),
    ("!=", Op::Ne, 3),
    ("<<", Op::Shl, 8),
    (">>", Op::Shr, 8),
    ("<=", Op::Le, 4),
    (">=", Op::Ge, 4),
    ("<", Op::Lt, 4),
    (">", Op::Gt, 4),
    ("+", Op::Add, 5),
    ("-", Op::Sub, 5),
    ("%", Op::Rem, 6),
    ("*", Op::Mul, 7),
    ("/", Op::Div, 7),
    ("&", Op::BitAnd, 8),
    ("|", Op::BitOr, 8),
    ("^", Op::BitXor, 8),
];

/// How deep an expression may nest, so that a long line of `(` cannot exhaust the stack.
const DEPTH: usize = 100;

fn parse(text: &str) -> Result<Tree, String> {
    let mut parser = Parser {
        text,
        at: 0,
        depth: 0,
    };
    let tree = parser.expression(1)?;

    parser.skip();

    if parser.at < text.len() {
        return Err(format!(
            "cannot read `{}` in the expression",
            &text[parser.at..]
        ));
    }

    Ok(tree)
}

struct Parser<'a> {
    text: &'a str,
    at: usize,
    depth: usize,
}

impl<'a> Parser<'a> {
    fn rest(&self) -> &'a str {
        &self.text[self.at..]
    }

    fn skip(&mut self) {
        self.at = self.text.len() - self.rest().trim_start().len();
    }

    fn peek_is(&mut self, token: &str) -> bool {
        self.skip();
        self.rest().starts_with(token)
    }

    fn eat(&mut self, token: &str) -> bool {
        let found = self.peek_is(token);

        if found {
            self.at += token.len();
        }

        found
    }

    fn expect(&mut self, token: &str) -> Result<(), String> {
        if self.eat(token) {
            Ok(())
        } else {
            Err(format!("`{token}` is missing"))
        }
    }

    /// The run of letters, digits and `_` here, which may be empty.
    fn word(&mut self) -> &'a str {
        self.skip();

        let rest = self.rest();
        let len = rest
            .find(|c: char| !(c.is_alphanumeric() || c == '_'))
            .unwrap_or(rest.len());

        self.at += len;

        &rest[..len]
    }

    /// An expression of operators that bind at least as tightly as `level`.
    fn expression(&mut self, level: u8) -> Result<Tree, String> {
        self.depth += 1;

        if self.depth > DEPTH {
            return Err("the expression is nested too deeply".into());
        }

        let mut left = self.unary()?;

        loop {
            self.skip();

            let Some(&(token, op, binds)) = OPERATORS
                .iter()
                .find(|(token, ..)| self.rest().starts_with(token))
            else {
                break;
            };

            if binds < level {
                break;
            }

            self.at += token.len();

            let right = self.expression(binds + 1)?;

            left = Tree::Binary(op, Box::new(left), Box::new(right));
        }

        self.depth -= 1;

        Ok(left)
    }

    fn unary(&mut self) -> Result<Tree, String> {
        self.depth += 1;

        if self.depth > DEPTH {
            return Err("the expression is nested too deeply".into());
        }

        let tree = if self.peek_is("!") && !self.peek_is("!=") {
            self.at += 1;
            Tree::Not(Box::new(self.unary()?))
        } else if self.eat("-") {
            Tree::Negate(Box::new(self.unary()?))
        } else if self.eat("~") {
            Tree::Complement(Box::new(self.unary()?))
        } else if self.eat("*") {
            Tree::Deref(Box::new(self.unary()?))
        } else {
            self.postfix()?
        };

        self.depth -= 1;

        Ok(tree)
    }

    fn postfix(&mut self) -> Result<Tree, String> {
        let mut tree = self.primary()?;

        loop {
            if self.eat(".*") {
                tree = Tree::Deref(Box::new(tree));
            } else if self.eat(".(") {
                let target = self.target()?;

                self.expect(")")?;
                tree = Tree::Cast(target, Box::new(tree));
            } else if self.eat(".") {
                let name = self.word();

                if name.is_empty() {
                    return Err("a member name must follow `.`".into());
                }

                tree = Tree::Member(Box::new(tree), name.into());
            } else if self.eat("[") {
                let index = self.expression(1)?;

                self.expect("]")?;
                tree = Tree::Index(Box::new(tree), Box::new(index));
            } else if self.eat("(") {
                let mut open = 1;

                while open > 0 {
                    let next = self.rest().chars().next().ok_or("`)` is missing")?;

                    self.at += next.len_utf8();
                    open += i32::from(next == '(') - i32::from(next == ')');
                }

                tree = Tree::Call(Box::new(tree));
            } else {
                return Ok(tree);
            }
        }
    }

    fn target(&mut self) -> Result<Target, String> {
        let mut stars = 0;

        while self.eat("*") {
            stars += 1;
        }

        let name = self.word();

        if name.is_empty() {
            return Err("a cast needs a type".into());
        }

        Ok(Target {
            stars,
            name: name.into(),
        })
    }

    fn primary(&mut self) -> Result<Tree, String> {
        self.skip();

        let rest = self.rest();
        let Some(first) = rest.chars().next() else {
            return Err(if self.text.trim().is_empty() {
                "the expression is empty".into()
            } else {
                format!("cannot read `{}`: its end is missing", self.text)
            });
        };

        if first == '(' {
            self.at += 1;

            let tree = self.expression(1)?;

            self.expect(")")?;

            return Ok(tree);
        }

        if first == '"' {
            let end = rest[1..].find('"').ok_or("the string is not closed")?;

            self.at += end + 2;

            return Ok(Tree::Literal(Scalar::Text(rest[1..=end].into())));
        }

        if first.is_ascii_digit() {
            return self.number().map(Tree::Literal);
        }

        let name = self.word();

        match name {
            "" => Err(format!("cannot read `{rest}`")),
            "true" => Ok(Tree::Literal(Scalar::Bool(true))),
            "false" => Ok(Tree::Literal(Scalar::Bool(false))),
            "null" => Ok(Tree::Literal(Scalar::Pointer(0))),
            "cast" => {
                self.expect("(")?;

                let target = self.target()?;

                self.expect(")")?;

                Ok(Tree::Cast(target, Box::new(self.unary()?)))
            }
            _ => Ok(Tree::Name(name.into())),
        }
    }

    fn number(&mut self) -> Result<Scalar, String> {
        let start = self.at;
        let mut word = self.word();
        let radix = match word.get(..2) {
            Some("0x") => 16,
            Some("0b") => 2,
            _ => 10,
        };

        // A dot followed by a digit is part of the number; any other dot starts a member.
        if radix == 10
            && self.rest().starts_with('.')
            && self.rest()[1..].starts_with(|c: char| c.is_ascii_digit())
        {
            self.at += 1;
            self.word();
            word = &self.text[start..self.at];
        }

        let digits = word.replace('_', "");
        let bad = || format!("`{word}` is not a number");

        if radix != 10 {
            return i128::from_str_radix(&digits[2..], radix)
                .map(Scalar::Int)
                .map_err(|_| bad());
        }

        digits
            .parse()
            .map(Scalar::Int)
            .or_else(|_| digits.parse().map(Scalar::Float))
            .map_err(|_| bad())
    }
}

/// What an expression is read against.
struct Frame<'a, T: Types, M: Memory> {
    types: &'a T,
    memory: &'a M,
    local: &'a dyn Fn(&str) -> Option<Place>,
}

impl<T: Types, M: Memory> Frame<'_, T, M> {
    fn value(&self, tree: &Tree) -> Result<Value, String> {
        let scalar = |s| Ok(Value::Scalar(s));

        match tree {
            Tree::Literal(s) => scalar(s.clone()),
            Tree::Name(name) => (self.local)(name)
                .map(Value::Place)
                .ok_or_else(|| format!("`{name}` is not a variable of this frame")),
            Tree::Not(of) => scalar(Scalar::Bool(!self.truthy(&self.value(of)?)?)),
            Tree::Negate(of) => match self.scalar_of(&self.value(of)?)? {
                Scalar::Int(n) => n
                    .checked_neg()
                    .map(|n| Value::Scalar(Scalar::Int(n)))
                    .ok_or_else(|| "the number is too large".into()),
                Scalar::Float(f) => scalar(Scalar::Float(-f)),
                _ => Err("only a number can be negated".into()),
            },
            Tree::Complement(of) => match self.scalar_of(&self.value(of)?)? {
                Scalar::Int(n) => scalar(Scalar::Int(!n)),
                _ => Err("bit operators need whole numbers".into()),
            },
            Tree::Deref(of) => Ok(Value::Place(self.deref(&self.value(of)?)?)),
            Tree::Member(of, name) => self.member(&self.value(of)?, name),
            Tree::Index(of, index) => self.index(&self.value(of)?, &self.value(index)?),
            Tree::Cast(target, of) => self.cast(target, &self.value(of)?),
            Tree::Call(callee) => {
                self.value(callee)?;

                Err("a call is not run here".into())
            }
            Tree::Binary(op @ (Op::Or | Op::And), a, b) => {
                let left = self.truthy(&self.value(a)?)?;

                // The right side is read only when the left one does not decide.
                scalar(Scalar::Bool(if left == (*op == Op::Or) {
                    left
                } else {
                    self.truthy(&self.value(b)?)?
                }))
            }
            Tree::Binary(op, a, b) => {
                let a = self.scalar_of(&self.value(a)?)?;
                let b = self.scalar_of(&self.value(b)?)?;

                binary(*op, &a, &b).map(Value::Scalar)
            }
        }
    }

    fn scalar_of(&self, value: &Value) -> Result<Scalar, String> {
        match value {
            Value::Scalar(s) => Ok(s.clone()),
            Value::Pointer {
                addr, ..
            } => Ok(Scalar::Pointer(*addr)),
            Value::Place(place) => {
                inspect::scalar(self.types, self.memory, *place).ok_or_else(|| {
                    format!(
                        "`{}` is not a number, a bool or text",
                        self.types.name(place.ty)
                    )
                })
            }
        }
    }

    fn truthy(&self, value: &Value) -> Result<bool, String> {
        Ok(match self.scalar_of(value)? {
            Scalar::Bool(b) => b,
            Scalar::Int(n) => n != 0,
            Scalar::Pointer(p) => p != 0,
            Scalar::Float(f) => f != 0.0,
            Scalar::Text(t) => !t.is_empty(),
        })
    }

    fn word_at(&self, addr: u64) -> Result<u64, String> {
        let bytes = self
            .memory
            .read(addr, 8)
            .and_then(|b| <[u8; 8]>::try_from(b).ok())
            .ok_or("the value cannot be read")?;

        #[allow(
            clippy::disallowed_methods,
            reason = "every system a debugger runs on here is little-endian"
        )]
        let word = u64::from_le_bytes(bytes);

        Ok(word)
    }

    /// The value `value` points to.
    fn deref(&self, value: &Value) -> Result<Place, String> {
        let (addr, ty) = match value {
            Value::Pointer {
                addr,
                to,
            } => (*addr, *to),
            Value::Place(place) => {
                let Shape::Pointer(to) = self.types.shape(place.ty) else {
                    return Err(format!("`{}` is not a pointer", self.types.name(place.ty)));
                };

                (self.word_at(place.addr)?, to)
            }
            Value::Scalar(_) => return Err("only a pointer can be dereferenced".into()),
        };

        if addr == 0 {
            return Err("the pointer is null".into());
        }

        Ok(Place {
            addr,
            ty,
        })
    }

    /// The place members and indexes look in: what the pointers lead to, as in the language.
    fn through_pointers(&self, value: &Value) -> Result<Option<Place>, String> {
        let mut place = match value {
            Value::Place(place) => *place,
            Value::Pointer {
                ..
            } => self.deref(value)?,
            Value::Scalar(_) => return Ok(None),
        };

        while let Shape::Pointer(_) = self.types.shape(place.ty) {
            place = self.deref(&Value::Place(place))?;
        }

        Ok(Some(place))
    }

    fn member(&self, value: &Value, name: &str) -> Result<Value, String> {
        let Some(place) = self.through_pointers(value)? else {
            return Err(format!("a number has no member `{name}`"));
        };
        let missing = || format!("`{}` has no member `{name}`", self.types.name(place.ty));

        match self.types.shape(place.ty) {
            Shape::Struct {
                fields, ..
            } => fields
                .iter()
                .find(|f| f.name == name)
                .map(|f| {
                    Value::Place(Place {
                        addr: place.addr + f.offset,
                        ty: f.ty,
                    })
                })
                .ok_or_else(missing),
            Shape::String | Shape::View(_) | Shape::Resizable(_) if name == "count" => Ok(
                Value::Scalar(Scalar::Int(i128::from(self.word_at(place.addr)? as i64))),
            ),
            _ => Err(missing()),
        }
    }

    fn index(&self, value: &Value, index: &Value) -> Result<Value, String> {
        let Some(place) = self.through_pointers(value)? else {
            return Err("only an array, view or string can be indexed".into());
        };
        let Scalar::Int(i) = self.scalar_of(index)? else {
            return Err("an index must be a whole number".into());
        };
        let (count, indexed) = inspect::child_count(self.types, self.memory, place);
        let out_of_range = || format!("index {i} is outside 0..{count}");
        let at = u64::try_from(i).ok().filter(|&at| indexed && at < count);

        inspect::children(
            self.types,
            self.memory,
            place,
            at.ok_or_else(out_of_range)?,
            1,
        )
        .into_iter()
        .next()
        .map(|c| Value::Place(c.place))
        .ok_or_else(out_of_range)
    }

    fn cast(&self, target: &Target, value: &Value) -> Result<Value, String> {
        let name = target.name.as_str();
        let scalar = self.scalar_of(value);

        if target.stars > 0 {
            let to = (target.stars == 1)
                .then(|| self.types.named(name))
                .flatten()
                .ok_or_else(|| {
                    let stars = "*".repeat(target.stars - 1);

                    match self.types.namesakes(name) {
                        several @ 2.. => format!(
                            "`{name}` names {several} different types of this program, so a cast cannot choose one"
                        ),
                        _ => format!("there is no type `{stars}{name}` to cast to"),
                    }
                })?;
            let addr = match scalar? {
                Scalar::Pointer(p) => p,
                Scalar::Int(n) => u64::try_from(n).map_err(|_| "an address cannot be negative")?,
                _ => return Err("only a pointer or a whole number is an address".into()),
            };

            return Ok(Value::Pointer {
                addr,
                to,
            });
        }

        let number = match scalar? {
            Scalar::Bool(b) => Scalar::Int(i128::from(b)),
            Scalar::Pointer(p) => Scalar::Int(i128::from(p)),
            Scalar::Text(_) => return Err(format!("text cannot be cast to `{name}`")),
            other => other,
        };
        let (bits, signed) = match name {
            "bool" => {
                return Ok(Value::Scalar(Scalar::Bool(match number {
                    Scalar::Int(n) => n != 0,
                    Scalar::Float(f) => f != 0.0,
                    _ => false,
                })));
            }
            "float" | "float32" | "float64" => {
                let f = match number {
                    Scalar::Int(n) => n as f64,
                    Scalar::Float(f) => f,
                    _ => 0.0,
                };

                return Ok(Value::Scalar(Scalar::Float(if name == "float64" {
                    f
                } else {
                    f64::from(f as f32)
                })));
            }
            "s8" => (8, true),
            "s16" => (16, true),
            "s32" => (32, true),
            "s64" | "int" => (64, true),
            "u8" => (8, false),
            "u16" => (16, false),
            "u32" => (32, false),
            "u64" => (64, false),
            _ => return Err(format!("there is no type `{name}` to cast to")),
        };
        let n = match number {
            Scalar::Int(n) => n,
            Scalar::Float(f) if f.is_finite() => f.trunc() as i128,
            _ => return Err(format!("that does not fit `{name}`")),
        };
        let (low, high) = if signed {
            (-(1_i128 << (bits - 1)), (1_i128 << (bits - 1)) - 1)
        } else {
            (0, (1_i128 << bits) - 1)
        };

        if n < low || n > high {
            return Err(format!("{n} does not fit `{name}`"));
        }

        Ok(Value::Scalar(Scalar::Int(n)))
    }
}

/// A comparison or arithmetic on two read values.
fn binary(op: Op, a: &Scalar, b: &Scalar) -> Result<Scalar, String> {
    use Scalar::{Bool, Float, Int, Pointer, Text};

    if matches!(op, Op::Eq | Op::Ne | Op::Lt | Op::Le | Op::Gt | Op::Ge) {
        let order = match (a, b) {
            (Text(x), Text(y)) => x.partial_cmp(y),
            (Float(x), Float(y)) => x.partial_cmp(y),
            (Float(x), Int(y)) => x.partial_cmp(&(*y as f64)),
            (Int(x), Float(y)) => (*x as f64).partial_cmp(y),
            (Bool(x), Bool(y)) => x.partial_cmp(y),
            (Pointer(x), Pointer(y)) => x.partial_cmp(y),
            (Pointer(x), Int(y)) => i128::from(*x).partial_cmp(y),
            (Int(x), Pointer(y)) => x.partial_cmp(&i128::from(*y)),
            (Int(x), Int(y)) => x.partial_cmp(y),
            _ => return Err("cannot compare a number with text".into()),
        };

        return Ok(Bool(order.is_some_and(|o| match op {
            Op::Eq => o.is_eq(),
            Op::Ne => o.is_ne(),
            Op::Le => o.is_le(),
            Op::Ge => o.is_ge(),
            Op::Lt => o.is_lt(),
            _ => o.is_gt(),
        })));
    }

    let bit_operator = matches!(op, Op::BitAnd | Op::BitOr | Op::BitXor | Op::Shl | Op::Shr);

    match (a, b) {
        (&Int(x), &Int(y)) => whole(op, x, y).map(Int),
        (Int(_) | Float(_), Int(_) | Float(_)) if bit_operator => {
            Err("bit operators need whole numbers".into())
        }
        (&Float(x), &Float(y)) => Ok(Float(real(op, x, y))),
        (&Float(x), &Int(y)) => Ok(Float(real(op, x, y as f64))),
        (&Int(x), &Float(y)) => Ok(Float(real(op, x as f64, y))),
        _ => Err("arithmetic needs numbers".into()),
    }
}

fn whole(op: Op, x: i128, y: i128) -> Result<i128, String> {
    let shift = || u32::try_from(y).ok().filter(|&y| y < 64);
    let result = match op {
        Op::Add => x.checked_add(y),
        Op::Sub => x.checked_sub(y),
        Op::Mul => x.checked_mul(y),
        Op::Div | Op::Rem if y == 0 => return Err("division by zero".into()),
        Op::Div => x.checked_div(y),
        Op::Rem => x.checked_rem(y),
        Op::BitAnd => Some(x & y),
        Op::BitOr => Some(x | y),
        Op::BitXor => Some(x ^ y),
        Op::Shl => shift().and_then(|y| x.checked_shl(y)),
        Op::Shr => shift().map(|y| x >> y),
        _ => None,
    };

    result.ok_or_else(|| "the result is out of range".into())
}

fn real(op: Op, x: f64, y: f64) -> f64 {
    match op {
        Op::Add => x + y,
        Op::Sub => x - y,
        Op::Mul => x * y,
        Op::Div => x / y,
        _ => x % y,
    }
}

#[cfg(test)]
mod tests {
    use super::super::inspect::{Field, TypeRef};
    use super::*;

    const BASE: u64 = 0x1000;
    const INT: TypeRef = 1;
    const POINT: TypeRef = 2;
    const TO_POINT: TypeRef = 3;
    const TO_INT: TypeRef = 4;
    const ARRAY: TypeRef = 5;

    /// `n: s64 = 7`, `p: *Point = null`, `q: *Point = *point`, `point: Point = {3, 4}`,
    /// `list: [3] s64 = {10, 20, 30}`.
    struct Frame {
        bytes: Vec<u8>,
    }

    impl Frame {
        fn new() -> Self {
            let bytes = [7_i64, 0, (BASE + 24) as i64, 3, 4, 10, 20, 30]
                .iter()
                .flat_map(|n| n.to_le_bytes())
                .collect();

            Self {
                bytes,
            }
        }

        fn local(name: &str) -> Option<Place> {
            let (offset, ty) = match name {
                "n" => (0, INT),
                "p" => (8, TO_POINT),
                "q" => (16, TO_POINT),
                "point" => (24, POINT),
                "list" => (40, ARRAY),
                _ => return None,
            };

            Some(Place {
                addr: BASE + offset,
                ty,
            })
        }

        fn show(&self, text: &str) -> String {
            match evaluate(&Kinds, self, &Self::local, text) {
                Ok(Value::Scalar(s)) => scalar_text(&s),
                Ok(Value::Place(place)) => inspect::summary(&Kinds, self, place),
                Ok(Value::Pointer {
                    addr, ..
                }) => format!("{addr:#x}"),
                Err(e) => format!("error: {e}"),
            }
        }
    }

    impl Memory for Frame {
        fn read(&self, addr: u64, len: usize) -> Option<Vec<u8>> {
            let start = usize::try_from(addr.checked_sub(BASE)?).ok()?;

            self.bytes.get(start..start + len).map(<[u8]>::to_vec)
        }
    }

    struct Kinds;

    impl Types for Kinds {
        fn size(&self, ty: TypeRef) -> u64 {
            match ty {
                POINT => 16,
                ARRAY => 24,
                _ => 8,
            }
        }

        fn name(&self, ty: TypeRef) -> String {
            match ty {
                INT => "s64",
                POINT => "Point",
                TO_POINT => "*Point",
                TO_INT => "*s64",
                _ => "[3] s64",
            }
            .into()
        }

        fn shape(&self, ty: TypeRef) -> Shape {
            match ty {
                INT => Shape::Int {
                    signed: true,
                },
                POINT => Shape::Struct {
                    fields: ["x", "y"]
                        .iter()
                        .zip([0, 8])
                        .map(|(name, offset)| Field {
                            name: (*name).into(),
                            ty: INT,
                            offset,
                        })
                        .collect(),
                    union: false,
                },
                TO_POINT => Shape::Pointer(POINT),
                TO_INT => Shape::Pointer(INT),
                _ => Shape::Array {
                    elem: INT,
                    count: 3,
                },
            }
        }

        fn named(&self, name: &str) -> Option<TypeRef> {
            [INT, POINT].into_iter().find(|&ty| self.name(ty) == name)
        }
    }

    #[test]
    fn arithmetic_groups_as_the_language_does() {
        let frame = Frame::new();

        for (text, value) in [
            ("1 + 2 * 3", "7"),
            ("10 % 3 * 2", "4"),
            ("1 << 2 + 3", "7"),
            ("0x0F & 0x33 == 0x03", "true"),
            ("n * n - 1", "48"),
            ("point.x + list[1] / 3", "9"),
            ("-n + 0b101", "-2"),
            ("~0", "-1"),
            ("n / 2.0", "3.5"),
            ("1.5 + 2", "3.5"),
            ("list[n - 6]", "20"),
        ] {
            assert_eq!(frame.show(text), value, "{text}");
        }
    }

    #[test]
    fn what_has_no_value_is_an_error_not_a_wrong_number() {
        let frame = Frame::new();

        for (text, message) in [
            ("1 / 0", "error: division by zero"),
            ("n % (n - 7)", "error: division by zero"),
            (
                "point + 1",
                "error: `Point` is not a number, a bool or text",
            ),
            ("\"a\" * 2", "error: arithmetic needs numbers"),
            ("n(1)", "error: a call is not run here"),
            ("n +", "error: cannot read `n +`: its end is missing"),
            ("1.0 << 2", "error: bit operators need whole numbers"),
        ] {
            assert_eq!(frame.show(text), message, "{text}");
        }
    }

    #[test]
    fn the_right_side_of_and_or_is_read_only_when_it_matters() {
        let frame = Frame::new();

        for (text, value) in [
            ("p != null && p.x == 3", "false"),
            ("p == null || p.x == 3", "true"),
            ("q != null && q.x == 3", "true"),
        ] {
            assert_eq!(frame.show(text), value, "{text}");
        }
    }

    #[test]
    fn casts_convert_numbers_and_give_pointers_another_type() {
        let frame = Frame::new();

        for (text, value) in [
            ("cast(u8) n", "7"),
            ("cast(float) n / 2", "3.5"),
            ("cast(int) 2.9", "2"),
            ("n.(float64) / 2", "3.5"),
            ("cast(bool) n", "true"),
            ("cast(u8) 300", "error: 300 does not fit `u8`"),
            ("cast(u32) -1", "error: -1 does not fit `u32`"),
            ("cast(*s64) q", "0x1018"),
            ("(cast(*s64) q).*", "3"),
            ("(cast(*Point) q).y", "4"),
            (
                "cast(*Nothing) q",
                "error: there is no type `Nothing` to cast to",
            ),
        ] {
            assert_eq!(frame.show(text), value, "{text}");
        }
    }
}
