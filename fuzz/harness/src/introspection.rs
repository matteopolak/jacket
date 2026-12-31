//! Differential introspection fuzzer & `contract-records.jai` field-coverage audit.
//!
//! Generates valid Jai programs from fuzzer bytes exercising:
//! - Overloads (same arity, distinct types; named/default arguments; varargs; struct-namespaced)
//! - Polymorphic call chains (`$T` and baked `$N`), polymorphic local variables, polymorphic structs
//! - `#modify`, `#expand` macros expanding overloads with distinct types, inline `#insert`, lambdas
//! - Parameter `using`, `#deprecated`, `#align`, control flow (`if`/`ifx`/`while`/`for`/`case`/`defer`)
//! - Leading & trailing `@notes` on procedures, structs, enums, and struct fields
//! - `code_of(proc)` and `type_info(Struct)` cross-view checks
//!
//! Universal invariants checked on every generated program:
//! 1. **What runs against `Message_Typechecked`**: `resolved_procedure_expression` (overloads,
//!    member calls, polymorphic callees, macro expansions), `constants_block` (`$N` bindings),
//!    `Code_Declaration.type` (polymorphic locals), `arguments_sorted` (named/default/varargs),
//!    `Code_Ident.resolved_declaration` (local struct fields), `modify_directives`,
//!    `parameter_usings`, `deprecation_string`, and `Code_Struct`/`Code_Enum` `notes`.
//! 2. **Cross-view consistency**: `compiler_get_nodes(code_of(f))` vs. `Message_Typechecked`,
//!    and `type_info(S)` (struct & member notes) vs. `Code_Struct`.
//! 3. **Order & scramble invariance**: reversing call order in `main` must produce identical
//!    canonicalized per-instance procedure graphs.
//! 4. **Contract schema coverage**: parses `stdlib/Compiler/contract-records.jai` and reports
//!    every declared `Code_*` field never populated by `code_export`.
//!
//! Running locally:
//!   cd fuzz && ../tools/dev/cargo-slot test -p jai-fuzz-harness --test introspection_audit -- --nocapture
//! Running with libFuzzer:
//!   cd fuzz && cargo +nightly fuzz run introspection

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;
use std::sync::Arc;

use arbitrary::{Result as ArbResult, Unstructured};
use jaic::build::{BuildEnv, Workspaces};
use jaic::interp::{SandboxHost, SharedHost};
use jaic::records::{FieldRef, Item, RecordTag, Records};
use jaic::sema::{Compiler, NativeFs, Options, ProgramSource};
use jaic::shared::Shared;

/// A single invariant violation found for a generated program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Violation {
    pub category: &'static str,
    pub detail: String,
}

/// Summary of `stdlib/Compiler/contract-records.jai` field coverage across a set of programs.
#[derive(Debug, Clone)]
pub struct ContractAudit {
    /// Every `Code_*` struct and its declared fields (excluding `base` / `using`).
    pub declared: BTreeMap<String, BTreeSet<String>>,
    /// Every `(Code_*, field)` populated with a non-zero/non-empty value.
    pub populated: BTreeMap<String, BTreeSet<String>>,
}

impl ContractAudit {
    pub fn unpopulated(&self) -> BTreeMap<String, Vec<String>> {
        let mut out = BTreeMap::new();
        for (struct_name, fields) in &self.declared {
            let seen = self.populated.get(struct_name);
            let missing: Vec<String> = fields
                .iter()
                .filter(|f| !seen.is_some_and(|s| s.contains(*f)))
                .cloned()
                .collect();
            if !missing.is_empty() {
                out.insert(struct_name.clone(), missing);
            }
        }
        out
    }
}

/// Primitive types used by the generator, with their Jai syntax, sample literal, and
/// `Type_Info_Tag` discriminant (`INTEGER=0, FLOAT=1, BOOL=2, STRING=3`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Prim {
    Int,
    Float,
    Bool,
    Str,
}

impl Prim {
    const ALL: [Prim; 4] = [Prim::Int, Prim::Float, Prim::Bool, Prim::Str];

    fn jai_type(self) -> &'static str {
        match self {
            Prim::Int => "int",
            Prim::Float => "float",
            Prim::Bool => "bool",
            Prim::Str => "string",
        }
    }

    fn tag(self) -> i64 {
        match self {
            Prim::Int => 0,
            Prim::Float => 1,
            Prim::Bool => 2,
            Prim::Str => 3,
        }
    }

    fn literal(self, salt: u8) -> String {
        match self {
            Prim::Int => format!("{}", (salt % 17) as i64 + 1),
            Prim::Float => format!("{}.5", (salt % 9) + 1),
            Prim::Bool => if salt % 2 == 0 { "true" } else { "false" }.into(),
            Prim::Str => format!("\"s{}\"", salt % 11),
        }
    }
}

