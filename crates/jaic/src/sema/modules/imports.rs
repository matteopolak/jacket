//! Resolving `#import` statements: instances, program origins, groups and provided modules.
use std::path::Path;

use super::filesystem::import_entry;
use super::parameters::{INFERRED_PARAM, own_type_mark, written_mark};
use crate::diagnostics::Code;
use crate::ide::Recorder;
use crate::sema::{
    Arc, BootstrapModule, Compiler, ModuleId, ProvidedImport, ProvidedKind, Result, ScopeId, Sym,
    TypeId, Value, ast, err, scope,
};

impl Compiler {
    /// Resolve the module behind import entry `index` of `scope`, loading it on first use.
    pub fn import_module(&mut self, scope: ScopeId, index: usize) -> Result<Option<ModuleId>> {
        let known = &self.scope(scope).imports[index];

        if let Some(module) = known.module {
            return Ok(Some(module));
        }

        if known.loading {
            return Ok(None);
        }

        if let Some((epoch, error)) = &known.failed
            && *epoch == self.import_failure_epoch()
        {
            return Err(error.clone());
        }

        let entry = known.clone();

        let import = &mut self.scope_mut(scope).imports[index];

        import.loading = true;

        let waited = import.deferred.take().is_some();
        let before = self.before_loading(waited);
        let mapping = matches!(
            entry.filter,
            ast::UsingFilter::Computed {
                kind: ast::UsingFilterKind::Map,
                ..
            }
        );
        let directive = crate::ide::Directive::Import(scope, index as u32);
        let resolved = self.ide_in_directive(directive, |this| -> Result<ModuleId> {
            let module = this.resolve_import(entry.from_scope, &entry.import)?;

            if mapping {
                // The mapper is compile-time code that may need names of this very module
                // (through the program's types); until it has run they are visible unmapped.
                this.scope_mut(scope).imports[index].module = Some(module);
            }

            this.epochs.mapping_imports += u32::from(mapping);
            let filter = this.resolve_module_filter(
                entry.from_scope,
                module,
                &entry.filter,
                entry.import.span,
            );

            this.epochs.mapping_imports -= u32::from(mapping);
            let filter = filter?;

            this.scope_mut(scope).imports[index].filter = filter;
            Ok(module)
        });

        self.scope_mut(scope).imports[index].loading = false;
        let module = match resolved {
            Ok(module) => module,
            Err(error) => {
                let failed = self
                    .ed
                    .counts_scope_changes()
                    .then(|| (self.import_failure_epoch(), error.clone()));
                let import = &mut self.scope_mut(scope).imports[index];

                import.module = None;
                import.failed = failed;

                return Err(error);
            }
        };

        self.scope_mut(scope).imports[index].module = Some(module);

        self.loaded(&before)?;

        if mapping {
            self.epochs.namespace_generation += 1;
            self.epochs.declaration_generation += 1;
        }

        self.ide_note_filter_names(&scope::UsingEntry::Module(module, None), &entry.filter);
        Ok(Some(module))
    }

    /// A failed import still contributes its diagnostic in editor analysis, but
    /// cannot hide independent names from the imports that did resolve. Direct
    /// import admission and normal compilation remain strict.
    pub(crate) fn lookup_import(
        &mut self,
        scope: ScopeId,
        index: usize,
    ) -> Result<Option<ModuleId>> {
        match self.import_module(scope, index) {
            Err(error) => self.ed.keep_going_once(error).map(|()| None),
            result => result,
        }
    }

    /// Returns the module instance that `import`, written in `from_scope`, names, loading it on first use. The import's arguments are evaluated here.
    pub fn resolve_import(
        &mut self,
        from_scope: ScopeId,
        import: &ast::Import,
    ) -> Result<ModuleId> {
        let module = self.resolve_import_instance(from_scope, import)?;
        let importer = self.scope(from_scope).module;
        let imported = &mut self.ns.modules[importer.0 as usize].imported;

        if !imported.contains(&module) {
            imported.push(module);
            self.note_import_beyond_library(importer, module);
        }

        self.ide_note_module_arguments(module, import);
        Ok(module)
    }

