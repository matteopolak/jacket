//! One debug session, without any input or output of its own: a request from the editor goes
//! in, the response comes out, and `lldb-dap` is whatever implements [`Lldb`].
use std::cell::RefCell;
use std::fmt::Write as _;
use std::path::Path;

use jaic::debug_table::{Procedure, Table, Variable};
use jaic::debugger::interpolate;
use jaic::fxhash::HashMap;
use jaic::interp::expression::{self, Value as Read};
use jaic::interp::inspect::{self, Memory, Place, ProgramTypes, Scalar, TypeRef, Types};
use jaic::ir::DebugType;
use serde_json::{Value, json};

use super::base64;
use super::breakpoints::Rules;

/// The debug adapter that controls the process.
pub trait Lldb {
    /// Sends one request and waits for its response: the body, or the message of a failure.
    ///
    /// # Errors
    /// The adapter refused the request or is gone.
    fn call(&mut self, command: &str, arguments: &Value) -> Result<Value, String>;
}

/// The procedure a fatal check of the language calls after its message, to be broken on
/// (`stdlib/Runtime_Support/checks.jai`).
pub(super) const CHECK_STOP: &str = "__jaic_check_stop";

/// The frames of the check itself: [`CHECK_STOP`] and the procedure that reports the failure.
const CHECK_FRAMES: u64 = 2;

/// The procedure of a stack frame. `lldb` marks the name of a frame of optimized code.
fn procedure_name(frame: &Value) -> &str {
    let name = frame["name"].as_str().unwrap_or_default();

    name.strip_suffix(" [opt]").unwrap_or(name)
}

/// Where a stack frame the editor was given is, to know whose variables it has.
#[derive(Clone)]
struct Frame {
    procedure: String,
    file: String,
    line: u32,
}

/// The most members or elements one request lists.
const MOST_CHILDREN: u64 = 10_000;

/// What a list of `lldb-dap`'s holds, which says where the types of its entries come from.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Scope {
    Locals,
    Globals,
    /// Registers, and the members of a value `lldb-dap` shows itself: no variables of the
    /// program, so none has a type of the program.
    Other,
}

impl Scope {
    fn of(scope: &Value) -> Self {
        match scope["name"].as_str() {
            Some("Locals") => Self::Locals,
            Some("Globals") => Self::Globals,
            _ => Self::Other,
        }
    }
}

/// What a `variablesReference` given to the editor stands for.
#[derive(Clone, Copy)]
enum Handle {
    /// The entries `lldb-dap` lists under a reference of its own, in the frame of this
    /// identifier.
    Listed(i64, i64, Scope),
    /// The members or elements of a value read here, and the frame it was listed in.
    Place(Place, Option<i64>),
}

/// A variable as `lldb-dap` lists it.
struct Listed {
    name: String,
    type_name: String,
    value: String,
    /// Where it is in the program, when it is in memory.
    addr: Option<u64>,
    reference: i64,
}

/// A step the editor asked for, to know where it ends.
struct Step {
    thread: i64,
    kind: StepKind,
    /// The frames of the thread and the line of the innermost one, where it started.
    from: Position,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum StepKind {
    Over,
    Into,
    Out,
    /// One instruction.
    Instruction,
}

#[derive(PartialEq, Eq)]
struct Position {
    depth: usize,
    line: Option<u64>,
    path: Option<String>,
}

/// What a hit of breakpoints with rules does.
pub struct Hit {
    /// Whether the program stays stopped.
    pub stops: bool,
    /// Lines for the debug console.
    pub said: Vec<String>,
}

/// What becomes of a request of the editor.
pub enum Reply {
    /// Answered here: the body of the response, or the message of a failed one.
    Here(Result<Value, String>),
    /// For `lldb-dap` to answer.
    Forward,
}

/// The state of a session between two requests.
pub struct Session<L: Lldb> {
    lldb: RefCell<L>,
    types: HashMap<u32, DebugType>,
    files: Vec<String>,
    procedures: Vec<Procedure>,
    globals: Vec<Variable>,
    frames: HashMap<i64, Frame>,
    handles: Vec<Handle>,
    rules: Rules,
    step: Option<Step>,
    failed_check: Option<FailedCheck>,
}

/// What the expressions of a frame can name.
#[derive(Default)]
struct Locals {
    /// Each variable by its name: where it is, or how it is listed when it cannot be typed.
    named: HashMap<String, Result<Place, Value>>,
    /// Those a `using` takes the members of.
    lenders: Vec<Place>,
}

impl Locals {
    fn find(&self, types: &impl Types, memory: &impl Memory, name: &str) -> Option<Place> {
        match self.named.get(name) {
            Some(found) => found.as_ref().ok().copied(),
            None => expression::lent(types, memory, self.lenders.iter().copied(), name),
        }
    }
}

/// The failed check a thread is stopped in.
#[derive(Clone)]
pub struct FailedCheck {
    pub thread: i64,
    /// The file and line of the frame whose check failed.
    pub place: Option<(String, u64)>,
}

/// Reads the stopped program's memory through `lldb-dap`.
struct Process<'a, L: Lldb>(&'a RefCell<L>);