#[derive(Debug, Clone)]
struct ProgramSpec {
    /// Distinct primitive types in the `ov` overload set (2..=4).
    ov_types: Vec<Prim>,
    /// Sequence of calls to `ov(...)` in `main` (indices into `ov_types`).
    ov_calls: Vec<usize>,
    /// Distinct primitive types passed to `outer_t` -> `inner_t` (2..=4).
    poly_types: Vec<Prim>,
    /// Distinct integer constants passed to `size_n` and `wrap_n` (2..=3).
    baked_ns: Vec<i64>,
    /// Feature toggles driven by fuzzer bytes so libFuzzer can minimize failing cases.
    include_ns_overload: bool,
    include_defaults_and_named: bool,
    include_varargs: bool,
    include_poly_struct: bool,
    include_modify: bool,
    include_macro_calls: bool,
    include_insert_and_control_flow: bool,
    include_using_and_deprecated: bool,
    include_local_member: bool,
    include_lambda: bool,
    trailing_struct_note: bool,
    trailing_enum_note: bool,
    salt: u8,
}

impl ProgramSpec {
    fn from_bytes(data: &[u8]) -> Self {
        let mut u = Unstructured::new(data);
        Self::generate(&mut u).unwrap_or_else(|_| Self::default_full())
    }

    fn default_full() -> Self {
        Self {
            ov_types: vec![Prim::Int, Prim::Float, Prim::Str],
            ov_calls: vec![0, 1, 2],
            poly_types: vec![Prim::Int, Prim::Float, Prim::Str],
            baked_ns: vec![1, 3],
            include_ns_overload: true,
            include_defaults_and_named: true,
            include_varargs: true,
            include_poly_struct: true,
            include_modify: true,
            include_macro_calls: true,
            include_insert_and_control_flow: true,
            include_using_and_deprecated: true,
            include_local_member: true,
            include_lambda: true,
            trailing_struct_note: true,
            trailing_enum_note: true,
            salt: 0,
        }
    }

    fn generate(u: &mut Unstructured<'_>) -> ArbResult<Self> {
        let salt: u8 = u.arbitrary()?;
        let mut pool = Prim::ALL.to_vec();
        let ov_count = u.int_in_range(2..=4)?;
        let mut ov_types = Vec::with_capacity(ov_count);
        for _ in 0..ov_count {
            let idx = u.int_in_range(0..=pool.len() - 1)?;
            ov_types.push(pool.swap_remove(idx));
        }
        let mut ov_calls: Vec<usize> = (0..ov_count).collect();
        for i in (1..ov_calls.len()).rev() {
            let j = u.int_in_range(0..=i)?;
            ov_calls.swap(i, j);
        }

        let mut poly_pool = Prim::ALL.to_vec();
        let poly_count = u.int_in_range(2..=4)?;
        let mut poly_types = Vec::with_capacity(poly_count);
        for _ in 0..poly_count {
            let idx = u.int_in_range(0..=poly_pool.len() - 1)?;
            poly_types.push(poly_pool.swap_remove(idx));
        }

        let n_count = u.int_in_range(2..=3)?;
        let mut baked_ns = Vec::with_capacity(n_count);
        let base = u.int_in_range(1..=20)? as i64;
        for k in 0..n_count {
            baked_ns.push(base + (k as i64) * 3);
        }

        Ok(Self {
            ov_types,
            ov_calls,
            poly_types,
            baked_ns,
            include_ns_overload: u.arbitrary()?,
            include_defaults_and_named: u.arbitrary()?,
            include_varargs: u.arbitrary()?,
            include_poly_struct: u.arbitrary()?,
            include_modify: u.arbitrary()?,
            include_macro_calls: u.arbitrary()?,
            include_insert_and_control_flow: u.arbitrary()?,
            include_using_and_deprecated: u.arbitrary()?,
            include_local_member: u.arbitrary()?,
            include_lambda: u.arbitrary()?,
            trailing_struct_note: u.arbitrary()?,
            trailing_enum_note: u.arbitrary()?,
            salt,
        })
    }

