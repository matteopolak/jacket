//! Expressions over a stopped program, shared by the compile-time debugger and `jacket debug`:
//! names, `.member`, `[index]`, `p.*`, casts, literals, arithmetic, the comparisons and
//! `&&`, `||`, `!`. The language's own parser reads them, so they group as in source, and what is
//! more than a debugger evaluates is refused. Evaluating reads memory and never calls code.
use jaic_syntax::ast::{BinOp, Expr, ExprKind, UnOp};
use jaic_syntax::source::FileId;
use jaic_syntax::{lexer, parser};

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

/// The member `name` of the first of `lenders`, the variables a `using` takes the members of,
/// that has one. A variable called `name` comes before all of them.
pub fn lent(
    types: &impl Types,
    memory: &impl Memory,
    lenders: impl IntoIterator<Item = Place>,
    name: &str,
) -> Option<Place> {
    let frame = Frame {
        types,
        memory,
        local: &|_| None,
    };

    lenders.into_iter().find_map(
        |lender| match frame.member(&Value::Place(lender), name).ok()? {
            Value::Place(place) => Some(place),
            _ => None,
        },
    )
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
    let expr = parse(text)?;

    Frame {
        types,
        memory,
        local,
    }
    .value(&expr)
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
    let expr = parse(text)?;
    let frame = Frame {
        types,
        memory,
        local,
    };

    frame.truthy(&frame.value(&expr)?)
}

/// The bytes that make the value at `target` what `text` comes to: a value of the same type,
/// a number, bool or pointer it can hold, or, for an enum, names of its members.
///
/// # Errors
/// As [`evaluate`], and why the value cannot be written there.
#[allow(
    clippy::disallowed_methods,
    reason = "every system a debugger runs on here is little-endian"
)]
pub fn assigned(
    types: &impl Types,
    memory: &impl Memory,
    local: &dyn Fn(&str) -> Option<Place>,
    target: Place,
    text: &str,
) -> Result<Vec<u8>, String> {
    let name = types.name(target.ty);
    let size = types.size(target.ty) as usize;
    let shape = types.shape(target.ty);

    if let Shape::Enum {
        members,
        flags,
    } = &shape
        && let Some(bits) = named_members(members, *flags, text)
    {
        return Ok(bits.to_le_bytes()[..size.clamp(1, 8)].to_vec());
    }

    let value = evaluate(types, memory, local, text).map_err(|why| match shape {
        Shape::Enum {
            ..
        } if is_name(text) => format!("`{name}` has no member `{}`", text.trim()),
        _ => why,
    })?;

    if let Value::Place(from) = value
        && types.size(from.ty) as usize == size
        && types.name(from.ty) == name
    {
        return memory
            .read(from.addr, size)
            .ok_or_else(|| "the value cannot be read".into());
    }

    let frame = Frame {
        types,
        memory,
        local,
    };
    let refused = || format!("`{name}` cannot take that value");
    let whole = |signed: Option<bool>| -> Result<Vec<u8>, String> {
        let Scalar::Int(n) = frame.scalar_of(&value)? else {
            return Err(refused());
        };
        let size = size.clamp(1, 8);
        let bits = 8 * size as u32;
        // Of unknown signedness, what either reading of the bytes holds.
        let low = match signed {
            Some(false) => 0,
            _ => -(1_i128 << (bits - 1)),
        };
        let high = match signed {
            Some(true) => (1_i128 << (bits - 1)) - 1,
            _ => (1_i128 << bits) - 1,
        };

        if n < low || n > high {
            return Err(format!("{n} does not fit `{name}`"));
        }

        Ok(n.to_le_bytes()[..size].to_vec())
    };

    match shape {
        Shape::Bool => match frame.scalar_of(&value)? {
            Scalar::Bool(b) => Ok(vec![u8::from(b)]),
            _ => Err(refused()),
        },
        Shape::Char => whole(Some(false)),
        Shape::Int {
            signed,
        } => whole(Some(signed)),
        Shape::Enum {
            ..
        } => whole(None),
        Shape::Float => {
            let number = match frame.scalar_of(&value)? {
                Scalar::Int(n) => n as f64,
                Scalar::Float(f) => f,
                _ => return Err(refused()),
            };

            Ok(if size == 4 {
                (number as f32).to_le_bytes().to_vec()
            } else {
                number.to_le_bytes().to_vec()
            })
        }
        Shape::Pointer(to) => {
            let points_to = match &value {
                Value::Pointer {
                    to, ..
                } => Some(*to),
                Value::Place(from) => match types.shape(from.ty) {
                    Shape::Pointer(to) => Some(to),
                    _ => return Err(refused()),
                },
                Value::Scalar(_) => None,
            };
            let fits = points_to
                .is_none_or(|from| types.name(to) == "void" || types.name(from) == types.name(to));

            match frame.scalar_of(&value)? {
                Scalar::Pointer(p) if fits => Ok(p.to_le_bytes().to_vec()),
                _ => Err(refused()),
            }
        }
        Shape::String if matches!(value, Value::Scalar(Scalar::Text(_))) => Err(
            "a new `string` needs memory in the program; a string variable can be assigned".into(),
        ),
        _ => Err(refused()),
    }
}