impl<L: Lldb> Memory for Process<'_, L> {
    fn read(&self, addr: u64, len: usize) -> Option<Vec<u8>> {
        if len == 0 {
            return Some(Vec::new());
        }

        let body = self
            .0
            .borrow_mut()
            .call(
                "readMemory",
                &json!({"memoryReference": format!("{addr:#x}"), "count": len}),
            )
            .ok()?;
        let bytes = base64::decode(body["data"].as_str()?)?;

        // A read that stops short of the end of a mapping is not the value.
        (bytes.len() == len).then_some(bytes)
    }
}

/// Whether the path of a frame is the file the program was built from.
fn same_file(built: &str, shown: &str) -> bool {
    let canonical = |p: &str| std::fs::canonicalize(p).unwrap_or_else(|_| p.into());

    built == shown || Path::new(shown).ends_with(built) || canonical(built) == canonical(shown)
}

/// A name of `lldb-dap`'s: two variables of one name in a frame are listed as
/// `name @ file.jai:12`.
fn declared(listed: &str) -> (&str, Option<u32>) {
    match listed.split_once(" @ ") {
        Some((name, place)) => (
            name,
            place.rsplit(':').next().and_then(|line| line.parse().ok()),
        ),
        None => (listed, None),
    }
}

fn address(text: &Value) -> Option<u64> {
    let text = text.as_str()?;

    u64::from_str_radix(text.strip_prefix("0x")?, 16).ok()
}

impl<L: Lldb> Session<L> {
    /// A session over `lldb`, showing values with the program's types.
    pub fn new(lldb: L, table: Table) -> Self {
        let mut session = Self {
            lldb: RefCell::new(lldb),
            types: HashMap::default(),
            files: Vec::new(),
            procedures: Vec::new(),
            globals: Vec::new(),
            frames: HashMap::default(),
            handles: Vec::new(),
            rules: Rules::default(),
            step: None,
            failed_check: None,
        };

        session.set_table(table);
        session
    }

    /// Answers the editor's request `command`, when it is one that is answered here.
    pub fn handle(&mut self, command: &str, arguments: &Value) -> Reply {
        match command {
            "variables" => Reply::Here(self.variables(arguments)),
            // A backtick starts a command for lldb itself, as `lldb-dap` has it.
            "evaluate"
                if !arguments["expression"]
                    .as_str()
                    .is_some_and(|e| e.starts_with('`')) =>
            {
                Reply::Here(self.evaluate(arguments))
            }
            "scopes" => Reply::Here(self.scopes(arguments)),
            "setVariable" => Reply::Here(self.set_variable(arguments)),
            "setBreakpoints" | "setFunctionBreakpoints" => {
                Reply::Here(self.set_breakpoints(command, arguments))
            }
            "stackTrace" => Reply::Here(self.stack_trace(arguments)),
            _ => {
                // What was listed at one stop means nothing once the program runs again.
                if matches!(
                    command,
                    "continue" | "next" | "stepIn" | "stepOut" | "restartFrame"
                ) {
                    self.step = self.step_of(command, arguments);
                    self.resumed();
                }

                Reply::Forward
            }
        }
    }

    fn position(&self, thread: i64) -> Option<Position> {
        let stack = self.call("stackTrace", &json!({"threadId": thread})).ok()?;
        let frames = stack["stackFrames"].as_array()?;
        let top = frames.first()?;

        Some(Position {
            depth: frames.len(),
            line: top["line"].as_u64(),
            path: top["source"]["path"].as_str().map(str::to_string),
        })
    }

    /// The step the request `command` starts, if it is one.
    fn step_of(&self, command: &str, arguments: &Value) -> Option<Step> {
        let kind = match command {
            "next" => StepKind::Over,
            "stepIn" => StepKind::Into,
            "stepOut" => StepKind::Out,
            _ => return None,
        };
        let kind = if arguments["granularity"] == "instruction" {
            StepKind::Instruction
        } else {
            kind
        };
        let thread = arguments["threadId"].as_i64()?;

        Some(Step {
            thread,
            kind,
            from: self.position(thread)?,
        })
    }

