//! Rejections of constructs the checker can read past, and the help for operators nothing
//! reaches.
//!
//! Each leniency has its own diagnostic code and is recorded with `Compiler::reject`: the compile
//! carries on, so one run reports every such construct, and `finish_program` fails with the first.

use super::operators::{binop_text, operand_arg};
use super::{
    CallArg, Compiler, Diagnostic, Operand, ProcId, Result, ScopeId, Span, Sym, TypeId, TypeKind,
    scope,
};
use crate::diagnostics::{Code, Data};
use crate::sema::ModuleId;
use crate::sema::ast;
use crate::sema::binary::Binary;
use crate::sema::diagnostics::MissingOperator;
use crate::source::{Applicability, Suggestion};

/// How a warning or error rewrites the expression: `{prefix}Alias.operator {text}({args})`
/// in place of `span`.
pub(in crate::sema) struct Rewrite {
    pub span: Span,
    pub prefix: String,
    pub args: String,
}

impl Compiler {
    /// The names of the namespaced imports (`Name :: #import "M"`) in reach of `scope`, with the
    /// modules they bind, innermost first.
    pub(in crate::sema) fn namespace_aliases(&mut self, scope: ScopeId) -> Vec<(Sym, ModuleId)> {
        let mut found = Vec::new();
        let mut current = Some(scope);

        while let Some(sid) = current {
            let s = self.scope(sid);
            let mut ids: Vec<(Sym, scope::EntityId)> = self
                .scope_all_names(sid)
                .iter()
                .flat_map(|(name, ids)| ids.iter().map(move |&id| (*name, id)))
                .collect();

            current = s.parent;
            ids.sort_by_key(|&(name, id)| (name.as_str(), id));

            for (name, id) in ids {
                if !matches!(self.entity(id).kind, scope::EntityKind::Import(_)) {
                    continue;
                }

                if let Ok(scope::Resolved::Module(m)) = self.resolve_entity(id)
                    && !found.iter().any(|&(n, _)| n == name)
                {
                    found.push((name, m));
                }
            }
        }

        found
    }

    pub(in crate::sema) fn module_name(&self, module: ModuleId) -> Option<String> {
        let name = &self.ns.modules[module.0 as usize].name;
        let mut chars = name.chars();
        let ident = chars.next().is_some_and(|c| c.is_alphabetic() || c == '_')
            && chars.all(|c| c.is_alphanumeric() || c == '_');

        ident.then(|| name.clone())
    }

    /// Warn when the program's entry point (`main`) returns a value.
    pub(in crate::sema) fn reject_main_returning_a_value(&mut self) {
        // Read the declaration as written: resolving the procedure here would check things in
        // an order that hides the errors of headers elsewhere in the program.
        let Some(module) = self.ns.main_module else {
            return;
        };
        let scope = self.ns.modules[module.0 as usize].scope;
        let entry = Sym::intern(self.options.entry_point());
        let Ok(ids) = self.lookup(scope, entry) else {
            return;
        };
        let mut found = None;

        for id in ids {
            if let scope::EntityKind::Decl {
                decl, ..
            } = &self.entity(id).kind
                && let Some(ast::ExprKind::Proc(lit)) = decl.value.get().map(|v| &v.kind)
            {
                found = Some(lit.header.clone());
                break;
            }
        }

        let Some(header) = found else {
            return;
        };
        let Some(first) = header.returns.first() else {
            return;
        };
        let span = first.span;
        let name = self.options.entry_point().clone();
        let d = Diagnostic::new(
            Code::MainReturnsValue,
            span,
            format!("`{name}` returns a value"),
        );
        let d = d
            .with_label("the entry point returns nothing")
            .with_help(format!(
                "remove the `->` and the return type of `{name}`; `exit(code)` ends the program with a status"
            ));

        self.reject(d);
    }

