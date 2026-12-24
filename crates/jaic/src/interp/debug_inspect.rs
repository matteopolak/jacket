//! What a stopped program shows of its frames: locals, their values, and path expressions.
//!
//! Variables come from the procedure's `FuncDebug` (`ir::DebugVar`), found in memory through
//! the slot their address names and the frame base the debug form recorded at each
//! `Op::Line` (`DebugState::bases`). Reads go through `Interp::read`, which refuses an address
//! the program made up instead of faulting.
use super::Interp;
use super::debug::Handle;
use super::inspect::{self, Child, Memory, Place, ProgramTypes, Scalar, Shape, Types};
use crate::debugger::{ScopeInfo, VariableInfo};
use crate::ir::{FuncId, Inst, Program};

/// Reads program memory through an interpreter's checked reads.
struct Reader<'a>(&'a Interp);

impl Memory for Reader<'_> {
    fn read(&self, addr: u64, len: usize) -> Option<Vec<u8>> {
        self.0.read(addr, len)
    }
}

/// The variables of each place a procedure has statements at, as indexes of its debug variables.
type Seen = std::collections::BTreeMap<(u32, u32, u32), std::sync::Arc<[usize]>>;

/// What a procedure's code says about where its variables are, found once: a condition on a hot
/// line asks at every hit.
#[derive(Default)]
pub(super) struct FuncLayout {
    /// `Inst::Loc` markers: file, line, column, scope.
    locs: Vec<(u32, u32, u32, u32)>,
    /// The slot each `SlotAddr` register names.
    slots: Vec<(crate::ir::Val, crate::ir::SlotId)>,
    /// The variables (indexes of `FuncDebug::vars`) a statement at a place sees, innermost scope
    /// first, once its scopes and shadowing are settled.
    seen: std::sync::Mutex<Seen>,
}

impl FuncLayout {
    /// The variables a statement at `loc` sees, as indexes of `debug.vars` in the order the
    /// Variables view lists them: parameters first, then locals by declaration. A name in an
    /// inner scope hides an outer one. Found once per place.
    fn shown_at(
        &self,
        debug: &crate::ir::FuncDebug,
        loc: (u32, u32, u32),
    ) -> std::sync::Arc<[usize]> {
        let mut memo = self
            .seen
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);

        if let Some(known) = memo.get(&loc) {
            return std::sync::Arc::clone(known);
        }

        let scope = self
            .locs
            .iter()
            .filter(|&&(file, line, ..)| (file, line) == (loc.0, loc.1))
            .fold(
                None,
                |best: Option<(u32, u32)>, &(_, _, col, scope)| match best {
                    Some((c, _)) if c == loc.2 && col != loc.2 => best,
                    _ => Some((col, scope)),
                },
            )
            .map_or(0, |(_, scope)| scope);
        // The scope and its enclosing ones, innermost first.
        let mut chain = vec![scope];

        while let Some(&last) = chain.last() {
            let parent = debug.scopes.get(last as usize).map_or(0, |s| s.parent);

            if parent == last || chain.len() > debug.scopes.len() {
                break;
            }

            chain.push(parent);
        }

        let mut visible: Vec<(usize, usize)> = debug
            .vars
            .iter()
            .enumerate()
            .filter_map(|(at, v)| {
                let rank = chain.iter().position(|&s| s == v.scope)?;
                let declared = v.arg > 0 || (v.line, v.col) <= (loc.1, loc.2);

                declared.then_some((rank, at))
            })
            .collect();

        // Innermost scope first, then the latest declaration.
        visible.sort_by_key(|&(rank, at)| {
            (
                rank,
                std::cmp::Reverse((debug.vars[at].line, debug.vars[at].col)),
            )
        });

        let mut names: Vec<&str> = Vec::new();
        let mut shown: Vec<usize> = Vec::new();

        for (_, at) in visible {
            let name = debug.vars[at].name.as_str();

            if !names.contains(&name) {
                names.push(name);
                shown.push(at);
            }
        }

        shown.sort_by_key(|&at| {
            let v = &debug.vars[at];

            (
                v.arg == 0,
                if v.arg > 0 {
                    v.arg
                } else {
                    0
                },
                v.line,
                v.col,
            )
        });

        let shown: std::sync::Arc<[usize]> = shown.into();

        memo.insert(loc, std::sync::Arc::clone(&shown));
        shown
    }
}

/// What an expression came to.
#[derive(Clone, Debug)]
enum Value {
    Place(Place),
    Scalar(Scalar),
}