    /// Whether the step under way is over where `thread` stands. `lldb` reports a step that
    /// ends on a breakpoint as a hit of it.
    pub fn step_ends(&self, thread: i64) -> bool {
        let Some(step) = self.step.as_ref().filter(|step| step.thread == thread) else {
            return false;
        };
        let Some(now) = self.position(thread) else {
            return false;
        };
        let was = &step.from;

        match step.kind {
            StepKind::Over => now.depth < was.depth || (now.depth == was.depth && now != *was),
            StepKind::Into => now != *was,
            StepKind::Out => now.depth < was.depth,
            StepKind::Instruction => true,
        }
    }

    /// The editor has been told of a stop, which ends any step.
    pub fn stopped(&mut self) {
        self.step = None;
    }

    /// The program runs again.
    pub fn resumed(&mut self) {
        self.handles.clear();
        self.frames.clear();
        self.failed_check = None;
    }

    /// Sets breakpoints with `lldb`, which is not given their rules.
    fn set_breakpoints(&mut self, command: &str, arguments: &Value) -> Result<Value, String> {
        let mut arguments = arguments.clone();
        let rules = Rules::take(command, &mut arguments);
        let mut body = self.call(command, &arguments)?;

        self.rules.install(rules, &mut body);

        Ok(body)
    }

    /// Whether a rule decides if a hit of the breakpoints `ids` stops.
    pub fn ruled(&self, ids: &[i64]) -> bool {
        ids.iter().any(|&id| self.rules.has(id))
    }

    /// Checks the rules of the breakpoints `ids`, which `thread` is stopped at.
    pub fn hit(&mut self, thread: i64, ids: &[i64]) -> Hit {
        let mut hit = Hit {
            // A breakpoint with no rule stops.
            stops: !ids.iter().all(|&id| self.rules.has(id)) || ids.is_empty(),
            said: Vec::new(),
        };
        let locals = self
            .stack_trace(&json!({"threadId": thread, "startFrame": 0, "levels": 1}))
            .and_then(|stack| self.locals(&stack["stackFrames"][0]["id"]))
            .unwrap_or_default();

        for &id in ids {
            let Some(rule) = self.rules.get_mut(id) else {
                continue;
            };
            let process = Process(&self.lldb);
            let types = ProgramTypes {
                debug_types: &self.types,
                memory: &process,
            };
            let local = |name: &str| locals.find(&types, &process, name);

            if let Some(condition) = &rule.condition {
                match expression::holds(&types, &process, &local, condition) {
                    Ok(true) => {}
                    Ok(false) => continue,
                    // A condition that cannot be read stops, so that the user sees why.
                    Err(why) => hit
                        .said
                        .push(format!("breakpoint condition `{condition}`: {why}\n")),
                }
            }

            rule.hits += 1;

            if rule
                .hit_count
                .is_some_and(|count| !count.accepts(rule.hits))
            {
                continue;
            }

            let Some(message) = &rule.log_message else {
                hit.stops = true;
                continue;
            };
            let message = interpolate(message, |text| {
                let read = expression::evaluate(&types, &process, &local, text)?;

                Ok(match read {
                    Read::Place(place) => inspect::summary(&types, &process, place),
                    Read::Pointer {
                        addr, ..
                    } => expression::scalar_text(&Scalar::Pointer(addr)),
                    Read::Scalar(scalar) => expression::scalar_text(&scalar),
                })
            });

            hit.said.push(format!("{message}\n"));
        }

        hit
    }

    /// The adapter underneath.
    pub fn lldb(&mut self) -> &mut L {
        self.lldb.get_mut()
    }

    /// Shows values with the types of the program that was just built.
    pub fn set_table(&mut self, table: Table) {
        self.types = table.types.into_iter().collect();
        self.files = table.files;
        self.procedures = table.procedures;
        self.globals = table.globals;
        self.handles.clear();
        self.frames.clear();
    }

