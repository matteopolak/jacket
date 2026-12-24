//! The bound on polymorphic recursion (`f :: (x: $T) { f(*x); }`,
//! `P :: struct (T: Type) { p: P(*T); }`), which would otherwise instantiate until the compiler
//! runs out of memory. The bound is on how deep instances make instances, not on how many there
//! are: a program may call one procedure with thousands of types.
//!
//! An instance is one level deeper than what asked for it. That is the deeper of the work in
//! progress (a macro expansion keeps the level of the body that expands it) and the scopes it is
//! written in (a constant of an instance resolved later keeps the instance's level).
use crate::diagnostics::Code;
use crate::sema::proc_state::ModifyKey;
use crate::sema::{Compiler, HashMap, HashSet, Result, ScopeId, Span, Sym, err};

/// Most instances that may be nested, each made by the one before. Miri interprets the
/// compiler too slowly to nest thousands, so its tests reach a lower bound by the same code.
pub const MAX_INSTANCE_DEPTH: u32 = if cfg!(miri) {
    16
} else {
    2000
};

#[derive(Default)]
pub(in crate::sema) struct InstanceDepth {
    /// The level of what is being checked: 0 outside every instance.
    current: u32,
    /// The level of each instance, by the scope that holds its bindings.
    scopes: HashMap<ScopeId, u32>,
    /// The `#modify` blocks being run, with what each was run for
    /// ([`Compiler::without_reentry`]).
    modifying: HashSet<ModifyKey>,
}

impl Compiler {
    /// Runs `f`, which may change the level, and restores it.
    pub(in crate::sema) fn keeping_instance_depth<T>(
        &mut self,
        f: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let saved = self.pr.depth.current;
        let result = f(self);

        self.pr.depth.current = saved;
        result
    }

    /// Runs `f`, which checks something written in `scope`, at no less than that scope's level.
    pub(in crate::sema) fn at_instance_depth_of<T>(
        &mut self,
        scope: ScopeId,
        f: impl FnOnce(&mut Self) -> T,
    ) -> T {
        self.keeping_instance_depth(|c| {
            c.pr.depth.current = c.pr.depth.current.max(c.instance_depth_of(scope));
            f(c)
        })
    }

    fn instance_depth_of(&self, scope: ScopeId) -> u32 {
        if self.pr.depth.scopes.is_empty() {
            return 0;
        }

        let mut next = Some(scope);

        while let Some(id) = next {
            if let Some(&depth) = self.pr.depth.scopes.get(&id) {
                return depth;
            }

            next = self.scope(id).parent;
        }

        0
    }

    /// Starts a new instance of `name`, one level down: what is checked from here to the end of
    /// the enclosing [`Compiler::keeping_instance_depth`] is at its level.
    pub(in crate::sema) fn enter_instance(&mut self, name: Sym, span: Span) -> Result<()> {
        if self.pr.depth.current >= MAX_INSTANCE_DEPTH {
            return err(
                Code::TooManyInstances,
                span,
                format!(
                    "`{name}` has polymorphic instances nested more than {MAX_INSTANCE_DEPTH} \
                     deep (does it instantiate itself with ever new arguments?)"
                ),
            );
        }

        self.pr.depth.current += 1;
        Ok(())
    }

    /// Runs `f`, which evaluates the type or the default of a parameter of `name`, one level down:
    /// it may use another instance of `name`, whose parameters are evaluated in turn.
    pub(in crate::sema) fn evaluating_parameter<T>(
        &mut self,
        name: Sym,
        span: Span,
        f: impl FnOnce(&mut Self) -> Result<T>,
    ) -> Result<T> {
        self.keeping_instance_depth(|c| {
            c.enter_instance(name, span)?;
            f(c)
        })
    }

    /// Runs `f`, which compiles and runs the `#modify` block of `name` for the values in `key`,
    /// and reports a block that needs itself: all of a block is compiled for every instance, so
    /// one that asks for the instance it is deciding never ends. It may ask for other instances
    /// (what it names may hold one); ever new ones run into the depth limit.
    pub(in crate::sema) fn without_reentry<T>(
        &mut self,
        key: ModifyKey,
        name: impl std::fmt::Display,
        f: impl FnOnce(&mut Self) -> Result<T>,
    ) -> Result<T> {
        let at = key.0;

        if !self.pr.depth.modifying.insert(key.clone()) {
            return err(
                Code::CyclicCompileTime,
                at,
                format!("the `#modify` block of `{name}` needs itself"),
            );
        }

        let result = self.keeping_instance_depth(|c| {
            c.enter_instance(Sym::intern(&name.to_string()), at)?;
            f(c)
        });

        self.pr.depth.modifying.remove(&key);
        result
    }

