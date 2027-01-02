//! The conditions, hit counts and log messages of breakpoints. They are in the language's own
//! expressions, which `lldb` cannot read, so it is given plain breakpoints and the rules are
//! checked here at each hit.
use jaic::debugger::HitCondition;
use jaic::fxhash::HashMap;
use serde_json::{Value, json};

/// What decides whether a hit of one breakpoint stops.
pub(super) struct Rule {
    pub condition: Option<String>,
    pub hit_count: Option<HitCondition>,
    pub log_message: Option<String>,
    /// The hits whose condition held.
    pub hits: u64,
}

impl Rule {
    /// Takes the rule out of the breakpoint `asked`, which is left plain. `None` when it has
    /// none; the error says why a rule cannot be followed.
    fn take(asked: &mut Value) -> Result<Option<Self>, String> {
        let Some(asked) = asked.as_object_mut() else {
            return Ok(None);
        };
        let mut text = |name: &str| {
            asked
                .remove(name)?
                .as_str()
                .filter(|t| !t.trim().is_empty())
                .map(str::to_string)
        };
        let condition = text("condition");
        let hit_count = text("hitCondition")
            .map(|t| HitCondition::parse(&t))
            .transpose()?;
        let log_message = text("logMessage");
        let ruled = condition.is_some() || hit_count.is_some() || log_message.is_some();

        Ok(ruled.then_some(Self {
            condition,
            hit_count,
            log_message,
            hits: 0,
        }))
    }
}

/// The rules of the breakpoints `lldb` has, by its identifiers.
#[derive(Default)]
pub(super) struct Rules {
    /// The identifiers of each set: one request replaces the set of one source, or of the
    /// functions.
    sets: HashMap<String, Vec<i64>>,
    rules: HashMap<i64, Rule>,
}

/// A breakpoint of one request, as it was asked for.
enum Asked {
    /// `lldb` is given it, and its rule, if any, is checked here.
    Set(Option<Rule>),
    /// `lldb` is not given it: the answer for the editor.
    Refused(Value),
}

/// The breakpoints of one request, in their order.
pub(super) struct Taken {
    set: String,
    asked: Vec<Asked>,
}

impl Rules {
    /// Takes the rules out of the request `command`, which sets breakpoints, and the breakpoints
    /// whose rules cannot be followed with them.
    pub(super) fn take(command: &str, arguments: &mut Value) -> Taken {
        let source = &arguments["source"];
        let set = format!("{command} {} {}", source["path"], source["sourceReference"]);
        let mut asked = Vec::new();

        if let Some(breakpoints) = arguments["breakpoints"].as_array_mut() {
            breakpoints.retain_mut(|breakpoint| match Rule::take(breakpoint) {
                Ok(rule) => {
                    asked.push(Asked::Set(rule));
                    true
                }
                Err(message) => {
                    let mut refused = json!({"verified": false, "message": message});

                    if let Some(line) = breakpoint.get("line") {
                        refused["line"] = line.clone();
                    }

                    asked.push(Asked::Refused(refused));
                    false
                }
            });
        }

        Taken {
            set,
            asked,
        }
    }

    /// Puts the rules of `taken` on the breakpoints `lldb` made for them, as its response lists
    /// them, and adds the refused ones to that list.
    pub(super) fn install(&mut self, taken: Taken, response: &mut Value) {
        for id in self.sets.remove(&taken.set).into_iter().flatten() {
            self.rules.remove(&id);
        }

        let mut ids = Vec::new();
        let mut made = match response["breakpoints"].take() {
            Value::Array(made) => made.into_iter(),
            _ => Vec::new().into_iter(),
        };
        let mut listed = Vec::with_capacity(taken.asked.len());

        for asked in taken.asked {
            match asked {
                Asked::Refused(refused) => listed.push(refused),
                Asked::Set(rule) => {
                    let Some(breakpoint) = made.next() else {
                        continue;
                    };

                    if let (Some(id), Some(rule)) = (breakpoint["id"].as_i64(), rule) {
                        ids.push(id);
                        self.rules.insert(id, rule);
                    }

                    listed.push(breakpoint);
                }
            }
        }

        response["breakpoints"] = listed.into();
        self.sets.insert(taken.set, ids);
    }

    pub(super) fn has(&self, id: i64) -> bool {
        self.rules.contains_key(&id)
    }

    pub(super) fn get_mut(&mut self, id: i64) -> Option<&mut Rule> {
        self.rules.get_mut(&id)
    }
}