    /// The stack, as `lldb-dap` has it; where each frame is, is kept.
    fn stack_trace(&mut self, arguments: &Value) -> Result<Value, String> {
        let thread = arguments["threadId"].as_i64();
        let hidden = if thread.is_some() && thread == self.failed_check().map(|c| c.thread) {
            CHECK_FRAMES
        } else {
            0
        };
        let mut arguments = arguments.clone();

        // The editor's frames are those below the check's own.
        if hidden > 0 {
            let start = arguments["startFrame"].as_u64().unwrap_or(0);

            arguments["startFrame"] = (start + hidden).into();
        }

        let mut body = self.call("stackTrace", &arguments)?;

        if let Some(total) = body["totalFrames"].as_u64() {
            body["totalFrames"] = total.saturating_sub(hidden).into();
        }

        for frame in body["stackFrames"].as_array().into_iter().flatten() {
            let text = |v: &Value| v.as_str().unwrap_or_default().to_string();

            if let Some(id) = frame["id"].as_i64() {
                self.frames.insert(
                    id,
                    Frame {
                        procedure: procedure_name(frame).to_string(),
                        file: text(&frame["source"]["path"]),
                        line: frame["line"]
                            .as_u64()
                            .and_then(|l| u32::try_from(l).ok())
                            .unwrap_or(0),
                    },
                );
            }
        }

        Ok(body)
    }

    /// The failed check a thread is stopped in.
    pub fn failed_check(&self) -> Option<&FailedCheck> {
        self.failed_check.as_ref()
    }

    /// Whether `thread`, stopped at a breakpoint, is in a failed check; its stack is then shown
    /// from the frame whose check failed.
    pub fn stopped_in_check(&mut self, thread: i64) -> bool {
        let frame_at = |session: &Self, at: u64| {
            session
                .call(
                    "stackTrace",
                    &json!({"threadId": thread, "startFrame": at, "levels": 1}),
                )
                .ok()
                .map(|body| body["stackFrames"][0].clone())
        };

        if frame_at(self, 0).is_none_or(|top| procedure_name(&top) != CHECK_STOP) {
            return false;
        }

        let place = frame_at(self, CHECK_FRAMES).and_then(|frame| {
            let path = frame["source"]["path"].as_str()?;

            Some((path.to_string(), frame["line"].as_u64()?))
        });

        self.failed_check = Some(FailedCheck {
            thread,
            place,
        });
        true
    }

    /// The procedures a frame may be in: of its name and file, the nearest declared above its
    /// line. Several are the instances of a polymorph.
    fn procedures_of(&self, frame: i64) -> Vec<&Procedure> {
        let Some(frame) = self.frames.get(&frame) else {
            return Vec::new();
        };
        let mut found: Vec<&Procedure> = self
            .procedures
            .iter()
            .filter(|p| {
                p.name == frame.procedure
                    && p.line <= frame.line
                    && self
                        .files
                        .get(p.file as usize)
                        .is_some_and(|file| same_file(file, &frame.file))
            })
            .collect();
        let nearest = found.iter().map(|p| p.line).max();

        found.retain(|p| Some(p.line) == nearest);
        found
    }

    /// The type of a variable listed in `scope`, or `None` where it cannot be told: the
    /// program's variables of its name have different types and `lldb`'s name of the type does
    /// not choose one. What is not in scope yet is not listed at all: the debug information
    /// gives each declaration a lexical block of its own.
    fn type_of(&self, frame: i64, scope: Scope, listed: &Listed) -> Option<u32> {
        let (name, line) = declared(&listed.name);
        let named = |v: &&Variable| v.name == name && line.is_none_or(|line| v.line == line);
        let mut keys: Vec<u32> = match scope {
            Scope::Locals => self
                .procedures_of(frame)
                .into_iter()
                .flat_map(|p| &p.variables)
                .filter(named)
                .map(|v| v.ty)
                .collect(),
            Scope::Globals => self.globals.iter().filter(named).map(|v| v.ty).collect(),
            Scope::Other => Vec::new(),
        };

        keys.sort_unstable();
        keys.dedup();

        if keys.len() > 1 {
            keys.retain(|key| {
                self.types
                    .get(key)
                    .is_some_and(|ty| ty.name == listed.type_name)
            });
        }

        (keys.len() == 1).then(|| keys[0])
    }

    fn call(&self, command: &str, arguments: &Value) -> Result<Value, String> {
        self.lldb.borrow_mut().call(command, arguments)
    }

    fn keep(&mut self, handle: Handle) -> i64 {
        self.handles.push(handle);
        self.handles.len() as i64
    }

    /// The scopes of a frame: `lldb-dap`'s own, under references of ours.
    fn scopes(&mut self, arguments: &Value) -> Result<Value, String> {
        let mut body = self.call("scopes", arguments)?;
        let frame = arguments["frameId"].as_i64().unwrap_or(0);

        for scope in body["scopes"].as_array_mut().into_iter().flatten() {
            let holds = Scope::of(scope);
            let reference = scope["variablesReference"].as_i64().unwrap_or(0);

            scope["variablesReference"] = self.keep(Handle::Listed(reference, frame, holds)).into();
        }

        Ok(body)
    }