    fn resolve_import_instance(
        &mut self,
        from_scope: ScopeId,
        import: &ast::Import,
    ) -> Result<ModuleId> {
        self.validate_import_program_origin(from_scope, import)?;
        let file = self.scope_file(from_scope);
        let dir = self.file_dir(file);
        let mut params = Vec::new();

        for (position, arg) in import.params.iter().enumerate() {
            // `.Member` (or `.A | .B`) needs the parameter's type, known only once the module is
            // read.
            let mut own_type = false;
            let mut written = None;
            let (value, ty) = if let Some(members) = inferred_members(&arg.value) {
                (
                    Value::String(format!("{INFERRED_PARAM}{members}").as_bytes().into()),
                    TypeId::VOID,
                )
            } else {
                // Aggregates (`.[...]`), enums and typed numbers (`cast(u8) 3`) carry
                // their type along. Untyped numbers (`3`, `N` for `N :: 3`) and other
                // scalars get `VOID` and take their type from the value. An integer with a
                // type of its own (`N :: #run -> u32 ...`) stays untyped but keeps it.
                let literal = self.eval_const_literal(from_scope, &arg.value)?;
                let (value, ty, untyped, own) =
                    (literal.value, literal.ty, literal.untyped, literal.own_type);

                own_type = own;
                written = literal.written;

                let typed = own
                    || matches!(value, Value::Bytes(_))
                    || matches!(self.ty.types.kind(ty), crate::types::TypeKind::Enum(_))
                    || (!untyped && matches!(value, Value::Int(_) | Value::Float(_, _)));

                (
                    value,
                    if typed {
                        ty
                    } else {
                        TypeId::VOID
                    },
                )
            };
            let name = arg
                .name
                .map_or_else(|| Sym::intern(&format!("${position}")), |n| n.name);

            params.push((name, value, ty));

            if own_type {
                // Part of the instance's identity, as it changes what the module computes.
                params.push((own_type_mark(name), Value::Bool(true), TypeId::BOOL));
            }

            if let Some(n) = written {
                params.push((written_mark(name), Value::Int(n), TypeId::S64));
            }
        }

        match &import.source {
            ast::ImportSource::Module(name)
                if BootstrapModule::named(name) == Some(BootstrapModule::RuntimeSupport)
                    && self.ns.runtime_support.is_some() =>
            {
                // One runtime per program; explicit arguments must describe that
                // configured instance rather than silently changing or ignoring it.
                let id = self.ns.runtime_support.unwrap();

                self.validate_or_queue_import_groups(id, import)?;
                let entities = self.ns.modules[id.0 as usize].param_entities.clone();

                for (name, value, _) in params {
                    let entity = if let Some(position) = name.as_str().strip_prefix('$') {
                        position
                            .parse::<usize>()
                            .ok()
                            .and_then(|p| entities.get(p).copied())
                    } else {
                        entities
                            .iter()
                            .copied()
                            .find(|id| self.entity(*id).name == name)
                    };
                    let Some(entity) = entity else {
                        return err(
                            Code::ModuleParameterInvalid,
                            import.span,
                            format!("argument `{name}` is not a parameter of this module"),
                        );
                    };
                    let expected = self.resolve_entity(entity)?;

                    if !matches!(expected, scope::Resolved::Const { value: ref existing, .. } if *existing == value)
                    {
                        return err(
                            Code::ModuleParameterInvalid,
                            import.span,
                            format!(
                                "argument `{name}` conflicts with the configured runtime instance"
                            ),
                        );
                    }
                }

                Ok(id)
            }
            ast::ImportSource::Module(name) => {
                let host = self.scope(from_scope).module;
                let host = self.ns.modules[host.0 as usize].name.clone();
                // `remap_import`: the latest rule for this importer (or any importer) wins.
                let (remaps, provided) = self.import_rules();
                let wanted: String = remaps
                    .iter()
                    .rev()
                    .find(|(h, n, _)| n == &**name && (h.is_empty() || *h == host))
                    .map_or_else(|| name.to_string(), |(_, _, r)| r.clone());

                if let Some(error) = self.ide_missing_module(from_scope, import.span, &wanted, &dir)
                {
                    // A newly supplied import wins even if filesystem discovery
                    // missed earlier in this analysis. Evaluate it normally.
                    if let Some(id) =
                        self.provided_module(&provided, &host, name, &dir, &params, import)?
                    {
                        return Ok(id);
                    }

                    self.ns.failed_imports.push((host, name.to_string()));

                    return Err(error);
                }

                let Some(entry) = self.find_module(&wanted, &dir) else {
                    if let Some(id) =
                        self.provided_module(&provided, &host, name, &dir, &params, import)?
                    {
                        return Ok(id);
                    }

                    self.ns
                        .failed_imports
                        .push((host.clone(), name.to_string()));
                    let mut error = self.module_not_found(&wanted, &dir, import.span);

                    // The build program answered, with something that is not there.
                    if let Some(offer) = offered(&provided, &host, name) {
                        error = error.with_note(crate::source::Span::NONE, missing_offer(offer));
                    }

                    self.ide_record_missing_module(from_scope, import.span, &wanted, &dir, &error);

                    return Err(Box::new(error));
                };
                self.load_module_request(&wanted, &entry, params, import.span, Some(import))
            }
            ast::ImportSource::File(path) | ast::ImportSource::Dir(path) => {
                let entry = import_entry(
                    &*self.src.fs,
                    self.options.import_paths(),
                    self.options.package_imports(),
                    &import.source,
                    &dir,
                )
                .unwrap_or_default();
                self.load_module_request(path, &entry, params, import.span, Some(import))
            }
            ast::ImportSource::String(source) => self.string_instance(source, params, import),
        }
    }