    /// Records that `scope` holds the bindings of the instance being made.
    pub(in crate::sema) fn note_instance_scope(&mut self, scope: ScopeId) {
        self.pr.depth.scopes.insert(scope, self.pr.depth.current);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use crate::diagnostics::Code;
    use crate::sema::{Compiler, Options, ProgramSource, VirtualFs};

    /// Compiles `source` on a thread with the stack `jaic` gives the compiler: nested
    /// instances recurse.
    fn check(source: &str) -> Result<(), (Code, String)> {
        let source = source.to_string();

        std::thread::Builder::new()
            .stack_size(1 << 30)
            .spawn(move || compile(source))
            .expect("a thread")
            .join()
            .expect("the compiler does not panic")
    }

    fn compile(source: String) -> Result<(), (Code, String)> {
        let mut options = Options::host();

        options.runtime_support = false;
        let mut compiler = Compiler::new(options, Arc::new(VirtualFs::default()));

        compiler
            .compile_sources(&[ProgramSource::String(source)])
            .map_err(|e| (e.code, e.message.clone()))
    }

    #[test]
    fn thousands_of_instances_side_by_side_are_allowed() {
        // More of each than may nest: 2500, or 20 under Miri.
        let count = super::MAX_INSTANCE_DEPTH + super::MAX_INSTANCE_DEPTH / 4;
        let calls: String = (0..count).map(|n| format!("    x += f({n});\n")).collect();
        let structs: String = (0..count).map(|n| format!("    s{n}: S({n});\n")).collect();
        let source = format!(
            "f :: ($n: int) -> int {{ return n; }}\nS :: struct (n: int) {{ x: int; }}\n\
             main :: () {{\n    x: int;\n{calls}{structs}}}\n"
        );

        assert_eq!(check(&source), Ok(()));
    }

    fn assert_nests_too_deep(program: &str) {
        let (code, message) = check(program).expect_err(program);

        // A call that fails for it says so as its reason.
        assert!(
            matches!(code, Code::TooManyInstances | Code::CallMismatch)
                && message.contains("polymorphic instances"),
            "{program}: {code:?}: {message}"
        );
    }

    #[test]
    fn a_struct_parameter_that_recurses_through_instances_is_an_error() {
        assert_nests_too_deep("S :: struct (a: int = size_of(S)) {}\nmain :: () { s: S; }");
        assert_nests_too_deep("S :: struct (T: Type = S) {}\nmain :: () { s: S; }");
        assert_nests_too_deep("S :: struct (a: S(1)) {}\nmain :: () { s: S(1); }");
        assert_nests_too_deep(
            "A :: struct (x: B(1)) {}\nB :: struct (y: A(1)) {}\nmain :: () { s: A(1); }",
        );
    }

    #[test]
    fn a_struct_parameter_may_use_other_instances_of_its_struct() {
        assert_eq!(
            check(
                "S :: struct (n: int, sum: int = #ifx n == 0 then 0 else n + S(n - 1).sum) {}\n\
                 main :: () { #assert S(5).sum == 15; }",
            ),
            Ok(())
        );
    }

    // One test a program, so each has a time limit of its own where compiling is slow (Miri).
    #[test]
    fn a_procedure_body_that_recurses_through_instances_is_an_error() {
        assert_nests_too_deep("f :: (x: $T) { p := *x; f(*p); }\nmain :: () { f(1); }");
    }

    #[test]
    fn a_struct_member_that_recurses_through_instances_is_an_error() {
        assert_nests_too_deep("S :: struct (n: int) { inner: S(n + 1); }\nmain :: () { s: S(0); }");
    }

    #[test]
    fn a_struct_constant_that_recurses_through_instances_is_an_error() {
        assert_nests_too_deep(
            "S :: struct (n: int) { K :: S(n + 1).K; }\nmain :: () { x := S(0).K; }",
        );
    }

    #[test]
    fn a_macro_that_recurses_through_instances_is_an_error() {
        assert_nests_too_deep(
            "m :: (x: $T) #expand { p := *x; f(p); }\nf :: (x: $T) { m(x); }\nmain :: () { f(1); }",
        );
    }

    #[test]
    fn a_nested_procedure_that_recurses_through_instances_is_an_error() {
        assert_nests_too_deep(
            "f :: ($n: int) { g :: () { f(n + 1); } g(); }\nmain :: () { f(0); }",
        );
    }

    #[test]
    fn a_struct_in_a_block_that_recurses_through_instances_is_an_error() {
        assert_nests_too_deep(
            "f :: ($n: int) { if true { x: struct { s: S(n); }; } }\n\
             S :: struct (n: int) { t: struct { u: S(n + 1); }; }\nmain :: () { f(0); }",
        );
    }
}