    fn listed(&self, reference: i64) -> Result<Vec<Listed>, String> {
        let body = self.call("variables", &json!({"variablesReference": reference}))?;
        let text = |v: &Value| v.as_str().unwrap_or_default().to_string();

        Ok(body["variables"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|v| Listed {
                name: text(&v["name"]),
                type_name: text(&v["type"]),
                value: text(&v["value"]),
                addr: address(&v["memoryReference"]),
                reference: v["variablesReference"].as_i64().unwrap_or(0),
            })
            .collect())
    }

    fn program_types<'a>(
        &'a self,
        process: &'a Process<'a, L>,
    ) -> ProgramTypes<'a, Process<'a, L>> {
        ProgramTypes {
            debug_types: &self.types,
            memory: process,
        }
    }

    /// Where a listed variable is and what it is, when its type is known.
    fn place(&self, listed: &Listed, ty: Option<u32>) -> Option<Place> {
        Some(Place {
            addr: listed.addr?,
            ty: u64::from(ty?),
        })
    }

    /// A value of the program as the Variables view shows it.
    fn shown(&mut self, name: &str, place: Place, frame: Option<i64>) -> Value {
        let (value, type_name, count, indexed) = {
            let process = Process(&self.lldb);
            let types = self.program_types(&process);
            let (count, indexed) = inspect::child_count(&types, &process, place);

            (
                inspect::summary(&types, &process, place),
                types.name(place.ty),
                count,
                indexed,
            )
        };
        let reference = if count > 0 {
            self.keep(Handle::Place(place, frame))
        } else {
            0
        };
        let mut variable = json!({
            "name": name,
            "value": value,
            "type": type_name,
            "variablesReference": reference,
        });

        if count > 0 {
            let kind = if indexed {
                "indexedVariables"
            } else {
                "namedVariables"
            };

            variable[kind] = count.into();
        }

        variable
    }

    /// What `evaluate` answers for a pointer to a `to` that a cast made.
    fn cast_pointer(&mut self, addr: u64, to: TypeRef, frame: Option<i64>) -> Value {
        let place = Place {
            addr,
            ty: to,
        };
        let (type_name, count) = {
            let process = Process(&self.lldb);
            let types = self.program_types(&process);
            let count = if addr == 0 {
                0
            } else {
                inspect::child_count(&types, &process, place).0
            };

            (format!("*{}", types.name(to)), count)
        };
        let reference = if count > 0 {
            self.keep(Handle::Place(place, frame))
        } else {
            0
        };

        json!({
            "result": expression::scalar_text(&Scalar::Pointer(addr)),
            "type": type_name,
            "variablesReference": reference,
        })
    }

    /// A variable `lldb-dap` listed: as a Jai value when its type is known, else (a register, a
    /// C frame, a type that cannot be told apart) as `lldb-dap` has it.
    fn listed_variable(&mut self, listed: &Listed, frame: i64, ty: Option<u32>) -> Value {
        if let Some(place) = self.place(listed, ty) {
            return self.shown(&listed.name, place, Some(frame));
        }

        let reference = if listed.reference > 0 {
            self.keep(Handle::Listed(listed.reference, frame, Scope::Other))
        } else {
            0
        };

        json!({
            "name": listed.name,
            "value": listed.value,
            "type": listed.type_name,
            "variablesReference": reference,
        })
    }

    /// What `variablesReference` stands for, while the program has not run.
    fn handle_of(&self, arguments: &Value) -> Result<Handle, String> {
        let reference = arguments["variablesReference"].as_i64().unwrap_or(0);

        usize::try_from(reference - 1)
            .ok()
            .and_then(|at| self.handles.get(at).copied())
            .ok_or_else(|| "that value is gone: the program has run since it was listed".into())
    }

    fn set_variable(&mut self, arguments: &Value) -> Result<Value, String> {
        let name = arguments["name"].as_str().unwrap_or_default();
        let text = arguments["value"].as_str().unwrap_or_default();
        let (place, frame) = match self.handle_of(arguments)? {
            Handle::Listed(of, frame, scope) => {
                let listed = self
                    .listed(of)?
                    .into_iter()
                    .find(|listed| listed.name == name)
                    .ok_or_else(|| format!("there is no `{name}` here"))?;
                let ty = self.type_of(frame, scope, &listed);
                let Some(place) = self.place(&listed, ty) else {
                    return self.set_listed(arguments, of, frame);
                };

                (place, Some(frame))
            }
            Handle::Place(holder, frame) => {
                let process = Process(&self.lldb);
                let types = self.program_types(&process);
                let (total, indexed) = inspect::child_count(&types, &process, holder);
                // An element is found by its index, so an array of any length is not listed.
                let at = name
                    .strip_prefix('[')
                    .and_then(|name| name.strip_suffix(']'))
                    .filter(|_| indexed)
                    .and_then(|at| at.parse().ok());
                let (start, count) = match at {
                    Some(at) => (at, 1),
                    None => (0, total.min(MOST_CHILDREN)),
                };
                let child = inspect::children(&types, &process, holder, start, count)
                    .into_iter()
                    .find(|child| child.name == name)
                    .ok_or_else(|| format!("there is no `{name}` here"))?;

                (child.place, frame)
            }
        };
        let locals = match frame {
            Some(frame) => self.locals(&frame.into())?,
            None => Locals::default(),
        };
        let bytes = {
            let process = Process(&self.lldb);
            let types = self.program_types(&process);
            let local = |name: &str| locals.find(&types, &process, name);

            expression::assigned(&types, &process, &local, place, text)?
        };

        self.write(place.addr, &bytes)?;

        Ok(self.shown(name, place, frame))
    }

    /// Writes `bytes` to the program's memory at `addr`.
    fn write(&self, addr: u64, bytes: &[u8]) -> Result<(), String> {
        if bytes.is_empty() {
            return Ok(());
        }

        // `lldb`'s own command: not every `lldb-dap` that is taken has `writeMemory`.
        let mut command = format!("`memory write {addr:#x}");

        for byte in bytes {
            let _ = write!(command, " {byte:#04x}");
        }

        self.call(
            "evaluate",
            &json!({"expression": command, "context": "repl"}),
        )?;

        // A command that failed is answered like one that did not.
        if Process(&self.lldb).read(addr, bytes.len()).as_deref() != Some(bytes) {
            return Err(format!(
                "the program's memory at {addr:#x} cannot be written"
            ));
        }

        Ok(())
    }

    /// `lldb-dap` sets what it shows itself, such as a register, under its reference `of`.
    fn set_listed(&mut self, arguments: &Value, of: i64, frame: i64) -> Result<Value, String> {
        let mut arguments = arguments.clone();

        arguments["variablesReference"] = of.into();

        let mut body = self.call("setVariable", &arguments)?;

        if let Some(reference) = body["variablesReference"].as_i64().filter(|&r| r > 0) {
            body["variablesReference"] = self
                .keep(Handle::Listed(reference, frame, Scope::Other))
                .into();
        }

        Ok(body)
    }

    fn variables(&mut self, arguments: &Value) -> Result<Value, String> {
        let handle = self.handle_of(arguments)?;
        let variables: Vec<Value> = match handle {
            Handle::Listed(of, frame, scope) => {
                let mut shown = Vec::new();

                for listed in self.listed(of)? {
                    let ty = self.type_of(frame, scope, &listed);

                    shown.push(self.listed_variable(&listed, frame, ty));
                }

                shown
            }
            Handle::Place(place, frame) => {
                let start = arguments["start"].as_u64().unwrap_or(0);
                // No count, or zero, asks for all of them.
                let asked = arguments["count"].as_u64().filter(|&count| count > 0);
                // A huge array, or a view whose count is garbage, is not listed whole.
                let count = asked.unwrap_or(u64::MAX).min(MOST_CHILDREN);
                let (children, total) = {
                    let process = Process(&self.lldb);
                    let types = self.program_types(&process);

                    (
                        inspect::children(&types, &process, place, start, count),
                        inspect::child_count(&types, &process, place).0,
                    )
                };
                let mut shown: Vec<Value> = children
                    .into_iter()
                    .map(|child| self.shown(&child.name, child.place, frame))
                    .collect();
                let left = total.saturating_sub(start.saturating_add(count));

                if left > 0 && asked.is_none_or(|asked| asked > count) {
                    shown.push(json!({"name": "...", "value": format!("{left} more"), "variablesReference": 0}));
                }

                shown
            }
        };

        Ok(json!({"variables": variables}))
    }

    /// The variables of frame `frame` by name, each the one in scope: where it is, or, when its
    /// type cannot be told, the text `lldb-dap` has for it.
    fn locals(&mut self, frame: &Value) -> Result<Locals, String> {
        let scopes = self.call("scopes", &json!({"frameId": frame}))?;
        let id = frame.as_i64().unwrap_or(0);
        let mut locals = Locals::default();
        // The line of the declaration behind each local: of two of one name, both in scope,
        // the later one is the inner one.
        let mut lines: HashMap<String, u32> = HashMap::default();

        for scope in scopes["scopes"].as_array().into_iter().flatten() {
            let registers = scope["presentationHint"] == "registers";
            let holds = Scope::of(scope);
            let Some(reference) = scope["variablesReference"].as_i64().filter(|_| !registers)
            else {
                continue;
            };

            for listed in self.listed(reference)? {
                let (name, line) = declared(&listed.name);
                let inner = holds == Scope::Locals
                    && line.is_some_and(|line| lines.get(name).is_some_and(|&held| line > held));

                if locals.named.contains_key(name) && !inner {
                    continue;
                }

                if let Some(line) = line.filter(|_| holds == Scope::Locals) {
                    lines.insert(name.to_string(), line);
                }

                let ty = self.type_of(id, holds, &listed);
                let found = self.place(&listed, ty).ok_or_else(
                    || json!({"result": listed.value, "type": listed.type_name, "variablesReference": 0}),
                );

                if let Ok(place) = &found
                    && holds == Scope::Locals
                    && self
                        .procedures_of(id)
                        .into_iter()
                        .flat_map(|p| &p.variables)
                        .any(|v| v.lends && v.name == name)
                {
                    locals.lenders.push(*place);
                }

                locals.named.insert(name.to_string(), found);
            }
        }

        Ok(locals)
    }

    fn evaluate(&mut self, arguments: &Value) -> Result<Value, String> {
        let text = arguments["expression"].as_str().unwrap_or_default();
        let locals = match &arguments["frameId"] {
            Value::Null => Locals::default(),
            frame => self.locals(frame)?,
        };

        if let Some(Err(as_listed)) = locals.named.get(text.trim()) {
            return Ok(as_listed.clone());
        }

        let read = {
            let process = Process(&self.lldb);
            let types = self.program_types(&process);
            let local = |name: &str| locals.find(&types, &process, name);

            expression::evaluate(&types, &process, &local, text)?
        };
        let (scalar, type_name) = match read {
            Read::Place(place) => {
                let mut shown = self.shown(text, place, arguments["frameId"].as_i64());

                shown["result"] = shown["value"].take();

                return Ok(shown);
            }
            // A pointer a cast made is no value in memory; it opens into what it points to.
            Read::Pointer {
                addr,
                to,
            } => return Ok(self.cast_pointer(addr, to, arguments["frameId"].as_i64())),
            Read::Scalar(scalar) => {
                let type_name = match scalar {
                    Scalar::Bool(_) => "bool",
                    Scalar::Int(_) => "s64",
                    Scalar::Float(_) => "float64",
                    Scalar::Text(_) => "string",
                    Scalar::Pointer(_) => "*void",
                };

                (scalar, type_name)
            }
        };

        Ok(json!({
            "result": expression::scalar_text(&scalar),
            "type": type_name,
            "variablesReference": 0,
        }))
    }
}