    /// The body of `lit` (in `module`), parsed now if its file's parse deferred it. A syntax
    /// error found then is this call's error; the constructs read leniently are reported as a
    /// whole file's are when it loads.
    pub(in crate::sema) fn proc_body<'l>(
        &mut self,
        module: ModuleId,
        lit: &'l ast::ProcLit,
    ) -> Result<Option<&'l ast::Block>> {
        let findings = lit.body_findings();

        if let Some(error) = findings.error {
            return Err(Box::new(error.clone()));
        }

        self.report_parsed_leniencies(module, findings.lenient);
        Ok(lit.body())
    }

    /// Parses the value of `decl` (declared in `scope`) now if its file's parse deferred it. A
    /// syntax error found then is this call's error; the constructs read leniently are reported
    /// as a whole file's are when it loads.
    pub(in crate::sema) fn parse_decl_value(
        &mut self,
        scope: ScopeId,
        decl: &ast::Decl,
    ) -> Result<()> {
        let findings = decl.value.findings();

        if let Some(error) = findings.error {
            return Err(Box::new(error.clone()));
        }

        let module = self.scope(scope).module;

        self.report_parsed_leniencies(module, findings.lenient);
        Ok(())
    }

    /// Report the constructs the parser read although `jaic` rejects them, found in `module`.
    pub(in crate::sema) fn report_parsed_leniencies(
        &mut self,
        module: ModuleId,
        lenient: &[ast::ParsedLeniency],
    ) {
        for found in lenient {
            let text = self.src.sources.snippet(found.span).to_string();
            // What the fix replaces: the construct, or more when its edit takes more.
            let mut at = found.span;
            let after = self
                .src
                .sources
                .try_get(found.span.file)
                .and_then(|f| f.text.get(found.span.end as usize..))
                .unwrap_or("");
            let (message, label, help, fix) = match found.kind {
                Code::PlaceDirective => {
                    // `#place name;` is `#overlay(name)`; any other target is the author's.
                    let target = place_target(after);
                    let fix = target.map(|(taken, name)| {
                        at.end += taken as u32;

                        (format!("#overlay({name})"), Applicability::MachineApplicable)
                    });

                    (
                        "`#place` is a deprecated directive".to_string(),
                        "overlays the member after it on the one it names",
                        Some(match target {
                            Some((_, name)) => format!("write `#overlay({name})`"),
                            None => "write `#overlay(member)` before the member that shares the space"
                                .to_string(),
                        }),
                        fix,
                    )
                }
                Code::ForeignLibrary => {
                    let portable = if text.contains("system") {
                        "#system_library"
                    } else {
                        "#library"
                    };

                    (
                        format!("`{text}` is deprecated"),
                        "declares the library to link",
                        Some(format!("write `{portable}`")),
                        Some((portable.to_string(), Applicability::MachineApplicable)),
                    )
                }
                Code::UnnamedLibrary => (
                    format!("`{text}` needs a name here"),
                    "a library is declared with a name",
                    Some(format!(
                        "bind it to a name: `lib :: {text},link_always \"name\";`"
                    )),
                    None,
                ),
                Code::FloatExponent => {
                    let portable = text.replacen(['e', 'E'], ".0e", 1);

                    (
                        format!("`{text}` has an exponent and no fraction"),
                        "a decimal float with an exponent needs a `.`",
                        Some(format!("write `{portable}`")),
                        Some((portable, Applicability::MachineApplicable)),
                    )
                }
                Code::StructAlign => (
                    "`#align` after a struct declaration aligns nothing".to_string(),
                    "a constant has no storage to align",
                    Some(
                        "write it before the body: `S :: struct #align N { .. }`".to_string(),
                    ),
                    None,
                ),
                Code::BareProcedureType => (
                    "a procedure type needs `#type` in a constant".to_string(),
                    "this names a procedure type",
                    Some(format!("write `#type {text}` for a procedure type")),
                    Some((format!("#type {text}"), Applicability::MachineApplicable)),
                ),
                Code::ForOverArrayLiteral => (
                    "`for` over an array literal needs its element type".to_string(),
                    "this literal names no element type",
                    Some("write the type before the literal: `for x: T.[..]`".to_string()),
                    None,
                ),
                Code::TargetFeatures => (
                    "`#target_features` is not a directive of a procedure header".to_string(),
                    "names CPU features for this procedure",
                    Some("remove it: there is no supported spelling".to_string()),
                    Some((String::new(), Applicability::MaybeIncorrect)),
                ),
                Code::PushContextStatement => {
                    // The statement's `;` goes inside the braces with it.
                    let semicolon = after.starts_with(';');
                    let braced = format!("{{ {text}{} }}", if semicolon { ";" } else { "" });

                    at.end += u32::from(semicolon);

                    (
                        "`push_context` takes a block".to_string(),
                        "this statement runs in the pushed context",
                        Some("put the statement in braces: `push_context c { statement; }`".to_string()),
                        Some((braced, Applicability::MachineApplicable)),
                    )
                }
                Code::MultiValueInCodeArgument => (
                    "a comma ends a `#code` block that is a call argument".to_string(),
                    "this list of values is split at the comma",
                    Some(
                        "give each value its own statement (`a := x; b := y;`), or bind the code to a name first: `c :: #code { .. }; f(c);`"
                            .to_string(),
                    ),
                    None,
                ),
                Code::ExistsOnExpression => (
                    "`#exists` takes a name or names joined by `.`".to_string(),
                    "this operand is an expression",
                    Some(
                        "ask about a name or a member chain (`#exists(S.member)`); there is no supported spelling for an expression"
                            .to_string(),
                    ),
                    None,
                ),
                Code::PrefixDereference => {
                    let pointer = text.trim_start_matches('<').trim_start();
                    let postfix = if is_postfix_chain(pointer) {
                        format!("{pointer}.*")
                    } else {
                        format!("({pointer}).*")
                    };

                    (
                        format!("`{text}` is deprecated"),
                        "reads the value the pointer points to",
                        Some(format!("write `{postfix}`")),
                        Some((postfix, Applicability::MachineApplicable)),
                    )
                }
                Code::DeprecatedBacktick => {
                    let (message, help, fix) = deprecated_backtick(&text);

                    (
                        message,
                        "reaches into the procedure that called the macro",
                        Some(help),
                        fix,
                    )
                }
                _ => continue,
            };
            let mut d = Diagnostic::new(found.kind, found.span, message);

            d = d.with_label(label);

            if let Some(help) = help {
                d = match fix {
                    Some((replacement, applicability)) => {
                        d.with_suggestion(Suggestion::replace(help, at, replacement, applicability))
                    }
                    None => d.with_help(help),
                };
            }

            // `#target_features` is an extension the standard library's own dispatch relies on:
            // the program's files are told it is not portable, the libraries are not. A library
            // file the program `#load`s is in the program's module and still the library's.
            if found.kind == Code::TargetFeatures {
                let file = self.insert_origin(found.span).file;

                if Some(module) == self.ns.main_module && !self.is_library_file(file) {
                    self.warn(d);
                }

                continue;
            }

            // A module the program imports may keep the older form; its author migrates it.
            if matches!(
                found.kind,
                Code::DeprecatedBacktick
                    | Code::ForeignLibrary
                    | Code::PrefixDereference
                    | Code::PlaceDirective
            ) {
                if Some(module) == self.ns.main_module {
                    self.warn(d);
                }

                continue;
            }

            self.reject(d);
        }
    }

    /// Where `span` stands in a real file: a span in text an `#insert` produced stands at the
    /// `#insert`.
    pub(in crate::sema) fn insert_origin(&self, mut span: Span) -> Span {
        while let Some(&site) = self.src.insert_sites.get(&span.file) {
            span = site;
        }

        span
    }

    /// Warn that `for` found the `for_expansion` of `ty` through the module of the type
    /// (`home`, the scope that declares it) because the import that names that module is a
    /// namespace (`HT :: #import "Hash_Table"`), which does not bring `for_expansion` into scope.
    pub(in crate::sema) fn reject_lenient_for_expansion(
        &mut self,
        scope: ScopeId,
        span: Span,
        ty: TypeId,
        home: ScopeId,
    ) {
        let home_module = self.scope(home).module;
        let full = self.ty.types.name(ty);
        let name = full
            .trim_start_matches('*')
            .split('(')
            .next()
            .unwrap_or(&full)
            .to_string();
        let d = Diagnostic::new(
            Code::NamespacedForExpansion,
            span,
            format!("`for_expansion` is not in scope here: using the one declared with `{name}`"),
        );
        let mut d = d.with_label("found through the type's module");
        let alias = self
            .namespace_aliases(scope)
            .into_iter()
            .find(|&(_, m)| m == home_module)
            .map(|(alias, _)| alias.as_str().to_string());

        if let Some(alias) = alias {
            d = d.with_help(format!("add `using {alias};` to this scope"));
        } else if let Some(module) = self.module_name(home_module) {
            d = d.with_help(format!(
                "import the module without a name (`#import \"{module}\";`) so its `for_expansion` is in scope"
            ));
        }

        self.reject(d);
    }

    /// A binary operator on a struct that no overload takes, with help to reach one.
    pub(in crate::sema) fn reject_missing_operator(
        &mut self,
        scope: ScopeId,
        node: Binary<'_>,
        lhs: &Operand,
        rhs: &Operand,
        span: Span,
    ) -> Result<()> {
        use crate::ast::BinOp;
        let is_struct = |s: &Self, t: TypeId| matches!(s.ty.types.kind(t), TypeKind::Struct(_));
        let has_struct = [lhs.ty(), rhs.ty()].into_iter().any(|t| is_struct(self, t));

        // An operand of unknown type (its declaration failed, and says why) has no overloads to miss.
        let unknown = [lhs.ty(), rhs.ty()]
            .into_iter()
            .any(|t| self.is_stand_in(t));

        if !has_struct || unknown {
            return Ok(());
        }

        if matches!(node.op, BinOp::Eq | BinOp::Ne)
            || matches!(lhs, Operand::Type(_) | Operand::Procs(_))
            || matches!(rhs, Operand::Type(_) | Operand::Procs(_))
        {
            return Ok(());
        }

        let text = binop_text(node.op);
        let d = Diagnostic::new(
            Code::CallNoOperator,
            span,
            format!(
                "no `operator {text}` for `{}` and `{}`",
                self.ty.types.name(lhs.ty()),
                self.ty.types.name(rhs.ty())
            ),
        );
        let rewrite = self.operator_rewrite(node, span, false, false);

        Err(Box::new(self.with_missing_operator_help(
            scope,
            d,
            text,
            &[lhs.ty(), rhs.ty()],
            &[lhs, rhs].map(|op| operand_arg(scope, span, op)),
            &[],
            Some(rewrite),
        )))
    }

    /// Whether an `operator <text>` of `scope` takes `args`, as written or, for a `#symmetric`
    /// one, exchanged. Nothing is emitted.
    fn takes_operands(&mut self, scope: ScopeId, text: &str, args: &[CallArg]) -> bool {
        let Ok(procs) = self.operator_candidates(scope, text) else {
            return false;
        };
        let Some(span) = args.first().map(|a| a.span) else {
            return false;
        };

        if self.any_accepts(&procs, args, span) {
            return true;
        }

        let symmetric: Vec<ProcId> = procs
            .into_iter()
            .filter(|&p| self.proc(p).lit.header.flags.symmetric())
            .collect();
        let swapped: Vec<CallArg> = args.iter().rev().cloned().collect();

        self.any_accepts(&symmetric, &swapped, span)
    }

    /// Help for `operator <text>` on `tys` that nothing reaches: a namespaced import that
    /// declares it (call it through the alias, or `using` the alias), else a module to import.
    #[expect(
        clippy::too_many_arguments,
        reason = "the parts of one failed operator use"
    )]
    pub(in crate::sema) fn with_missing_operator_help(
        &mut self,
        scope: ScopeId,
        mut d: Diagnostic,
        text: &str,
        tys: &[TypeId],
        args: &[CallArg],
        declared: &[ProcId],
        rewrite: Option<Rewrite>,
    ) -> Diagnostic {
        // The error of a type probe is dropped.
        if self.ed.type_probe {
            return d;
        }

        let mut aliases = Vec::new();
        // Modules whose overloads were already tried: importing or aliasing them again helps
        // nothing, the overloads turned the operands down.
        let tried: Vec<ModuleId> = declared
            .iter()
            .map(|&p| self.scope(self.proc(p).scope).module)
            .collect();

        for (alias, module) in self.namespace_aliases(scope) {
            let module_scope = self.ns.modules[module.0 as usize].scope;

            // An alias whose overloads take other types is no help either.
            if !tried.contains(&module) && self.takes_operands(module_scope, text, args) {
                aliases.push(alias.as_str().to_string());
            }
        }

        if let Some(alias) = aliases.first() {
            let using = format!("add `using {alias};`");

            d = match rewrite {
                Some(Rewrite {
                    span,
                    prefix,
                    args,
                }) => {
                    let call = format!("{prefix}{alias}.operator {text}({args})");

                    d.with_suggestion(
                        Suggestion::replace(
                            format!(
                                "`{alias}` declares `operator {text}`: call `{call}` or {using}"
                            ),
                            span,
                            call,
                            Applicability::MaybeIncorrect,
                        )
                        .with_action(format!("Call `{alias}.operator {text}`")),
                    )
                }
                None => d.with_help(format!(
                    "`{alias}` declares `operator {text}`: call `{alias}.operator {text}(..)` or {using}"
                )),
            };

            return d;
        }

        let missing = self.missing_operator(text, tys, &tried);
        let missing = self.diag.note_missing_operator(missing);

        d.with_data(Data::Operator(missing))
    }

    /// `d` with the modules to import for `missing`, looked for in the standard library, which is
    /// why only an error that is shown gets them.
    pub(in crate::sema) fn with_operator_imports(
        &self,
        mut d: Diagnostic,
        missing: &MissingOperator,
    ) -> Diagnostic {
        let text = missing.text.as_str();
        let imports: Vec<_> = self
            .imports_declaring_operator(missing)
            .into_iter()
            .filter(|i| !missing.tried.contains(&i.module))
            .collect();

        for (i, import) in imports.iter().enumerate() {
            let title = format!(
                "`operator {text}` is declared in the `{}` module: add `{}` to this file",
                import.module,
                import.statement()
            );
            let suggestion = Suggestion::import(title, import.clone())
                .with_action(format!("Add `{}`", import.statement()));

            d = d.with_suggestion(if i == 0 {
                suggestion
            } else {
                suggestion.unlisted()
            });
        }

        if imports.is_empty() && matches!(text, "==" | "!=") {
            d = d.with_help("compare its members, or declare `operator ==` for the struct");
        }

        d
    }
}