    /// The module of an `#import,string` statement, one for each set of arguments. A body that is
    /// checked again gets the same instance, or the same failure: a new one each time would count
    /// as progress and have failed bodies retried for ever.
    fn string_instance(
        &mut self,
        source: &str,
        params: Vec<(Sym, Value, TypeId)>,
        import: &ast::Import,
    ) -> Result<ModuleId> {
        // No path on disk holds a NUL, so the key meets no file's.
        let site = format!("\0{}:{}\0{source}", import.span.file.0, import.span.start);
        let key = (std::path::PathBuf::from(site), params.clone());

        if let Some(&id) = self.ns.module_cache.get(&key) {
            self.validate_or_queue_import_groups(id, import)?;
            return self.ns.module_load_result(id);
        }

        let id = self.new_module("string", None, params);

        self.ns.modules[id.0 as usize]
            .argument_imports
            .push(Arc::new(import.clone()));
        self.ns.module_cache.insert(key, id);
        let label = format!("import string {}", self.src.sources.len());
        let loaded = self
            .load_string(&label, source, id)
            .and_then(|()| self.validate_module_arguments(id, import.span));

        if let Err(error) = loaded {
            self.ns.module_failures.insert(id, error.clone());
            return Err(error);
        }

        Ok(id)
    }

    /// PROGRAM arguments are workspace inputs, unlike ordinary module arguments.
    /// Use lexical module ownership: loaded/generated main files share the main
    /// module, whereas even anonymous or private imported scopes do not.
    pub(super) fn validate_import_program_origin(
        &self,
        scope: ScopeId,
        import: &ast::Import,
    ) -> Result<()> {
        let supplies_program_arguments = import
            .program_params_start
            .is_some_and(|start| start < import.params.len());

        if supplies_program_arguments && Some(self.scope(scope).module) != self.ns.main_module {
            return err(
                Code::ModuleProgramParameters,
                import.span,
                "PROGRAM parameters may only be supplied by the main program of this workspace",
            );
        }

        Ok(())
    }

    pub(super) fn validate_or_queue_import_groups(
        &mut self,
        id: ModuleId,
        import: &ast::Import,
    ) -> Result<()> {
        let module = &mut self.ns.modules[id.0 as usize];

        if !module.arguments_validated {
            // A recursive or deferred header has not registered its slots yet.
            // Retain each request for validation before that header binds values.
            module.argument_imports.push(Arc::new(import.clone()));
            return Ok(());
        }

        let module = &self.ns.modules[id.0 as usize];
        let ordinary = module
            .param_entities
            .iter()
            .map(|&id| self.entity(id).name)
            .filter(|name| !module.program_params.contains(name))
            .collect::<Vec<_>>();

        self.validate_import_groups(import, &ordinary, &module.program_params)
    }

    /// Written groups bind only their declared category, including on cache hits.
    pub(super) fn validate_import_groups(
        &self,
        import: &ast::Import,
        ordinary: &[Sym],
        program: &[Sym],
    ) -> Result<()> {
        let split = import.program_params_start.unwrap_or(import.params.len());

        for (args, names, label) in [
            (&import.params[..split], ordinary, "module"),
            (&import.params[split..], program, "program"),
        ] {
            if args.len() > names.len() {
                let extra = &args[names.len()..];
                let first = extra[0].name.map_or(extra[0].value.span, |name| name.span);
                let last = extra[extra.len() - 1].value.span;

                return crate::sema::err_help(
                    Code::ModuleTooManyParameters,
                    first.to(last),
                    format!(
                        "too many {label} parameters: the module takes {}, the import passes {}",
                        names.len(),
                        args.len()
                    ),
                    "remove the extra arguments, or declare the parameters in the module with `#module_parameters`",
                );
            }

            for arg in args {
                if let Some(name) = arg.name
                    && !names.contains(&name.name)
                {
                    let belongs_to_other_list =
                        ordinary.contains(&name.name) || program.contains(&name.name);

                    return err(
                        Code::ModuleParameterInvalid,
                        name.span,
                        if belongs_to_other_list {
                            format!(
                                "argument `{}` is not a {label} parameter of this module",
                                name.name
                            )
                        } else {
                            format!("argument `{}` is not a parameter of this module", name.name)
                        },
                    );
                }
            }
        }

        Ok(())
    }

