//! Expressions over a stopped program, shared by the compile-time debugger and `jacket debug`:
//! names, `.member`, `[index]`, `*p`, `p.*`, literals, the comparisons and `&&`, `||`, `!`.
//! Evaluating reads memory and never calls code.
use super::inspect::{self, Memory, Place, Scalar, Shape, Types};

/// What an expression came to.
#[derive(Clone, Debug)]
pub enum Value {
    Place(Place),
    Scalar(Scalar),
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
    read(types, memory, local, text).map(|(value, _)| value)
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
    let (value, parser) = read(types, memory, local, text)?;

    parser.truthy(&value)
}

fn read<'a, T: Types, M: Memory>(
    types: &'a T,
    memory: &'a M,
    local: &'a dyn Fn(&str) -> Option<Place>,
    text: &'a str,
) -> Result<(Value, Parser<'a, T, M>), String> {
    let mut parser = Parser {
        text,
        at: 0,
        local,
        types,
        memory,
    };
    let value = parser.expression()?;

    parser.skip();

    if parser.at < text.len() {
        return Err(format!(
            "cannot read `{}` in the expression",
            &text[parser.at..]
        ));
    }

    Ok((value, parser))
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

/// A reader of path expressions: names, `.member`, `[index]`, `*p`, `p.*`, literals, the
/// comparisons and `&&`, `||`, `!`. It never calls code.
struct Parser<'a, T: Types, M: Memory> {
    text: &'a str,
    at: usize,
    local: &'a dyn Fn(&str) -> Option<Place>,
    types: &'a T,
    memory: &'a M,
}