/// The message, help and fix for a deprecated backtick form, from the source `text` of the
/// backtick and the word after it. Only `` `return `` has a fix that needs no other edit.
/// Whether `text` is a name with only postfix operators after it (`s.n`, `f(a, b)`, `xs[i]`),
/// which `.*` can follow without parentheses.
fn is_postfix_chain(text: &str) -> bool {
    let mut depth = 0usize;

    text.chars().all(|c| match c {
        '(' | '[' => {
            depth += 1;
            true
        }
        ')' | ']' => {
            depth = depth.saturating_sub(1);
            true
        }
        _ if depth > 0 => true,
        c => c.is_alphanumeric() || c == '_' || c == '.',
    }) && text.starts_with(|c: char| c.is_alphabetic() || c == '_' || c == '(')
}

fn deprecated_backtick(text: &str) -> (String, String, Option<(String, Applicability)>) {
    let word = text.trim_start_matches('`').trim_start();
    let migrate = "`jacket migrate` rewrites it";
    let parameter = "with a parameter `caller := #scope_caller` on the macro";

    if word.starts_with("return") {
        (
            "`` `return `` is deprecated".to_string(),
            format!("write `return,invoker`; {migrate}"),
            Some((
                "return,invoker".to_string(),
                Applicability::MachineApplicable,
            )),
        )
    } else if word.starts_with("defer") {
        (
            "`` `defer `` is deprecated".to_string(),
            format!("write `defer,scope(caller)`, {parameter}; {migrate}"),
            None,
        )
    } else if word.starts_with("push_context") {
        (
            "`` `push_context,defer_pop `` is deprecated".to_string(),
            format!("write `push_context,defer_pop(caller)`, {parameter}; {migrate}"),
            None,
        )
    } else {
        (
            format!("`` `{word} `` is deprecated"),
            format!("write `caller.{word}`, {parameter}; {migrate}"),
            None,
        )
    }
}

/// The name `#place` takes in `rest`, the text after the directive (` a;`), and how many bytes
/// that takes up to and including the `;`.
fn place_target(rest: &str) -> Option<(usize, &str)> {
    let trimmed = rest.trim_start_matches([' ', '\t']);
    let name_len = trimmed
        .find(|c: char| !(c.is_alphanumeric() || c == '_'))
        .unwrap_or(trimmed.len());

    if name_len == 0 || trimmed.starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }

    let after_name = trimmed[name_len..].trim_start_matches([' ', '\t']);

    after_name
        .starts_with(';')
        .then(|| (rest.len() - after_name.len() + 1, &trimmed[..name_len]))
}