#[cfg(test)]
mod tests {
    use jaic::ir::{DebugField, DebugTypeKind};

    use super::*;

    const AT: u64 = 0x1000;

    /// An `lldb-dap` stopped in a frame with `point: Point = {3, 4}`, `n: s64 = 7` and a
    /// variable of a C type.
    #[derive(Default)]
    struct Script {
        asked: Vec<String>,
    }

    impl Lldb for Script {
        fn call(&mut self, command: &str, arguments: &Value) -> Result<Value, String> {
            self.asked.push(command.to_string());

            Ok(match command {
                "stackTrace" => json!({"stackFrames": [
                    {"id": 1, "name": "main", "line": 9, "source": {"path": "/main.jai"}},
                ]}),
                "scopes" => json!({"scopes": [
                    {"name": "Locals", "variablesReference": 100},
                    {"name": "Registers", "variablesReference": 200, "presentationHint": "registers"},
                ]}),
                "variables" => {
                    assert_eq!(arguments["variablesReference"], 100);

                    json!({"variables": [
                        {"name": "point", "type": "Point", "value": "Point", "memoryReference": "0x1000", "variablesReference": 4},
                        {"name": "n", "type": "s64", "value": "7", "memoryReference": "0x1010", "variablesReference": 0},
                        {"name": "file", "type": "FILE *", "value": "0x0", "variablesReference": 0},
                    ]})
                }
                "readMemory" => {
                    let from = (address(&arguments["memoryReference"]).unwrap() - AT) as usize;
                    let count = arguments["count"].as_u64().unwrap() as usize;
                    // 3, 4, 7 as little-endian words.
                    let words = ["AwAAAAAAAAA=", "BAAAAAAAAAA=", "BwAAAAAAAAA="];

                    if count == 8 {
                        json!({"data": words[from / 8]})
                    } else {
                        assert_eq!((from, count), (0, 16));
                        json!({"data": "AwAAAAAAAAAEAAAAAAAAAA=="})
                    }
                }
                other => return Err(format!("unexpected {other}")),
            })
        }
    }