/// Whether `text` is one identifier.
fn is_name(text: &str) -> bool {
    let text = text.trim();

    text.starts_with(|c: char| c.is_alphabetic() || c == '_')
        && text.chars().all(|c| c.is_alphanumeric() || c == '_')
}

/// The value of `text` as the debuggers show an enum's: a member's name, and of a flags enum
/// several with `|` between them.
fn named_members(members: &[(String, i64)], flags: bool, text: &str) -> Option<i64> {
    let mut bits = 0;
    let mut count = 0;

    for part in text.split('|') {
        let part = part.trim();
        let part = part.strip_prefix('.').unwrap_or(part);

        bits |= members.iter().find(|(name, _)| name == part)?.1;
        count += 1;
    }

    (flags || count == 1).then_some(bits)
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

/// The type of a cast: how many `*`, then the name.
struct Target<'a> {
    stars: usize,
    name: &'a str,
}

/// `text` as the language reads an expression, so it is grouped the same way here.
fn parse(text: &str) -> Result<Expr, String> {
    if text.trim().is_empty() {
        return Err("the expression is empty".into());
    }

    let unreadable =
        |d: jaic_syntax::diagnostics::Diagnostic| format!("cannot read `{text}`: {}", d.message);
    let tokens = lexer::lex(FileId(0), text).map_err(unreadable)?;

    parser::parse_expression(text, tokens).map_err(unreadable)
}

/// The type `written` names: a name, under any number of `*`.
fn target(written: &Expr) -> Option<Target<'_>> {
    match &written.kind {
        ExprKind::Ident(name) => Some(Target {
            stars: 0,
            name: name.as_str(),
        }),
        ExprKind::Unary(UnOp::Star, of) => target(of).map(|of| Target {
            stars: of.stars + 1,
            ..of
        }),
        _ => None,
    }
}

/// What an expression is read against.
struct Frame<'a, T: Types, M: Memory> {
    types: &'a T,
    memory: &'a M,
    local: &'a dyn Fn(&str) -> Option<Place>,
}

impl<T: Types, M: Memory> Frame<'_, T, M> {
    fn value(&self, expr: &Expr) -> Result<Value, String> {
        let scalar = |s| Ok(Value::Scalar(s));

        match &expr.kind {
            ExprKind::Int(n, _) => i128::try_from(n.get())
                .map(|n| Value::Scalar(Scalar::Int(n)))
                .map_err(|_| "the number is too large".into()),
            ExprKind::Float(f, _) => scalar(Scalar::Float(f.value())),
            ExprKind::Str(bytes) => scalar(Scalar::Text(String::from_utf8_lossy(bytes).into())),
            ExprKind::Char(c) => scalar(Scalar::Int(i128::from(*c))),
            ExprKind::Bool(b) => scalar(Scalar::Bool(*b)),
            ExprKind::Null => scalar(Scalar::Pointer(0)),
            ExprKind::Ident(name) => self.variable(name.as_str()),
            ExprKind::Context => self.variable("context"),
            ExprKind::Unary(op, of) => self.unary(*op, &self.value(of)?),
            ExprKind::Member(of, name) => self.member(&self.value(of)?, name.name.as_str()),
            ExprKind::Index(of, index) => self.index(&self.value(of)?, &self.value(index)?),
            ExprKind::Cast {
                ty,
                value,
                flags,
                ..
            } => {
                if flags.no_check || flags.truncate || flags.force {
                    return Err("a cast with flags is not evaluated here".into());
                }

                let target = ty
                    .as_deref()
                    .and_then(target)
                    .ok_or("a cast needs a type")?;

                self.cast(&target, &self.value(value)?)
            }
            ExprKind::Call {
                callee, ..
            } => {
                self.value(callee)?;

                Err("a call is not run here".into())
            }
            ExprKind::Binary(op @ (BinOp::Or | BinOp::And), a, b) => {
                let left = self.truthy(&self.value(a)?)?;

                // The right side is read only when the left one does not decide.
                scalar(Scalar::Bool(if left == (*op == BinOp::Or) {
                    left
                } else {
                    self.truthy(&self.value(b)?)?
                }))
            }
            ExprKind::Binary(op, a, b) => {
                let a = self.scalar_of(&self.value(a)?)?;
                let b = self.scalar_of(&self.value(b)?)?;

                binary(*op, &a, &b).map(Value::Scalar)
            }
            _ => Err("that is not evaluated here".into()),
        }
    }

    fn variable(&self, name: &str) -> Result<Value, String> {
        (self.local)(name)
            .map(Value::Place)
            .ok_or_else(|| format!("`{name}` is not a variable of this frame"))
    }

    fn unary(&self, op: UnOp, of: &Value) -> Result<Value, String> {
        let scalar = |s| Ok(Value::Scalar(s));

        match op {
            UnOp::Not => scalar(Scalar::Bool(!self.truthy(of)?)),
            UnOp::Neg => match self.scalar_of(of)? {
                Scalar::Int(n) => n
                    .checked_neg()
                    .map(|n| Value::Scalar(Scalar::Int(n)))
                    .ok_or_else(|| "the number is too large".into()),
                Scalar::Float(f) => scalar(Scalar::Float(-f)),
                _ => Err("only a number can be negated".into()),
            },
            UnOp::Plus => match self.scalar_of(of)? {
                number @ (Scalar::Int(_) | Scalar::Float(_)) => scalar(number),
                _ => Err("only a number takes `+`".into()),
            },
            UnOp::BitNot => match self.scalar_of(of)? {
                Scalar::Int(n) => scalar(Scalar::Int(!n)),
                _ => Err("bit operators need whole numbers".into()),
            },
            // Not read as `p.*`: in source `*p` takes an address, and one spelling should not
            // mean the opposite here.
            UnOp::Star => Err(
                "`*` takes an address, which is not done here; to read what `p` points to, write `p.*`"
                    .into(),
            ),
            UnOp::Deref => Ok(Value::Place(self.deref(of)?)),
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
                ..
            } => {
                let mut found = place;

                for field in inspect::path_to(self.types, place.ty, name).ok_or_else(missing)? {
                    // A `using` pointer on the way is followed.
                    found = self
                        .through_pointers(&Value::Place(found))?
                        .ok_or_else(missing)?;
                    found = Place {
                        addr: found.addr + field.offset,
                        ty: field.ty,
                    };
                }

                Ok(Value::Place(found))
            }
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

    fn cast(&self, target: &Target<'_>, value: &Value) -> Result<Value, String> {
        let name = target.name;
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
fn binary(op: BinOp, a: &Scalar, b: &Scalar) -> Result<Scalar, String> {
    use Scalar::{Bool, Float, Int, Pointer, Text};

    if matches!(op, BinOp::Rotl | BinOp::Rotr | BinOp::ShrLogical) {
        return Err(match op {
            BinOp::ShrLogical => "`>>,logical` is not evaluated here".into(),
            _ => "a rotation is not evaluated here".into(),
        });
    }

    if matches!(
        op,
        BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge
    ) {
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
            BinOp::Eq => o.is_eq(),
            BinOp::Ne => o.is_ne(),
            BinOp::Le => o.is_le(),
            BinOp::Ge => o.is_ge(),
            BinOp::Lt => o.is_lt(),
            _ => o.is_gt(),
        })));
    }

    let bit_operator = matches!(
        op,
        BinOp::BitAnd | BinOp::BitOr | BinOp::BitXor | BinOp::Shl | BinOp::Shr
    );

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

