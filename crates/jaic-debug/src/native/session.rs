//! One debug session, without any input or output of its own: a request from the editor goes
//! in, the response comes out, and `lldb-dap` is whatever implements [`Lldb`].
use std::cell::RefCell;
use std::path::Path;

use jaic::debug_table::{Procedure, Table, Variable};
use jaic::fxhash::HashMap;
use jaic::interp::expression::{self, Value as Read};
use jaic::interp::inspect::{self, Memory, Place, ProgramTypes, Scalar, Types};
use jaic::ir::DebugType;
use serde_json::{Value, json};

use super::base64;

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

/// Where a stack frame the editor was given is, to know whose variables it has.
#[derive(Clone)]
struct Frame {
    procedure: String,
    file: String,
    line: u32,
}

/// What a `variablesReference` given to the editor stands for.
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

#[derive(Clone, Copy)]
enum Handle {
    /// The entries `lldb-dap` lists under a reference of its own, in the frame of this
    /// identifier.
    Listed(i64, i64, Scope),
    /// The members or elements of a value read here.
    Place(Place),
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
    /// The thread stopped in a failed check.
    failed_check: Option<i64>,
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
            "stackTrace" => Reply::Here(self.stack_trace(arguments)),
            _ => {
                // What was listed at one stop means nothing once the program runs again.
                if matches!(
                    command,
                    "continue" | "next" | "stepIn" | "stepOut" | "restartFrame"
                ) {
                    self.handles.clear();
                    self.frames.clear();
                    self.failed_check = None;
                }

                Reply::Forward
            }
        }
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
        let hidden = if thread.is_some() && thread == self.failed_check {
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
                        // `lldb` marks the name of a frame of optimized code.
                        procedure: text(&frame["name"]).trim_end_matches(" [opt]").to_string(),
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

    /// The thread stopped in a failed check.
    pub fn failed_check(&self) -> Option<i64> {
        self.failed_check
    }

    /// Whether `thread`, stopped at a breakpoint, is in a failed check; its stack is then shown
    /// from the frame whose check failed.
    pub fn stopped_in_check(&mut self, thread: i64) -> bool {
        let top = self.call(
            "stackTrace",
            &json!({"threadId": thread, "startFrame": 0, "levels": 1}),
        );
        let failed = top.is_ok_and(|body| body["stackFrames"][0]["name"] == CHECK_STOP);

        if failed {
            self.failed_check = Some(thread);
        }

        failed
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
    fn shown(&mut self, name: &str, place: Place) -> Value {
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
            self.keep(Handle::Place(place))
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

    /// A variable `lldb-dap` listed: as a Jai value when its type is known, else (a register, a
    /// C frame, a type that cannot be told apart) as `lldb-dap` has it.
    fn listed_variable(&mut self, listed: &Listed, frame: i64, ty: Option<u32>) -> Value {
        if let Some(place) = self.place(listed, ty) {
            return self.shown(&listed.name, place);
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

    fn variables(&mut self, arguments: &Value) -> Result<Value, String> {
        let reference = arguments["variablesReference"].as_i64().unwrap_or(0);
        let handle = usize::try_from(reference - 1)
            .ok()
            .and_then(|at| self.handles.get(at).copied())
            .ok_or("that value is gone: the program has run since it was listed")?;
        let variables: Vec<Value> = match handle {
            Handle::Listed(of, frame, scope) => {
                let mut shown = Vec::new();

                for listed in self.listed(of)? {
                    let ty = self.type_of(frame, scope, &listed);

                    shown.push(self.listed_variable(&listed, frame, ty));
                }

                shown
            }
            Handle::Place(place) => {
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
                    .map(|child| self.shown(&child.name, child.place))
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
    fn locals(&mut self, frame: &Value) -> Result<HashMap<String, Result<Place, Value>>, String> {
        let scopes = self.call("scopes", &json!({"frameId": frame}))?;
        let id = frame.as_i64().unwrap_or(0);
        let mut locals = HashMap::default();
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

                if locals.contains_key(name) && !inner {
                    continue;
                }

                if let Some(line) = line.filter(|_| holds == Scope::Locals) {
                    lines.insert(name.to_string(), line);
                }

                let ty = self.type_of(id, holds, &listed);
                let found = self.place(&listed, ty).ok_or_else(
                    || json!({"result": listed.value, "type": listed.type_name, "variablesReference": 0}),
                );

                locals.insert(name.to_string(), found);
            }
        }

        Ok(locals)
    }

    fn evaluate(&mut self, arguments: &Value) -> Result<Value, String> {
        let text = arguments["expression"].as_str().unwrap_or_default();
        let locals = match &arguments["frameId"] {
            Value::Null => HashMap::default(),
            frame => self.locals(frame)?,
        };

        if let Some(Err(as_listed)) = locals.get(text.trim()) {
            return Ok(as_listed.clone());
        }

        let read = {
            let process = Process(&self.lldb);
            let local = |name: &str| {
                locals
                    .get(name)
                    .and_then(|found| found.as_ref().ok())
                    .copied()
            };

            expression::evaluate(&self.program_types(&process), &process, &local, text)?
        };
        let (scalar, type_name) = match read {
            Read::Place(place) => {
                let mut shown = self.shown(text, place);

                shown["result"] = shown["value"].take();

                return Ok(shown);
            }
            Read::Pointer {
                addr, ..
            } => (Scalar::Pointer(addr), "*void"),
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