    fn types() -> Vec<(u32, DebugType)> {
        let ty = |name: &str, size, kind| DebugType {
            name: name.into(),
            size,
            align: 8,
            kind,
            scope: None,
        };
        let field = |name: &str, offset| DebugField {
            name: name.into(),
            ty: 1,
            offset,
            using: false,
        };

        vec![
            (
                1,
                ty(
                    "s64",
                    8,
                    DebugTypeKind::Int {
                        signed: true,
                    },
                ),
            ),
            (
                2,
                ty(
                    "Point",
                    16,
                    DebugTypeKind::Struct {
                        fields: vec![field("x", 0), field("y", 8)],
                        union: false,
                        tags: None,
                    },
                ),
            ),
        ]
    }

    /// The frame `main` of `/main.jai`, stopped on line 9, with the variables of the script.
    fn table() -> Table {
        let variable = |name: &str, ty, line| Variable {
            name: name.into(),
            ty,
            line,
            parameter: false,
            lends: false,
        };

        Table {
            files: vec!["/main.jai".into()],
            types: types(),
            procedures: vec![Procedure {
                name: "main".into(),
                file: 0,
                line: 3,
                variables: vec![variable("point", 2, 4), variable("n", 1, 5)],
            }],
            globals: Vec::new(),
        }
    }