    /// Renders the Jai program. When `reversed` is true, reverses call orders in `main`
    /// to test order-invariance of polymorphic and overload exports.
    fn render(&self, reversed: bool) -> String {
        let mut s = String::new();

        // Struct with leading or trailing note + field note
        if self.trailing_struct_note {
            writeln!(
                s,
                "S_noted :: struct {{\n    x: int; @field_note\n    y: float = 1.5;\n}} @s_note\n"
            )
            .unwrap();
        } else {
            writeln!(
                s,
                "S_noted :: struct @s_note {{\n    x: int; @field_note\n    y: float = 1.5;\n}}\n"
            )
            .unwrap();
        }

        // Enum with leading or trailing note
        if self.trailing_enum_note {
            writeln!(
                s,
                "E_noted :: enum {{\n    A :: 0;\n    B :: 1;\n}} @e_note\n"
            )
            .unwrap();
        } else {
            writeln!(
                s,
                "E_noted :: enum @e_note {{\n    A :: 0;\n    B :: 1;\n}}\n"
            )
            .unwrap();
        }

        // Polymorphic struct with `$T` and `$N`
        if self.include_poly_struct {
            writeln!(
                s,
                "Box :: struct (T: Type, N: int) {{\n    items: [N] T;\n}}\n"
            )
            .unwrap();
        }

        // Target procedure for `code_of` vs `Message_Typechecked`
        writeln!(
            s,
            "target_p :: (a: int) -> int {{ return a + 1; }} @p_note\n"
        )
        .unwrap();

        // Overload family (same arity, distinct types)
        for &ty in &self.ov_types {
            writeln!(s, "ov :: (a: {}) {{ _ := a; }}", ty.jai_type()).unwrap();
        }
        writeln!(s).unwrap();

        // Struct-namespaced overloads (`NS.f(...)`)
        if self.include_ns_overload {
            writeln!(s, "NS :: struct {{").unwrap();
            writeln!(s, "    f :: (a: int) {{ _ := a; }}").unwrap();
            writeln!(s, "    f :: (a: string) {{ _ := a; }}").unwrap();
            writeln!(s, "}}\n").unwrap();
        }

        // Default & named arguments
        if self.include_defaults_and_named {
            writeln!(
                s,
                "ov_def :: (a: int, b: int = 10, c: string = \"hi\") {{ _ := a; _ := b; _ := c; }}\n"
            )
            .unwrap();
        }

        // Varargs
        if self.include_varargs {
            writeln!(
                s,
                "ov_var :: (head: int, rest: ..int) {{ _ := head; _ := rest.count; }}\n"
            )
            .unwrap();
        }

        // Polymorphic type chain + polymorphic local decl
        writeln!(s, "inner_t :: (x: $T) {{ _ := x; }}").unwrap();
        writeln!(
            s,
            "outer_t :: (x: $T) {{\n    local_y := x;\n    inner_t(local_y);\n}}\n"
        )
        .unwrap();

        // Polymorphic baked `$N` chain
        writeln!(s, "size_n :: ($N: int) {{ _ := N; }}").unwrap();
        writeln!(s, "wrap_n :: ($N: int) {{ size_n(N); }}\n").unwrap();

        // `#modify` polymorphic procedure
        if self.include_modify {
            writeln!(
                s,
                "mod_p :: (x: $T) -> T #modify {{ return true; }} {{ return x; }}\n"
            )
            .unwrap();
        }

        // Parameter `using` & `#deprecated`
        if self.include_using_and_deprecated {
            writeln!(s, "use_p :: (using s: S_noted) -> int {{ return x; }}").unwrap();
            writeln!(s, "dep_p :: () #deprecated \"old\" {{}}\n").unwrap();
        }

        // Macro calling overloaded `ov`
        if self.include_macro_calls {
            writeln!(s, "mac_ov :: (v: $T) #expand {{ ov(v); }}\n").unwrap();
        }

        // `#insert`, control flow, casts, defer, literals, `#align`
        if self.include_insert_and_control_flow {
            writeln!(
                s,
                r#"cf_p :: (n: int) -> int {{
    #insert "ins_x := 42;";
    aligned: int #align 16 = ins_x;
    acc := cast(int) aligned;
    defer acc += 0;
    arr := int.[1, 2, 3];
    for arr acc += it;
    k := 0;
    while k < 2 {{ k += 1; }}
    if n == {{
        case 0; acc += 1;
        case; acc += ifx n > 0 then 2 else 3;
    }}
    p: *int = null;
    _ := p;
    return acc;
}}
"#
            )
            .unwrap();
        }

        // Main calling everything
        writeln!(s, "main :: () {{").unwrap();
        writeln!(s, "    _ := target_p(1);").unwrap();

        let mut ov_seq = self.ov_calls.clone();
        if reversed {
            ov_seq.reverse();
        }
        for &idx in &ov_seq {
            let ty = self.ov_types[idx];
            writeln!(s, "    ov({});", ty.literal(self.salt)).unwrap();
        }

        if self.include_ns_overload {
            if reversed {
                writeln!(s, "    NS.f(\"ns\");").unwrap();
                writeln!(s, "    NS.f(7);").unwrap();
            } else {
                writeln!(s, "    NS.f(7);").unwrap();
                writeln!(s, "    NS.f(\"ns\");").unwrap();
            }
        }

        if self.include_defaults_and_named {
            writeln!(s, "    ov_def(c = \"named\", a = 1);").unwrap();
        }

        if self.include_varargs {
            writeln!(s, "    ov_var(1, 2, 3);").unwrap();
        }

        let mut poly_seq = self.poly_types.clone();
        if reversed {
            poly_seq.reverse();
        }
        for ty in &poly_seq {
            writeln!(s, "    outer_t({});", ty.literal(self.salt)).unwrap();
        }

        let mut n_seq = self.baked_ns.clone();
        if reversed {
            n_seq.reverse();
        }
        for &n in &n_seq {
            writeln!(s, "    size_n({n});").unwrap();
        }
        for &n in &n_seq {
            writeln!(s, "    wrap_n({n});").unwrap();
        }

        if self.include_poly_struct {
            writeln!(s, "    b1: Box(int, 2);\n    b2: Box(float, 4);\n    _ := b1;\n    _ := b2;")
                .unwrap();
        }

        if self.include_modify {
            writeln!(s, "    _ := mod_p(9);").unwrap();
        }

        if self.include_using_and_deprecated {
            writeln!(s, "    _ := use_p(S_noted.{{ x = 5 }});").unwrap();
            writeln!(s, "    dep_p();").unwrap();
        }

        if self.include_macro_calls && self.ov_types.len() >= 2 {
            let (a, b) = if reversed {
                (self.ov_types[1], self.ov_types[0])
            } else {
                (self.ov_types[0], self.ov_types[1])
            };
            writeln!(s, "    mac_ov({});", a.literal(self.salt)).unwrap();
            writeln!(s, "    mac_ov({});", b.literal(self.salt)).unwrap();
        }

        if self.include_insert_and_control_flow {
            writeln!(s, "    _ := cf_p(1);").unwrap();
        }

        if self.include_lambda {
            writeln!(s, "    cb := (a: int) -> int {{ return a * 2; }};\n    _ := cb(3);")
                .unwrap();
        }

        if self.include_local_member {
            writeln!(s, "    s: S_noted;\n    _ := s.x;").unwrap();
        }

        writeln!(s, "}}").unwrap();
        s
    }

    /// Renders a companion `#run` cross-view check using real `stdlib/Compiler`
    /// (`compiler_get_nodes(code_of(target_p))` and `type_info(S_noted)`).
    fn render_cross_view(&self) -> String {
        let mut s = String::from("#import \"Compiler\";\n\n");
        s.push_str(&self.render(false));
        s.push_str(
            r#"
#run {
    header := cast(*Code_Procedure_Header) compiler_get_nodes(code_of(target_p));
    if header.name != "target_p" {
        compiler_report("code_of_name_mismatch");
    }
    if header.notes.count != 1 || header.notes[0].text != "p_note" {
        compiler_report("code_of_notes_mismatch");
    }
    ti :: type_info(S_noted);
    sti :: cast(*Type_Info_Struct) ti;
    if sti.notes.count != 1 || sti.notes[0] != "s_note" {
        compiler_report("type_info_struct_notes_mismatch");
    }
    if sti.members.count < 1 || sti.members[0].notes.count != 1 || sti.members[0].notes[0] != "field_note" {
        compiler_report("type_info_field_notes_mismatch");
    }
}
"#,
        );
        s
    }
}