fn whole(op: BinOp, x: i128, y: i128) -> Result<i128, String> {
    let shift = || u32::try_from(y).ok().filter(|&y| y < 64);
    let result = match op {
        BinOp::Add => x.checked_add(y),
        BinOp::Sub => x.checked_sub(y),
        BinOp::Mul => x.checked_mul(y),
        BinOp::Div | BinOp::Rem if y == 0 => return Err("division by zero".into()),
        BinOp::Div => x.checked_div(y),
        BinOp::Rem => x.checked_rem(y),
        BinOp::BitAnd => Some(x & y),
        BinOp::BitOr => Some(x | y),
        BinOp::BitXor => Some(x ^ y),
        BinOp::Shl => shift().and_then(|y| x.checked_shl(y)),
        BinOp::Shr => shift().map(|y| x >> y),
        _ => None,
    };

    result.ok_or_else(|| "the result is out of range".into())
}

fn real(op: BinOp, x: f64, y: f64) -> f64 {
    match op {
        BinOp::Add => x + y,
        BinOp::Sub => x - y,
        BinOp::Mul => x * y,
        BinOp::Div => x / y,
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
                            using: false,
                        })
                        .collect(),
                    union: false,
                    tags: None,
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
            (
                "n = 1",
                "error: cannot read `n = 1`: expected the end of the expression, found `=`",
            ),
            ("n <<< 1", "error: a rotation is not evaluated here"),
            ("xx n", "error: a cast needs a type"),
            ("ifx n 1 else 2", "error: that is not evaluated here"),
            (
                "n +",
                "error: cannot read `n +`: expected expression, found end of file",
            ),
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
            // The value of a cast takes the bit operators with it, as in the language.
            ("cast(u8) 0x1FF & 0xFF", "255"),
            ("cast(u8) 256 >> 8", "1"),
            ("cast(float) n / 2", "3.5"),
            ("cast(int) 2.9", "2"),
            ("n.(float64) / 2", "3.5"),
            ("cast(bool) n", "true"),
            ("cast(u8) 300", "error: 300 does not fit `u8`"),
            ("cast(u32) -1", "error: -1 does not fit `u32`"),
            ("cast(*s64) q", "0x1018"),
            ("(cast(*s64) q).*", "3"),
            ("(<<q).x", "3"),
            ("q.*.y", "4"),
            (
                "*q",
                "error: `*` takes an address, which is not done here; to read what `p` points to, write `p.*`",
            ),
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