    fn session() -> Session<Script> {
        let mut session = Session::new(Script::default(), table());

        ask(&mut session, "stackTrace", json!({"threadId": 1})).unwrap();
        session
    }

    fn ask(
        session: &mut Session<Script>,
        command: &str,
        arguments: Value,
    ) -> Result<Value, String> {
        match session.handle(command, &arguments) {
            Reply::Here(answer) => answer,
            Reply::Forward => panic!("`{command}` is left to lldb-dap"),
        }
    }

    fn locals(session: &mut Session<Script>) -> Vec<Value> {
        let scopes = ask(session, "scopes", json!({"frameId": 1})).unwrap();
        let reference = scopes["scopes"][0]["variablesReference"].clone();
        let body = ask(
            session,
            "variables",
            json!({"variablesReference": reference}),
        )
        .unwrap();

        body["variables"].as_array().unwrap().clone()
    }

    #[test]
    fn variables_are_shown_as_the_program_types_them_and_open_into_members() {
        let mut session = session();
        let locals = locals(&mut session);

        assert_eq!(locals[0]["value"], "{x = 3, y = 4}");
        assert_eq!(locals[0]["namedVariables"], 2);
        assert_eq!(locals[1]["value"], "7");
        assert_eq!(locals[1]["variablesReference"], 0);
        // A type the program does not have is left as `lldb-dap` shows it.
        assert_eq!(locals[2]["value"], "0x0");

        let members = ask(
            &mut session,
            "variables",
            json!({"variablesReference": locals[0]["variablesReference"]}),
        )
        .unwrap();

        assert_eq!(members["variables"][1]["name"], "y");
        assert_eq!(members["variables"][1]["value"], "4");
    }

    #[test]
    fn expressions_read_the_variables_of_the_frame() {
        let mut session = session();
        let mut result = |expression: &str| {
            ask(
                &mut session,
                "evaluate",
                json!({"expression": expression, "frameId": 1}),
            )
            .map(|body| body["result"].as_str().unwrap().to_string())
        };

        assert_eq!(result("point.x * n").unwrap(), "21");
        assert_eq!(result("point").unwrap(), "{x = 3, y = 4}");
        // A type the program does not have is shown as `lldb-dap` shows it.
        assert_eq!(result("file").unwrap(), "0x0");
        assert_eq!(
            result("missing").unwrap_err(),
            "`missing` is not a variable of this frame"
        );
    }

    #[test]
    fn a_reference_from_before_the_program_ran_is_refused() {
        let mut session = session();
        let locals = locals(&mut session);
        let old = &locals[0]["variablesReference"];

        assert!(matches!(
            session.handle("continue", &json!({"threadId": 1})),
            Reply::Forward
        ));

        let gone = ask(
            &mut session,
            "variables",
            json!({"variablesReference": old}),
        )
        .unwrap_err();

        assert!(gone.contains("is gone"), "{gone}");
    }
}