impl Interp {
    /// The layout of procedure `id`, from the cache `debug_built` empties.
    fn layout_of(&self, id: FuncId, func: &crate::ir::Func) -> std::sync::Arc<FuncLayout> {
        let Some(state) = self.debug.as_ref() else {
            return std::sync::Arc::default();
        };
        let mut layouts = state.layouts.borrow_mut();
        let at = id.0 as usize;

        if layouts.len() <= at {
            layouts.resize(at + 1, None);
        }

        std::sync::Arc::clone(layouts[at].get_or_insert_with(|| {
            let mut layout = FuncLayout::default();

            for inst in func.blocks.iter().flat_map(|b| &b.insts) {
                match *inst {
                    Inst::Loc {
                        file,
                        line,
                        col,
                        scope,
                    } => layout.locs.push((file, line, col, scope)),
                    Inst::SlotAddr {
                        dst,
                        slot,
                    } => layout.slots.push((dst, slot)),
                    _ => {}
                }
            }

            std::sync::Arc::new(layout)
        }))
    }

    /// The current location of frame `i` (an index of `calls`).
    fn frame_loc(&self, i: usize) -> Option<(u32, u32, u32)> {
        if i + 1 == self.calls.len() {
            self.loc
        } else {
            self.calls.get(i + 1).and_then(|c| c.1)
        }
    }

    /// The variables visible at frame `i`'s statement, parameters first, each with where it
    /// lives. A name declared in an inner scope hides an outer one.
    pub(super) fn frame_locals(&self, program: &Program, i: usize) -> Vec<(String, Place)> {
        self.locals_named(program, i, None)
    }

    /// Where the variable `name` of frame `i` is, if the frame sees one.
    fn frame_local(&self, program: &Program, i: usize, name: &str) -> Option<Place> {
        self.locals_named(program, i, Some(name))
            .into_iter()
            .next()
            .map(|(_, place)| place)
    }

    /// `frame_locals`, only the variables called `only` when given: a condition that is
    /// asked at every pass of a hot line reads the names it mentions.
    fn locals_named(
        &self,
        program: &Program,
        i: usize,
        only: Option<&str>,
    ) -> Vec<(String, Place)> {
        let Some(&(id, _)) = self.calls.get(i) else {
            return Vec::new();
        };
        let Some(func) = program.funcs.get(id.0 as usize).and_then(Option::as_ref) else {
            return Vec::new();
        };
        let (Some(debug), Some(loc), Some(base)) = (
            func.debug.as_ref(),
            self.frame_loc(i),
            self.debug.as_ref().and_then(|d| d.base_of(i)),
        ) else {
            return Vec::new();
        };
        let layout = self.layout_of(id, func);
        let shown = layout.shown_at(debug, loc);

        shown
            .iter()
            .map(|&at| &debug.vars[at])
            .filter(|v| only.is_none_or(|name| v.name == name))
            .filter_map(|var| {
                self.var_place(program, id, base, var, &layout)
                    .map(|place| (var.name.clone(), place))
            })
            .collect()
    }

    /// Where `var` of procedure `id`, running in the frame at host address `base`, lives.
    fn var_place(
        &self,
        program: &Program,
        id: FuncId,
        base: u64,
        var: &crate::ir::DebugVar,
        layout: &FuncLayout,
    ) -> Option<Place> {
        let func = program.funcs.get(id.0 as usize)?.as_ref()?;
        let frame = self.frames.get(id.0 as usize)?.as_ref()?;
        let ty = u64::from(var.ty);
        let slot = layout
            .slots
            .iter()
            .find_map(|&(reg, slot)| (reg == var.addr).then_some(slot));

        match slot {
            Some(slot) => {
                let off = *frame.offsets.get(slot.0 as usize)?;
                let mut addr = self.program_addr(base + off);

                if var.indirect {
                    addr = self.read_ptr(addr)?;
                }

                Some(Place {
                    addr,
                    ty,
                })
            }
            // An aggregate parameter arrives by pointer, which the register holds.
            None if (var.addr.0 as usize) < func.sig.params.len() => {
                let regs = self.memory().registers(frame.regs(base));

                Some(Place {
                    addr: regs.get(var.addr.0),
                    ty,
                })
            }
            None => None,
        }
    }