impl<T: Types, M: Memory> Parser<'_, T, M> {
    fn skip(&mut self) {
        while self.text[self.at..].starts_with(char::is_whitespace) {
            self.at += 1;
        }
    }

    fn eat(&mut self, token: &str) -> bool {
        self.skip();

        if self.text[self.at..].starts_with(token) {
            self.at += token.len();

            true
        } else {
            false
        }
    }

    fn peek_is(&mut self, token: &str) -> bool {
        self.skip();
        self.text[self.at..].starts_with(token)
    }

    fn scalar_of(&self, value: &Value) -> Result<Scalar, String> {
        match value {
            Value::Scalar(s) => Ok(s.clone()),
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

    fn expression(&mut self) -> Result<Value, String> {
        let mut left = self.conjunction()?;

        while self.eat("||") {
            let right = self.conjunction()?;

            left = Value::Scalar(Scalar::Bool(self.truthy(&left)? || self.truthy(&right)?));
        }

        Ok(left)
    }

    fn conjunction(&mut self) -> Result<Value, String> {
        let mut left = self.comparison()?;

        while self.eat("&&") {
            let right = self.comparison()?;

            left = Value::Scalar(Scalar::Bool(self.truthy(&left)? && self.truthy(&right)?));
        }

        Ok(left)
    }

    fn comparison(&mut self) -> Result<Value, String> {
        let left = self.unary()?;

        for op in ["==", "!=", "<=", ">=", "<", ">"] {
            if self.peek_is(op)
                && !(op == "<" && self.peek_is("<="))
                && !(op == ">" && self.peek_is(">="))
            {
                self.eat(op);

                let right = self.unary()?;
                let (a, b) = (self.scalar_of(&left)?, self.scalar_of(&right)?);
                let order = match (&a, &b) {
                    (Scalar::Text(x), Scalar::Text(y)) => x.partial_cmp(y),
                    (Scalar::Float(x), Scalar::Float(y)) => x.partial_cmp(y),
                    (Scalar::Float(x), Scalar::Int(y)) => x.partial_cmp(&(*y as f64)),
                    (Scalar::Int(x), Scalar::Float(y)) => (*x as f64).partial_cmp(y),
                    (Scalar::Bool(x), Scalar::Bool(y)) => x.partial_cmp(y),
                    (Scalar::Pointer(x), Scalar::Pointer(y)) => x.partial_cmp(y),
                    (Scalar::Pointer(x), Scalar::Int(y)) => i128::from(*x).partial_cmp(y),
                    (Scalar::Int(x), Scalar::Pointer(y)) => x.partial_cmp(&i128::from(*y)),
                    (Scalar::Int(x), Scalar::Int(y)) => x.partial_cmp(y),
                    _ => return Err("cannot compare a number with text".into()),
                };
                let holds = order.is_some_and(|o| match op {
                    "==" => o.is_eq(),
                    "!=" => o.is_ne(),
                    "<=" => o.is_le(),
                    ">=" => o.is_ge(),
                    "<" => o.is_lt(),
                    _ => o.is_gt(),
                });

                return Ok(Value::Scalar(Scalar::Bool(holds)));
            }
        }

        Ok(left)
    }

    fn unary(&mut self) -> Result<Value, String> {
        if self.peek_is("!") && !self.peek_is("!=") {
            self.eat("!");

            let value = self.unary()?;

            return Ok(Value::Scalar(Scalar::Bool(!self.truthy(&value)?)));
        }

        if self.eat("-") {
            let operand = self.unary()?;

            return match self.scalar_of(&operand)? {
                Scalar::Int(n) => Ok(Value::Scalar(Scalar::Int(-n))),
                Scalar::Float(f) => Ok(Value::Scalar(Scalar::Float(-f))),
                _ => Err("only a number can be negated".into()),
            };
        }

        if self.eat("*") {
            let value = self.unary()?;

            return self.deref(&value);
        }

        self.postfix()
    }

    /// The value `value` points to.
    fn deref(&self, value: &Value) -> Result<Value, String> {
        let Value::Place(place) = value else {
            return Err("only a pointer can be dereferenced".into());
        };
        let Shape::Pointer(target) = self.types.shape(place.ty) else {
            return Err(format!("`{}` is not a pointer", self.types.name(place.ty)));
        };
        let pointer = self
            .memory
            .read(place.addr, 8)
            .map(|b| {
                // The interpreter's memory is the host's own, so a pointer is a host word.
                #[allow(
                    clippy::disallowed_methods,
                    reason = "interpreter memory is host-endian"
                )]
                u64::from_le_bytes(b[..8].try_into().expect("8 bytes"))
            })
            .ok_or("the pointer cannot be read")?;

        if pointer == 0 {
            return Err("the pointer is null".into());
        }

        Ok(Value::Place(Place {
            addr: pointer,
            ty: target,
        }))
    }

    fn postfix(&mut self) -> Result<Value, String> {
        let mut value = self.primary()?;

        loop {
            if self.eat(".*") {
                value = self.deref(&value)?;
            } else if self.peek_is(".") {
                self.eat(".");
                self.skip();

                let start = self.at;

                while self.text[self.at..].starts_with(|c: char| c.is_alphanumeric() || c == '_') {
                    self.at += self.text[self.at..]
                        .chars()
                        .next()
                        .map_or(1, char::len_utf8);
                }

                let name = &self.text[start..self.at];

                if name.is_empty() {
                    return Err("a member name must follow `.`".into());
                }

                value = self.member(&value, name)?;
            } else if self.eat("[") {
                let index = self.expression()?;

                if !self.eat("]") {
                    return Err("`]` is missing".into());
                }

                value = self.index(&value, &index)?;
            } else {
                return Ok(value);
            }
        }
    }

    fn member(&self, value: &Value, name: &str) -> Result<Value, String> {
        let Value::Place(mut place) = value.clone() else {
            return Err(format!("a number has no member `{name}`"));
        };

        // `p.field` reads through a pointer, as the language does.
        while let Shape::Pointer(target) = self.types.shape(place.ty) {
            let Value::Place(next) = self.deref(&Value::Place(place))? else {
                unreachable!("a dereference is a place");
            };

            place = Place {
                addr: next.addr,
                ty: target,
            };
        }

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
                .ok_or_else(|| format!("`{}` has no member `{name}`", self.types.name(place.ty))),
            Shape::String | Shape::View(_) | Shape::Resizable(_) if name == "count" => {
                let b = self
                    .memory
                    .read(place.addr, 8)
                    .ok_or("the value cannot be read")?;

                Ok(Value::Scalar(Scalar::Int(i128::from(i64::from_le_bytes(
                    b[..8].try_into().expect("8 bytes"),
                )))))
            }
            _ => Err(format!(
                "`{}` has no member `{name}`",
                self.types.name(place.ty)
            )),
        }
    }

    fn index(&self, value: &Value, index: &Value) -> Result<Value, String> {
        let Value::Place(place) = value else {
            return Err("only an array, view or string can be indexed".into());
        };
        let Scalar::Int(i) = self.scalar_of(index)? else {
            return Err("an index must be a whole number".into());
        };
        let mut place = *place;

        while let Shape::Pointer(target) = self.types.shape(place.ty) {
            let Value::Place(next) = self.deref(&Value::Place(place))? else {
                unreachable!("a dereference is a place");
            };

            place = Place {
                addr: next.addr,
                ty: target,
            };
        }

        let (count, indexed) = inspect::child_count(self.types, self.memory, place);
        let out_of_range = || format!("index {i} is outside 0..{count}");

        if !indexed || i < 0 || i as u128 >= u128::from(count) {
            return Err(out_of_range());
        }

        inspect::children(self.types, self.memory, place, i as u64, 1)
            .into_iter()
            .next()
            .map(|c| Value::Place(c.place))
            .ok_or_else(out_of_range)
    }

    fn primary(&mut self) -> Result<Value, String> {
        self.skip();

        let rest = &self.text[self.at..];
        let first = rest.chars().next().ok_or("the expression is empty")?;

        if first == '(' {
            self.at += 1;

            let value = self.expression()?;

            return if self.eat(")") {
                Ok(value)
            } else {
                Err("`)` is missing".into())
            };
        }

        if first == '"' {
            let end = rest[1..].find('"').ok_or("the string is not closed")?;
            let text = rest[1..=end].to_string();

            self.at += end + 2;

            return Ok(Value::Scalar(Scalar::Text(text)));
        }

        if first.is_ascii_digit() {
            let len = rest
                .find(|c: char| !(c.is_ascii_alphanumeric() || c == '.' || c == '_'))
                .unwrap_or(rest.len());
            let literal = rest[..len].replace('_', "");

            // `a.b` after a number is a member, not part of it: keep only digits and one dot.
            let (literal, len) = match literal.find('.') {
                Some(dot) if !literal[dot + 1..].starts_with(|c: char| c.is_ascii_digit()) => {
                    (literal[..dot].to_string(), dot)
                }
                _ => (literal, len),
            };

            self.at += len;

            return if let Some(hex) = literal.strip_prefix("0x") {
                i128::from_str_radix(hex, 16)
                    .map(|n| Value::Scalar(Scalar::Int(n)))
                    .map_err(|_| format!("`{literal}` is not a number"))
            } else if let Ok(n) = literal.parse::<i128>() {
                Ok(Value::Scalar(Scalar::Int(n)))
            } else {
                literal
                    .parse::<f64>()
                    .map(|f| Value::Scalar(Scalar::Float(f)))
                    .map_err(|_| format!("`{literal}` is not a number"))
            };
        }

        if first.is_alphabetic() || first == '_' {
            let len = rest
                .find(|c: char| !(c.is_alphanumeric() || c == '_'))
                .unwrap_or(rest.len());
            let name = &rest[..len];

            self.at += len;

            return match name {
                "true" => Ok(Value::Scalar(Scalar::Bool(true))),
                "false" => Ok(Value::Scalar(Scalar::Bool(false))),
                "null" => Ok(Value::Scalar(Scalar::Pointer(0))),
                _ => (self.local)(name)
                    .map(Value::Place)
                    .ok_or_else(|| format!("`{name}` is not a variable of this frame")),
            };
        }

        Err(format!("cannot read `{rest}`"))
    }
}
