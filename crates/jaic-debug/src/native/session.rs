//! One debug session, without any input or output of its own: a request from the editor goes
//! in, the response comes out, and `lldb-dap` is whatever implements [`Lldb`].
use std::cell::RefCell;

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

/// What a `variablesReference` given to the editor stands for.
#[derive(Clone, Copy)]
enum Handle {
    /// The variables `lldb-dap` lists under a reference of its own.
    Listed(i64),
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
    handles: Vec<Handle>,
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

fn address(text: &Value) -> Option<u64> {
    let text = text.as_str()?;

    u64::from_str_radix(text.strip_prefix("0x")?, 16).ok()
}

impl<L: Lldb> Session<L> {
    /// A session over `lldb`, showing values with the program's `types`.
    pub fn new(lldb: L, types: HashMap<u32, DebugType>) -> Self {
        Self {
            lldb: RefCell::new(lldb),
            types,
            handles: Vec::new(),
        }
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
            _ => {
                // What was listed at one stop means nothing once the program runs again.
                if matches!(
                    command,
                    "continue" | "next" | "stepIn" | "stepOut" | "restartFrame"
                ) {
                    self.handles.clear();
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
    pub fn set_types(&mut self, types: HashMap<u32, DebugType>) {
        self.types = types;
        self.handles.clear();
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

        for scope in body["scopes"].as_array_mut().into_iter().flatten() {
            let reference = scope["variablesReference"].as_i64().unwrap_or(0);

            // Registers are not Jai values: their list stays as `lldb-dap` shows it.
            scope["variablesReference"] = self.keep(Handle::Listed(reference)).into();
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

    /// Where a listed variable is and what it is, when its type is one of the program's.
    fn place(&self, listed: &Listed) -> Option<Place> {
        let process = Process(&self.lldb);

        Some(Place {
            addr: listed.addr?,
            ty: self.program_types(&process).named(&listed.type_name)?,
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

    /// A variable `lldb-dap` listed: as a Jai value when its type is one of the program's, else
    /// (a register, a C frame) as `lldb-dap` has it.
    fn listed_variable(&mut self, listed: &Listed) -> Value {
        if let Some(place) = self.place(listed) {
            return self.shown(&listed.name, place);
        }

        let reference = if listed.reference > 0 {
            self.keep(Handle::Listed(listed.reference))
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
            Handle::Listed(of) => self
                .listed(of)?
                .into_iter()
                .map(|listed| self.listed_variable(&listed))
                .collect(),
            Handle::Place(place) => {
                let start = arguments["start"].as_u64().unwrap_or(0);
                // No count, or zero, asks for all of them.
                let count = arguments["count"]
                    .as_u64()
                    .filter(|&count| count > 0)
                    .unwrap_or(u64::MAX);
                let children = {
                    let process = Process(&self.lldb);

                    inspect::children(&self.program_types(&process), &process, place, start, count)
                };

                children
                    .into_iter()
                    .map(|child| self.shown(&child.name, child.place))
                    .collect()
            }
        };

        Ok(json!({"variables": variables}))
    }

    /// The variables of frame `frame` by name, the first of a name being the one in scope.
    fn locals(&self, frame: &Value) -> Result<HashMap<String, Place>, String> {
        let scopes = self.call("scopes", &json!({"frameId": frame}))?;
        let mut locals = HashMap::default();

        for scope in scopes["scopes"].as_array().into_iter().flatten() {
            let registers = scope["presentationHint"] == "registers";
            let Some(reference) = scope["variablesReference"].as_i64().filter(|_| !registers)
            else {
                continue;
            };

            for listed in self.listed(reference)? {
                if let Some(place) = self.place(&listed) {
                    locals.entry(listed.name).or_insert(place);
                }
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
        let read = {
            let process = Process(&self.lldb);
            let local = |name: &str| locals.get(name).copied();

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

    fn types() -> HashMap<u32, DebugType> {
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
        let mut types = HashMap::default();

        types.insert(
            1,
            ty(
                "s64",
                8,
                DebugTypeKind::Int {
                    signed: true,
                },
            ),
        );
        types.insert(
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
        );
        types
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
        let mut session = Session::new(Script::default(), types());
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
        let mut session = Session::new(Script::default(), types());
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
        assert_eq!(
            result("file").unwrap_err(),
            "`file` is not a variable of this frame"
        );
    }

    #[test]
    fn a_reference_from_before_the_program_ran_is_refused() {
        let mut session = Session::new(Script::default(), types());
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