    /// The module a metaprogram supplied with `provide_import` for `host` importing `name`.
    fn provided_module(
        &mut self,
        provided: &[ProvidedImport],
        host: &str,
        name: &str,
        dir: &Path,
        params: &[(Sym, Value, TypeId)],
        import: &ast::Import,
    ) -> Result<Option<ModuleId>> {
        let span = import.span;
        let Some(provided) = offered(provided, host, name).cloned() else {
            return Ok(None);
        };
        let entry = match provided.kind {
            ProvidedKind::ShortName => self.find_module(&provided.value, dir),
            ProvidedKind::PathToFile => Some(self.src.canon(Path::new(&provided.value))),
            ProvidedKind::PathToDirectory => Some(
                self.src
                    .canon(&crate::paths::module_entry(Path::new(&provided.value))),
            ),
            ProvidedKind::FullText => {
                if let Some(&id) = self.src.provided_texts.get(&provided.value) {
                    self.validate_or_queue_import_groups(id, import)?;
                    return Ok(Some(id));
                }

                let id = self.new_module(name, None, params.to_vec());

                self.ns.modules[id.0 as usize]
                    .argument_imports
                    .push(Arc::new(import.clone()));
                let label = format!("provided import {name}");

                self.load_string(&label, &provided.value, id)?;
                self.validate_module_arguments(id, span)?;
                self.src.provided_texts.insert(provided.value.clone(), id);

                return Ok(Some(id));
            }
        };

        match entry {
            Some(entry) if self.src.fs.is_file(&entry) => Ok(Some(self.load_module_request(
                name,
                &entry,
                params.to_vec(),
                span,
                Some(import),
            )?)),
            _ => Ok(None),
        }
    }

    /// The `remap_import` and `provide_import` rules of this compiler's workspace.
    pub(in crate::sema) fn import_rules(
        &self,
    ) -> (Vec<(String, String, String)>, Vec<ProvidedImport>) {
        match self.ct.interp.workspaces() {
            Some(w) => crate::build::import_rules(&w, self.meta.workspace),
            None => (Vec::new(), Vec::new()),
        }
    }
}

/// The latest `provide_import` answer for `host`'s import of `name`.
fn offered<'a>(
    provided: &'a [ProvidedImport],
    host: &str,
    name: &str,
) -> Option<&'a ProvidedImport> {
    provided
        .iter()
        .rev()
        .find(|p| p.target == name && (p.host.is_empty() || p.host == host))
}

/// What to say about an answer that led to no file.
fn missing_offer(offer: &ProvidedImport) -> String {
    let value = &offer.value;

    match offer.kind {
        ProvidedKind::PathToFile => {
            format!("the build program provided the file `{value}`, which does not exist")
        }
        ProvidedKind::PathToDirectory => {
            format!("the build program provided the folder `{value}`, which has no module.jai")
        }
        _ => format!("the build program provided the module `{value}`, which was not found"),
    }
}

/// The member names of `.A` or `.A | .B | ...`, joined with `|`.
fn inferred_members(expr: &ast::Expr) -> Option<String> {
    match &expr.kind {
        ast::ExprKind::InferredMember(member) => Some(member.name.to_string()),
        ast::ExprKind::Binary(ast::BinOp::BitOr, a, b) => {
            Some(format!("{}|{}", inferred_members(a)?, inferred_members(b)?))
        }
        _ => None,
    }
}

impl Compiler {
    /// The state a failed import's result depends on: the program's progress
    /// ([`Compiler::lower_epoch`]) and the module search paths, so adding a path retries it.
    fn import_failure_epoch(&self) -> u64 {
        use std::hash::{Hash, Hasher};

        let mut hasher = std::collections::hash_map::DefaultHasher::new();

        self.lower_epoch().hash(&mut hasher);
        self.options.import_paths.hash(&mut hasher);
        hasher.finish()
    }
}