    fn types<'a>(
        &self,
        program: &'a Program,
        reader: &'a Reader<'a>,
    ) -> ProgramTypes<'a, Reader<'a>> {
        ProgramTypes {
            debug_types: &program.debug_types,
            memory: reader,
        }
    }

    /// A variable as the Variables view shows it, with a handle when it can be opened.
    fn variable_of(&mut self, program: &Program, name: &str, place: Place) -> VariableInfo {
        let reader = Reader(self);
        let types = self.types(program, &reader);
        let value = inspect::summary(&types, &reader, place);
        let type_name = types.name(place.ty);
        let (count, indexed) = inspect::child_count(&types, &reader, place);

        let reference = if count > 0 {
            self.debug
                .as_mut()
                .map_or(0, |d| d.handle(Handle::Place(place)))
        } else {
            0
        };

        VariableInfo {
            name: name.to_string(),
            value,
            type_name,
            reference,
            indexed: if indexed {
                count
            } else {
                0
            },
            named: if indexed {
                0
            } else {
                count
            },
        }
    }

    pub(super) fn debug_scopes(&mut self, frame: i64) -> Vec<ScopeInfo> {
        // A frame of a run that is waiting (id -1) has no memory to read from here.
        let (Some(state), Ok(frame)) = (self.debug.as_mut(), usize::try_from(frame)) else {
            return Vec::new();
        };

        vec![ScopeInfo {
            name: "Locals".into(),
            reference: state.handle(Handle::Locals(frame)),
        }]
    }

    pub(super) fn debug_variables(
        &mut self,
        program: &Program,
        reference: i64,
        start: u64,
        count: u64,
    ) -> Vec<VariableInfo> {
        match self.debug.as_ref().and_then(|d| d.handle_at(reference)) {
            Some(Handle::Locals(frame)) => {
                let locals = self.frame_locals(program, frame);

                locals
                    .into_iter()
                    .map(|(name, place)| self.variable_of(program, &name, place))
                    .collect()
            }
            Some(Handle::Place(place)) => {
                let kids: Vec<Child> = {
                    let reader = Reader(self);
                    let types = self.types(program, &reader);

                    inspect::children(&types, &reader, place, start, count)
                };

                kids.into_iter()
                    .map(|child| self.variable_of(program, &child.name, child.place))
                    .collect()
            }
            None => Vec::new(),
        }
    }

    /// The value of the path `expression` in frame `frame`.
    pub(super) fn debug_evaluate(
        &mut self,
        program: &Program,
        frame: Option<i64>,
        expression: &str,
    ) -> Result<VariableInfo, String> {
        let frame = match frame {
            None => self.calls.len().saturating_sub(1),
            Some(f) => usize::try_from(f).map_err(|_| {
                "a frame of a run that is waiting has no variables to read".to_string()
            })?,
        };
        let local = |name: &str| self.frame_local(program, frame, name);
        let value = {
            let reader = Reader(self);
            let types = self.types(program, &reader);
            let mut parser = Parser {
                text: expression,
                at: 0,
                local: &local,
                types: &types,
                memory: &reader,
            };
            let value = parser.expression()?;

            parser.skip();

            if parser.at < expression.len() {
                return Err(format!(
                    "cannot read `{}` in the expression",
                    &expression[parser.at..]
                ));
            }

            value
        };

        match value {
            Value::Place(place) => Ok(self.variable_of(program, expression, place)),
            Value::Scalar(scalar) => Ok(VariableInfo {
                name: expression.to_string(),
                value: scalar_text(&scalar),
                type_name: match scalar {
                    Scalar::Bool(_) => "bool",
                    Scalar::Int(_) => "s64",
                    Scalar::Float(_) => "float64",
                    Scalar::Text(_) => "string",
                    Scalar::Pointer(_) => "*void",
                }
                .into(),
                ..VariableInfo::default()
            }),
        }
    }

    /// Whether the breakpoint condition `text` holds in the innermost frame. A condition that
    /// cannot be evaluated stops, and says why.
    pub(super) fn debug_condition(
        &mut self,
        program: &Program,
        text: &str,
    ) -> Result<bool, String> {
        let frame = self.calls.len().saturating_sub(1);
        let local = |name: &str| self.frame_local(program, frame, name);
        let reader = Reader(self);
        let types = self.types(program, &reader);
        let mut parser = Parser {
            text,
            at: 0,
            local: &local,
            types: &types,
            memory: &reader,
        };
        let value = parser.expression()?;

        parser.skip();

        if parser.at < text.len() {
            return Err(format!("cannot read `{}`", &text[parser.at..]));
        }

        match parser.scalar_of(&value)? {
            Scalar::Bool(b) => Ok(b),
            Scalar::Int(n) => Ok(n != 0),
            Scalar::Pointer(p) => Ok(p != 0),
            Scalar::Float(f) => Ok(f != 0.0),
            Scalar::Text(t) => Ok(!t.is_empty()),
        }
    }
}

fn scalar_text(scalar: &Scalar) -> String {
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
struct Parser<'a, M: Memory> {
    text: &'a str,
    at: usize,
    local: &'a dyn Fn(&str) -> Option<Place>,
    types: &'a ProgramTypes<'a, M>,
    memory: &'a M,
}

impl<M: Memory> Parser<'_, M> {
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