fn refs(records: &Records, id: i64, field: &str) -> Vec<i64> {
    match records.field(id, field) {
        Some(FieldRef::List(list)) => list
            .iter()
            .filter_map(|item| match item {
                Item::Ref(id) => Some(id),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

fn opt_ref(records: &Records, id: i64, field: &str) -> i64 {
    match records.field(id, field) {
        Some(FieldRef::Ref(r)) => r,
        _ => 0,
    }
}

fn field_str<'a>(records: &'a Records, id: i64, field: &str) -> Option<&'a str> {
    match records.field(id, field) {
        Some(FieldRef::Str(bytes)) => std::str::from_utf8(bytes).ok(),
        _ => None,
    }
}

fn field_int(records: &Records, id: i64, field: &str) -> Option<i64> {
    match records.field(id, field) {
        Some(FieldRef::Int(v)) => Some(v),
        _ => None,
    }
}

fn compile_and_export(source: &str) -> Result<(Records, Vec<i64>), String> {
    let stdlib = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../stdlib");
    let mut options = Options::host();
    options.runtime_support = false;
    options.keep_expression_types = true;
    options.import_paths = vec![stdlib.clone()];
    options.set_stdlib(&NativeFs, &stdlib);
    let mut compiler = Compiler::new(options, Arc::new(NativeFs));
    compiler
        .compile_sources(&[ProgramSource::String(source.to_string())])
        .map_err(|e| format!("compile failed: {}", e.message))?;
    let mut records = Records::default();
    let mut messages = Vec::new();
    for _ in 0..32 {
        let Some(msg) = compiler.export_typechecked(&mut records) else {
            break;
        };
        messages.push(msg);
    }
    Ok((records, messages))
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct CanonicalBody {
    name: String,
    arg_tags: Vec<i64>,
    constant_ns: Vec<i64>,
    callee_summary: Vec<(String, Vec<i64>, Vec<i64>)>,
    local_y_tag: Option<i64>,
}

fn extract_constant_ns(records: &Records, header: i64) -> Vec<i64> {
    let block = opt_ref(records, header, "constants_block");
    if block == 0 {
        return Vec::new();
    }
    let mut out = Vec::new();
    for member in refs(records, block, "members") {
        if field_str(records, member, "name") == Some("N") {
            let expr = opt_ref(records, member, "expression");
            if let Some(v) = field_int(records, expr, "_s64") {
                out.push(v);
            }
        }
    }
    out
}

fn header_arg_tags(records: &Records, header: i64) -> Vec<i64> {
    refs(records, header, "arguments")
        .into_iter()
        .filter_map(|arg| {
            let ty = opt_ref(records, arg, "type");
            (ty != 0).then(|| field_int(records, ty, "type")).flatten()
        })
        .collect()
}

fn collect_canonical_bodies(records: &Records, messages: &[i64]) -> BTreeSet<CanonicalBody> {
    let mut set = BTreeSet::new();
    for &msg in messages {
        for tc in refs(records, msg, "procedure_bodies") {
            let body = opt_ref(records, tc, "expression");
            let header = opt_ref(records, body, "header");
            let name = field_str(records, header, "name").unwrap_or("").to_string();
            if name == "main" {
                continue;
            }
            let arg_tags = header_arg_tags(records, header);
            let constant_ns = extract_constant_ns(records, header);
            let mut callee_summary = Vec::new();
            let mut local_y_tag = None;
            for node in refs(records, tc, "subexpressions") {
                match field_int(records, node, "kind") {
                    Some(7) => {
                        let resolved = opt_ref(records, node, "resolved_procedure_expression");
                        if resolved != 0 {
                            let cname = field_str(records, resolved, "name")
                                .unwrap_or("")
                                .to_string();
                            callee_summary.push((
                                cname,
                                header_arg_tags(records, resolved),
                                extract_constant_ns(records, resolved),
                            ));
                        }
                    }
                    Some(25) => {
                        if field_str(records, node, "name") == Some("local_y") {
                            let ty = opt_ref(records, node, "type");
                            local_y_tag = field_int(records, ty, "type");
                        }
                    }
                    _ => {}
                }
            }
            callee_summary.sort();
            set.insert(CanonicalBody {
                name,
                arg_tags,
                constant_ns,
                callee_summary,
                local_y_tag,
            });
        }
    }
    set
}

fn check_typechecked_invariants(
    spec: &ProgramSpec,
    records: &Records,
    messages: &[i64],
    violations: &mut Vec<Violation>,
) {
    let mut main_ov_tags = Vec::new();
    let mut main_ns_tags = Vec::new();
    let mut main_size_ns = Vec::new();
    let mut macro_ov_tags = Vec::new();
    let mut outer_inner_pairs = Vec::new();
    let mut outer_local_pairs = Vec::new();
    let mut wrap_size_pairs = Vec::new();
    let mut saw_local_member_resolved = false;
    let mut saw_s_noted_note = false;
    let mut saw_e_noted_note = false;
    let mut saw_def_sorted_ok = false;
    let mut saw_varargs_sorted_ok = false;
    let mut saw_modify_directive = false;
    let mut saw_param_using = false;
    let mut saw_deprecation = false;

    for &msg in messages {
        // Check Code_Struct.notes
        for tc in refs(records, msg, "structs") {
            let st = opt_ref(records, tc, "expression");
            let defined = opt_ref(records, st, "defined_type");
            if field_str(records, defined, "name") == Some("S_noted") {
                for note in refs(records, st, "notes") {
                    if field_str(records, note, "text") == Some("s_note") {
                        saw_s_noted_note = true;
                    }
                }
            }
        }
        // Check Code_Enum.notes
        for tc in refs(records, msg, "declarations") {
            let decl = opt_ref(records, tc, "expression");
            if field_str(records, decl, "name") == Some("E_noted") {
                let expr = opt_ref(records, decl, "expression");
                for note in refs(records, expr, "notes") {
                    if field_str(records, note, "text") == Some("e_note") {
                        saw_e_noted_note = true;
                    }
                }
            }
        }
        // Check procedure headers for `#modify`, `using`, `#deprecated`
        for tc in refs(records, msg, "procedure_headers") {
            let header = opt_ref(records, tc, "expression");
            match field_str(records, header, "name") {
                Some("mod_p") => {
                    if !refs(records, header, "modify_directives").is_empty() {
                        saw_modify_directive = true;
                    }
                }
                Some("use_p") => {
                    if !refs(records, header, "parameter_usings").is_empty() {
                        saw_param_using = true;
                    }
                }
                Some("dep_p") => {
                    if field_str(records, header, "deprecation_string") == Some("old") {
                        saw_deprecation = true;
                    }
                }
                _ => {}
            }
        }

        for tc in refs(records, msg, "procedure_bodies") {
            let body = opt_ref(records, tc, "expression");
            let header = opt_ref(records, body, "header");
            let name = field_str(records, header, "name").unwrap_or("");
            let sub = refs(records, tc, "subexpressions");

            match name {
                "main" => {
                    for &node in &sub {
                        if field_int(records, node, "kind") == Some(7) {
                            let callee = opt_ref(records, node, "procedure_expression");
                            let resolved = opt_ref(records, node, "resolved_procedure_expression");
                            let callee_name = field_str(records, callee, "name");
                            match callee_name {
                                Some("ov") => {
                                    if resolved == 0 {
                                        violations.push(Violation {
                                            category: "overload_unresolved",
                                            detail: "ov(...) has null resolved_procedure_expression"
                                                .into(),
                                        });
                                    } else if let Some(&tag) =
                                        header_arg_tags(records, resolved).first()
                                    {
                                        main_ov_tags.push(tag);
                                    }
                                }
                                Some("size_n") => {
                                    if resolved != 0 {
                                        main_size_ns.extend(extract_constant_ns(records, resolved));
                                    }
                                }
                                Some("ov_def") => {
                                    // `ov_def(c = "named", a = 1)` -> sorted: [1, 10 (default), "named"]
                                    let sorted = refs(records, node, "arguments_sorted");
                                    if sorted.len() == 3
                                        && field_int(records, sorted[0], "_s64") == Some(1)
                                        && field_int(records, sorted[1], "_s64") == Some(10)
                                        && field_str(records, sorted[2], "_string") == Some("named")
                                    {
                                        saw_def_sorted_ok = true;
                                    }
                                }
                                Some("ov_var") => {
                                    // `ov_var(1, 2, 3)` -> sorted[1] is Code_Make_Varargs (kind=22)
                                    let sorted = refs(records, node, "arguments_sorted");
                                    if sorted.len() == 2
                                        && field_int(records, sorted[1], "kind") == Some(22)
                                        && refs(records, sorted[1], "expressions").len() == 2
                                    {
                                        saw_varargs_sorted_ok = true;
                                    }
                                }
                                Some("mac_ov") => {
                                    let block = opt_ref(records, node, "macro_expansion_block");
                                    for stmt in refs(records, block, "statements") {
                                        if field_int(records, stmt, "kind") == Some(7) {
                                            let inner_res = opt_ref(
                                                records,
                                                stmt,
                                                "resolved_procedure_expression",
                                            );
                                            if let Some(&tag) =
                                                header_arg_tags(records, inner_res).first()
                                            {
                                                macro_ov_tags.push(tag);
                                            }
                                        }
                                    }
                                }
                                _ if field_int(records, callee, "kind") == Some(5)
                                    && field_int(records, callee, "operator_type")
                                        == Some(b'.' as i64) =>
                                {
                                    let rhs = opt_ref(records, callee, "right");
                                    if field_str(records, rhs, "name") == Some("f") {
                                        if resolved == 0 {
                                            violations.push(Violation {
                                                category: "member_call_unresolved",
                                                detail: "NS.f(...) has null resolved_procedure_expression"
                                                    .into(),
                                            });
                                        } else if let Some(&tag) =
                                            header_arg_tags(records, resolved).first()
                                        {
                                            main_ns_tags.push(tag);
                                        }
                                    }
                                }
                                _ => {}
                            }
                        } else if spec.include_local_member
                            && field_int(records, node, "kind") == Some(5)
                            && field_int(records, node, "operator_type") == Some(b'.' as i64)
                        {
                            let lhs = opt_ref(records, node, "left");
                            let rhs = opt_ref(records, node, "right");
                            if field_str(records, lhs, "name") == Some("s")
                                && field_str(records, rhs, "name") == Some("x")
                                && opt_ref(records, rhs, "resolved_declaration") != 0
                            {
                                saw_local_member_resolved = true;
                            }
                        }
                    }
                }
                "outer_t" => {
                    let outer_tag = header_arg_tags(records, header).first().copied();
                    if let Some(ot) = outer_tag {
                        for &node in &sub {
                            if field_int(records, node, "kind") == Some(7) {
                                let resolved =
                                    opt_ref(records, node, "resolved_procedure_expression");
                                if field_str(records, resolved, "name") == Some("inner_t")
                                    && let Some(&it) = header_arg_tags(records, resolved).first()
                                {
                                    outer_inner_pairs.push((ot, it));
                                }
                            } else if field_int(records, node, "kind") == Some(25)
                                && field_str(records, node, "name") == Some("local_y")
                            {
                                let ty = opt_ref(records, node, "type");
                                if let Some(lt) = field_int(records, ty, "type") {
                                    outer_local_pairs.push((ot, lt));
                                }
                            }
                        }
                    }
                }
                "wrap_n" => {
                    let wrap_ns = extract_constant_ns(records, header);
                    for &node in &sub {
                        if field_int(records, node, "kind") == Some(7) {
                            let resolved = opt_ref(records, node, "resolved_procedure_expression");
                            if field_str(records, resolved, "name") == Some("size_n") {
                                let size_ns = extract_constant_ns(records, resolved);
                                wrap_size_pairs.push((wrap_ns.clone(), size_ns));
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }

    // 1. Overload resolution (#126)
    let expected_ov: Vec<i64> = spec
        .ov_calls
        .iter()
        .map(|&idx| spec.ov_types[idx].tag())
        .collect();
    if main_ov_tags != expected_ov {
        violations.push(Violation {
            category: "overload_wrong_target",
            detail: format!("ov(...) resolved to {main_ov_tags:?}, expected {expected_ov:?}"),
        });
    }

    // 2. Struct-namespaced overload resolution (`NS.f`)
    if spec.include_ns_overload && main_ns_tags != vec![0, 3] {
        violations.push(Violation {
            category: "member_overload_wrong_target",
            detail: format!("NS.f(...) resolved to {main_ns_tags:?}, expected [0, 3]"),
        });
    }

    // 3. Macro-expanded overload resolution (`mac_ov`)
    if spec.include_macro_calls && spec.ov_types.len() >= 2 {
        let expected_mac = vec![spec.ov_types[0].tag(), spec.ov_types[1].tag()];
        if macro_ov_tags != expected_mac {
            violations.push(Violation {
                category: "macro_overload_wrong_target",
                detail: format!(
                    "mac_ov(...) inner ov resolved to {macro_ov_tags:?}, expected {expected_mac:?}"
                ),
            });
        }
    }

    // 4. Named/default argument sorting (`ov_def`)
    if spec.include_defaults_and_named && !saw_def_sorted_ok {
        violations.push(Violation {
            category: "arguments_sorted_defaults_mismatch",
            detail: "ov_def(c = \"named\", a = 1) did not produce sorted [1, 10, \"named\"]".into(),
        });
    }

    // 5. Varargs sorting (`ov_var`)
    if spec.include_varargs && !saw_varargs_sorted_ok {
        violations.push(Violation {
            category: "arguments_sorted_varargs_mismatch",
            detail: "ov_var(1, 2, 3) did not wrap rest in Code_Make_Varargs".into(),
        });
    }

    // 6. Polymorphic callee resolution (#127)
    outer_inner_pairs.sort_unstable();
    let mut expected_poly: Vec<(i64, i64)> = spec
        .poly_types
        .iter()
        .map(|t| (t.tag(), t.tag()))
        .collect();
    expected_poly.sort_unstable();
    if outer_inner_pairs != expected_poly {
        violations.push(Violation {
            category: "poly_callee_wrong_instance",
            detail: format!(
                "outer_t -> inner_t pairs {outer_inner_pairs:?}, expected {expected_poly:?}"
            ),
        });
    }

    // 7. Polymorphic local decl type isolation
    outer_local_pairs.sort_unstable();
    if outer_local_pairs != expected_poly {
        violations.push(Violation {
            category: "poly_local_decl_wrong_type",
            detail: format!(
                "outer_t local_y types {outer_local_pairs:?}, expected {expected_poly:?}"
            ),
        });
    }

    // 8. `$N` constants_block (#128)
    if main_size_ns != spec.baked_ns {
        violations.push(Violation {
            category: "missing_constants_block",
            detail: format!(
                "size_n constants_block N = {main_size_ns:?}, expected {:?}",
                spec.baked_ns
            ),
        });
    }
    let mut actual_wrap = wrap_size_pairs;
    actual_wrap.sort();
    let mut exp_wrap: Vec<(Vec<i64>, Vec<i64>)> = spec
        .baked_ns
        .iter()
        .map(|&n| (vec![n], vec![n]))
        .collect();
    exp_wrap.sort();
    if actual_wrap != exp_wrap {
        violations.push(Violation {
            category: "poly_baked_callee_mismatch",
            detail: format!("wrap_n -> size_n N pairs {actual_wrap:?}, expected {exp_wrap:?}"),
        });
    }

    // 9. Local struct member access `s.x`
    if spec.include_local_member && !saw_local_member_resolved {
        violations.push(Violation {
            category: "local_member_unresolved",
            detail: "s.x on local struct variable `s` has null resolved_declaration".into(),
        });
    }

    // 10. Header metadata (`#modify`, `using`, `#deprecated`)
    if spec.include_modify && !saw_modify_directive {
        violations.push(Violation {
            category: "missing_modify_directive",
            detail: "mod_p missing modify_directives".into(),
        });
    }
    if spec.include_using_and_deprecated && !saw_param_using {
        violations.push(Violation {
            category: "missing_parameter_using",
            detail: "use_p missing parameter_usings".into(),
        });
    }
    if spec.include_using_and_deprecated && !saw_deprecation {
        violations.push(Violation {
            category: "missing_deprecation_string",
            detail: "dep_p missing deprecation_string".into(),
        });
    }

    // 11. Code_Struct.notes & Code_Enum.notes (trailing vs leading)
    if !saw_s_noted_note {
        violations.push(Violation {
            category: "missing_code_struct_note",
            detail: format!(
                "S_noted (trailing={}) missing @s_note on Code_Struct",
                spec.trailing_struct_note
            ),
        });
    }
    if !saw_e_noted_note {
        violations.push(Violation {
            category: "missing_code_enum_note",
            detail: format!(
                "E_noted (trailing={}) missing @e_note on Code_Enum",
                spec.trailing_enum_note
            ),
        });
    }
}

fn check_cross_view_invariants(spec: &ProgramSpec, violations: &mut Vec<Violation>) {
    let stdlib = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../stdlib");
    let mut options = Options::host();
    options.import_paths = vec![stdlib.clone()];
    options.set_stdlib(&NativeFs, &stdlib);
    let fs = Arc::new(NativeFs);
    let mut compiler = Compiler::new(options.clone(), fs.clone());
    let host = Shared::new(SandboxHost::default());
    compiler
        .ct
        .interp
        .set_host(Box::new(SharedHost(host.clone())));
    let workspaces = Workspaces::new(BuildEnv {
        unwritten_output_hint: None,
        fs,
        options,
        backend: None,
        command_line: Vec::new(),
        make_host: Box::new(move |_, _| Box::new(SharedHost(host.clone()))),
        report: Box::new(|_, _| {}),
        observer: None,
    });
    compiler.attach_workspaces(&workspaces);
    let src = spec.render_cross_view();
    if let Err(diag) = compiler.compile_sources(&[ProgramSource::String(src)]) {
        let msg = diag.message;
        let category = if msg.contains("code_of_name_mismatch") {
            "code_of_missing_name"
        } else if msg.contains("code_of_notes_mismatch") {
            "code_of_missing_notes"
        } else if msg.contains("type_info_struct_notes_mismatch") {
            "type_info_struct_missing_notes"
        } else if msg.contains("type_info_field_notes_mismatch") {
            "type_info_field_missing_notes"
        } else {
            "cross_view_compile_error"
        };
        violations.push(Violation {
            category,
            detail: msg,
        });
    }
}

/// Runs all introspection invariants for fuzzer input `data` and returns every violation found.
pub fn check_introspection(data: &[u8]) -> Vec<Violation> {
    let spec = ProgramSpec::from_bytes(data);
    let mut violations = Vec::new();

    let src_fwd = spec.render(false);
    let (rec_fwd, msg_fwd) = match compile_and_export(&src_fwd) {
        Ok(res) => res,
        Err(e) => {
            violations.push(Violation {
                category: "compile_error",
                detail: e,
            });
            return violations;
        }
    };

    check_typechecked_invariants(&spec, &rec_fwd, &msg_fwd, &mut violations);
    check_cross_view_invariants(&spec, &mut violations);

    // Order invariance: reversing call order in `main` must not change per-instance exports.
    let src_rev = spec.render(true);
    if let Ok((rec_rev, msg_rev)) = compile_and_export(&src_rev) {
        let bodies_fwd = collect_canonical_bodies(&rec_fwd, &msg_fwd);
        let bodies_rev = collect_canonical_bodies(&rec_rev, &msg_rev);
        if bodies_fwd != bodies_rev {
            violations.push(Violation {
                category: "order_scramble_divergence",
                detail: format!(
                    "reversing call order changed exported procedure graphs:\n  fwd: {bodies_fwd:?}\n  rev: {bodies_rev:?}"
                ),
            });
        }
    }

    violations
}

/// libFuzzer entry point: panics on any introspection invariant violation.
pub fn introspection(data: &[u8]) {
    let violations = check_introspection(data);
    if !violations.is_empty() {
        let spec = ProgramSpec::from_bytes(data);
        panic!(
            "introspection invariant violation(s):\n{violations:#?}\n\n--- generated program ---\n{}",
            spec.render(false)
        );
    }
}

/// Parses `stdlib/Compiler/contract-records.jai` to list every declared `Code_*` struct field,
/// then compiles the given seeds and records which `(Code_*, field)` pairs are ever populated
/// with a non-zero / non-empty value in `Records`.
pub fn audit_contract_records(seeds: &[&[u8]]) -> ContractAudit {
    let contract_path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../stdlib/Compiler/contract-records.jai");
    let contract_src = std::fs::read_to_string(&contract_path)
        .expect("read stdlib/Compiler/contract-records.jai");
    let mut declared: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();

    let parsed = jaic::parser::parse_file(jaic::source::FileId(0), &contract_src)
        .expect("parse contract-records.jai");
    for stmt in &parsed.stmts {
        let jaic::ast::StmtKind::Decl(decl) = &stmt.kind else {
            continue;
        };
        let Some(name_ident) = decl.names.first() else {
            continue;
        };
        let name = name_ident.name.as_str();
        if !name.starts_with("Code_") {
            continue;
        }
        let Some(val) = decl.value.get() else {
            continue;
        };
        let jaic::ast::ExprKind::Struct(lit) = &val.kind else {
            continue;
        };
        let entry = declared.entry(name.to_string()).or_default();
        for body_stmt in &lit.body {
            if let jaic::ast::StmtKind::Decl(field) = &body_stmt.kind
                && field.kind == jaic::ast::DeclKind::Var
                && !field.using
            {
                for fname in &field.names {
                    entry.insert(fname.name.as_str().to_string());
                }
            }
        }
    }

    let mut populated: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    // Always include the full-featured program alongside the fuzzed seeds.
    let full_src = ProgramSpec::default_full().render(false);
    let mut all_sources = vec![full_src];
    for &seed in seeds {
        all_sources.push(ProgramSpec::from_bytes(seed).render(false));
    }

    for src in &all_sources {
        let Ok((records, _)) = compile_and_export(src) else {
            continue;
        };
        let (_, ids) = records.changes_since(0);
        for id in ids {
            let Some(rec) = records.get(id) else {
                continue;
            };
            let struct_name = record_tag_name(rec.tag);
            if !struct_name.starts_with("Code_") {
                continue;
            }
            let entry = populated.entry(struct_name.to_string()).or_default();
            for slot in 0..rec.slot_count() {
                let fname = rec.slot_name(slot).as_str();
                let fref = rec.slot_value(slot);
                let non_empty = match fref {
                    FieldRef::Int(v) => v != 0,
                    FieldRef::Ref(r) => r != 0,
                    FieldRef::Str(b) => !b.is_empty(),
                    FieldRef::List(l) => !l.is_empty(),
                };
                if non_empty {
                    entry.insert(fname.to_string());
                }
            }
        }
    }

    ContractAudit {
        declared,
        populated,
    }
}

fn record_tag_name(tag: RecordTag) -> &'static str {
    tag.name()
}
