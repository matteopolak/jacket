//! Generates the declarations of a fetched source for one target and compiles its library. No
//! network.
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

use jaic::target::Target;
use jaic_toolchain::Lookup;
use jaic_toolchain::libclang::{self, Libclang};
use jaic_toolchain::package::Need;
use jaic_toolchain::package::PackageManager;
use jaic_toolchain::{Host, Overrides, System as ThisMachine};
use serde::Serialize;

use super::cmake;
use super::compile::{Compilers, import_library, version_of};
use super::configured;
use super::fetch::short;
use super::format::SourceKind;
use super::notices;
use super::packages;
use super::patch;
use super::prebuilt;
use super::target::{self, Headers};
use super::{Cache, Fetched, Recipe, Resolved, System, order};
use crate::staging::{Staging, publish, remove};

/// Raise when the files a build writes change for the same inputs.
const FORMAT: u32 = 5;

/// The C source the generator writes for the functions that headers define `static`.
const WRAPPERS: &str = "wrappers.c";
/// The unit the generator writes for what a C++ library's headers define inline.
pub(super) const INLINE: &str = "inline.cpp";

/// The command errors name.
const COMMAND: &str = "jacket dep sync";

/// The programs a build runs, besides the system's C compiler.
#[derive(Debug)]
pub struct Tools {
    /// The compiled bindings generator (tools/bindings/generator/jaibindgen.jai).
    pub generator: PathBuf,
    /// When not empty, the targets whose declarations alone are made: [`Cache::fill`] makes
    /// them in place of the shipped ones, and no library is compiled.
    pub declarations: Vec<Target>,
}

impl Tools {
    /// The generator at `generator`.
    #[must_use]
    pub fn new(generator: PathBuf) -> Tools {
        Tools {
            generator,
            declarations: Vec::new(),
        }
    }
}

/// A module in the cache.
#[derive(Debug)]
pub struct Built {
    /// The import folder: it holds `Extensions/Bindings/<Module>/` with `module.jai`, the
    /// declarations and the libraries.
    pub dir: PathBuf,
    /// The cache already had it.
    pub reused: bool,
}

/// A dependency of a recipe, built for the same target.
#[derive(Clone, Copy, Debug)]
pub struct Needed<'a> {
    pub recipe: &'a Recipe,
    pub version: &'a str,
    /// As the argument of [`Cache::build`].
    pub sha256: Option<&'a str>,
    /// The import folder the program takes its module from.
    pub dir: &'a Path,
}

impl Needed<'_> {
    /// Its library's path without the ending, as `#library` takes it.
    fn library(&self) -> PathBuf {
        self.dir
            .join(self.recipe.import())
            .join(format!("lib{}", self.recipe.name()))
    }

    /// [`Needed::library`] in the text of a module.
    fn path(&self) -> String {
        let path = self.library().to_string_lossy().into_owned();

        if cfg!(windows) {
            path.replace('\\', "/")
        } else {
            path
        }
    }

    /// Its shared library, on a system other than Windows.
    pub(super) fn shared(&self, extension: &str) -> PathBuf {
        self.library().with_extension(extension)
    }

    /// The library that links a program to its DLL.
    pub(super) fn import_library(&self) -> PathBuf {
        import_library(self.recipe.name(), &self.dir.join(self.recipe.import()))
    }
}

/// What a build depends on besides the recipe.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct KeyInputs<'a> {
    /// The source archive's sha256.
    pub source: &'a str,
    /// The generator executable's sha256.
    pub generator: &'a str,
    pub target: &'a str,
    /// What the C and C++ compilers say their versions are.
    pub compiler: &'a str,
    /// What the clang that comes with libclang says its version is, then the arguments and
    /// folders it reads the target's headers with.
    pub headers_compiler: &'a str,
    /// The libraries of the recipe's dependencies.
    pub needs: &'a [String],
}

impl Resolved {
    /// The name of the cache folder of a build of these options with `inputs`.
    #[must_use]
    pub fn key(&self, inputs: &KeyInputs) -> String {
        // Strings, numbers and maps with string keys always serialize.
        let mut text =
            serde_json::to_string(&(FORMAT, self, preamble(self, ""), inputs)).unwrap_or_default();

        // The generator does not read these names, so `self` does not serialize them.
        for (file, without) in self.bindings.optional_files() {
            text.push_str(&format!("\n{file} {without}"));
        }

        for group in &self.bindings.groups {
            text.push_str(&format!("\n{} {:?}", group.name, group.dependencies));
        }

        crate::sha256::hex_of(text.as_bytes())[..24].to_string()
    }
}

/// The LLVM install the user named for libclang, with the variable that named it.
fn configured_llvm() -> Result<Option<(PathBuf, &'static str)>, String> {
    use jacket_config::env::{LIBCLANG_PREFIX, LLVM_PREFIX, LLVM_SYS_PREFIX};

    jacket_config::llvm::check_configured()?;

    Ok([&LLVM_SYS_PREFIX, &LLVM_PREFIX, &LIBCLANG_PREFIX]
        .into_iter()
        .find_map(|var| {
            var.non_empty()
                .map(|value| (PathBuf::from(value), var.name))
        }))
}

/// The machine's libclang.
pub(crate) fn find_libclang() -> Result<Libclang, String> {
    let configured = configured_llvm()?;
    let named = configured
        .as_ref()
        .map(|(prefix, from)| (prefix.as_path(), *from));

    libclang::find(&target::lookup(), named)
        .map_err(|missing| format!("`{COMMAND}` needs libclang to generate bindings\n{missing}"))
}

impl Cache {
    /// The import folder of `version` for `target`: generated and compiled from the fetched
    /// source, or the one built before from the same inputs. `sha256` is the recorded hash of a
    /// version the recipe does not pin. `needs` holds the recipe's dependencies and theirs, each
    /// after the ones it needs itself.
    pub fn build(
        &self,
        recipe: &Recipe,
        version: &str,
        sha256: Option<&str>,
        tools: &Tools,
        target: Target,
        needs: &[Needed],
    ) -> Result<Built, String> {
        let system = target::system_of(target)?;

        // Another target's declarations need its headers alone, so no library has to build there.
        if tools.declarations.is_empty() {
            recipe.builds_for(system)?;
        }

        let mut resolved = recipe.resolve_for(version, target)?;
        let mut source = self.fetched(&resolved, sha256)?;

        if resolved.source.kind != SourceKind::Archive {
            return Err(format!(
                "the {} recipe takes its headers from an SDK, which jacket cannot build yet",
                resolved.name
            ));
        }

        for name in resolved.dependencies.keys() {
            if !needs.iter().any(|need| need.recipe.name() == name) {
                return Err(format!(
                    "the {} recipe needs `{name}`, which is not built",
                    resolved.name
                ));
            }
        }

        let libraries: Vec<String> = needs.iter().map(Needed::path).collect();
        let platform = target
            .bindings_platform()
            .ok_or_else(|| format!("jacket builds no libraries for {target}"))?;
        let native = target::host().bindings_platform().as_ref() == Some(&platform);
        let generator = crate::sha256::of_file(&tools.generator).map_err(|e| {
            format!(
                "the bindings generator {} cannot be read: {e}",
                tools.generator.display()
            )
        })?;
        let libclang = find_libclang()?;
        let overrides = Overrides::from_env();
        let compiles = tools.declarations.is_empty()
            && !resolved.binds_system_library()
            && !resolved.binds_types_only()
            && resolved.build.prebuilt.is_none();
        let of_target = || {
            target::headers(
                &libclang,
                target,
                resolved.bindings.cplusplus,
                &overrides,
                &self.root,
            )
        };
        let own = !resolved.system_headers.is_empty();
        let headers = if own {
            target::own_headers(target, &self.system_headers(&resolved)?)
        } else {
            of_target()?
        };
        // `system-headers` are for the declarations alone: the library's sources need the target's.
        let library_headers = (own && compiles && !native).then(of_target).transpose()?;
        let builder = compiles
            .then(|| {
                let headers = library_headers.as_ref().unwrap_or(&headers);

                Builder::find(&resolved, system, target, native, headers, &overrides)
            })
            .transpose()?;

        let headers_compiler = format!(
            "{}{}\n{}{}",
            version_of(&libclang.clang.to_string_lossy())?,
            headers.args.join(" "),
            headers.include.join("\n"),
            library_headers.map_or_default(|headers| headers.args.join(" "))
        );
        let key = resolved.key(&KeyInputs {
            source: &source.sha256,
            generator: &generator,
            target: &platform,
            // Declarations alone are never the folder of a library's build.
            compiler: match &builder {
                Some(builder) => &builder.version,
                None if tools.declarations.is_empty() => "",
                None => "declarations",
            },
            headers_compiler: &headers_compiler,
            needs: &libraries,
        });
        let parent = self
            .root
            .join("builds")
            .join(&resolved.name)
            .join(&resolved.version)
            .join(&platform);
        let dir = parent.join(&key);

        if dir.is_dir() {
            return Ok(Built {
                dir,
                reused: true,
            });
        }

        source.tree = self.patched(&resolved, &source)?;
        self.patch_others(&resolved, &mut source)?;
        let staging = Staging::new(&parent, &key)?;
        let module = staging
            .path()
            .join("Extensions")
            .join("Bindings")
            .join(&resolved.module);

        std::fs::create_dir_all(&module).map_err(|e| format!("{}: {e}", module.display()))?;
        // `@recipe/<file>`.
        source.others.push(("recipe".into(), module.clone()));

        for need in needs {
            let own = resolved.dependencies.contains_key(need.recipe.name());

            // The types of a dependency's headers are the ones its module declares.
            if own && !resolved.bindings.imports.contains(&need.recipe.import()) {
                resolved.bindings.imports.push(need.recipe.import());
            }

            let theirs = need.recipe.resolve_for(need.version, target)?;
            let fetched = self.fetched(&theirs, need.sha256)?;

            source.others.push((
                need.recipe.name().to_string(),
                self.patched(&theirs, &fetched)?,
            ));
        }

        for (name, text) in &resolved.files {
            let file = module.join(name);

            std::fs::write(&file, text).map_err(|e| format!("{}: {e}", file.display()))?;
        }

        generate(
            &resolved, system, &source, tools, &libclang, &headers, &module,
        )
        .and_then(|()| match &builder {
            Some(builder) => builder.build(&resolved, &source, &module, needs),
            None => Ok(()),
        })
        .map_err(|error| {
            let lookup = Lookup::new(&jaic_toolchain::System);

            packages::note(error, &resolved.packages, PackageManager::detect(&lookup))
        })?;

        let prebuilt = resolved.build.prebuilt.as_ref();

        if let Some(prebuilt) = prebuilt.filter(|_| tools.declarations.is_empty()) {
            let tree = source.place(&format!("@{}", prebuilt::SOURCE));

            prebuilt.install(&resolved.name, system, &tree, &module)?;
        }

        finish(&resolved, &source, &module, &libraries)?;
        publish(staging.path(), &dir)?;

        Ok(Built {
            dir,
            reused: false,
        })
    }
}

/// The programs that compile a recipe's library for one target.
struct Builder {
    compilers: Compilers,
    cmake: Option<cmake::Tool>,
    /// What they say their versions are.
    version: String,
    system: System,
    target: Target,
    native: bool,
    /// As [`Headers::units`].
    units: Vec<PathBuf>,
}

impl Builder {
    fn find(
        resolved: &Resolved,
        system: System,
        target: Target,
        native: bool,
        headers: &Headers,
        overrides: &Overrides,
    ) -> Result<Builder, String> {
        let compilers = if native {
            Compilers::find(system)?
        } else {
            target::cross_compilers(target, headers, overrides)?
        };
        // CMake asks for both of its languages' compilers itself.
        let cpp = resolved.has_cxx();
        let mut version = compilers.version(cpp)?;
        let cmake = resolved
            .build
            .cmake
            .as_ref()
            .map(|_| cmake::Tool::find(&compilers))
            .transpose()?;

        if let Some(tool) = &cmake {
            version.push_str(&tool.version);
        }

        Ok(Builder {
            compilers,
            cmake,
            version,
            system,
            target,
            native,
            units: headers.units.clone(),
        })
    }

    /// Compiles the library of `resolved` into `module`, where its declarations are.
    fn build(
        &self,
        resolved: &Resolved,
        source: &Fetched,
        module: &Path,
        needs: &[Needed],
    ) -> Result<(), String> {
        let (system, target, native) = (self.system, self.target, self.native);
        // The recipe's C files, the wrappers the generator wrote, and what the target needs.
        let extra: Vec<PathBuf> = resolved
            .build
            .sources
            .iter()
            .map(|name| module.join(name))
            .chain(
                [WRAPPERS, INLINE]
                    .map(|name| module.join(name))
                    .into_iter()
                    .filter(|file| file.is_file()),
            )
            .chain(self.units.iter().cloned())
            .collect();
        let built = match (&resolved.build.cmake, &self.cmake) {
            (Some(options), Some(tool)) => {
                let cross = (!native).then(|| cmake::cross_arguments(target, &self.compilers));

                cmake::build(&cmake::Job {
                    tool,
                    resolved,
                    cmake: options,
                    system,
                    source,
                    sources: &extra,
                    folder: module,
                    cross: cross.as_deref(),
                })
            }
            _ => self.compilers.build(
                resolved,
                source,
                &extra,
                system,
                module,
                native.then_some(needs),
            ),
        };

        // A header the target's system lacks here is the usual reason another target fails.
        built.map_err(|error| {
            if native {
                return error;
            }

            if system == System::Wasm {
                return format!(
                    "{error}\nnote: WebAssembly has no C or C++ library, only the functions jaic's \
                     runtime defines; the {} recipe must turn off what needs more",
                    resolved.name
                );
            }

            format!(
                "{error}\nnote: the {} library is built for {target} with the headers and \
                 libraries of that system on this machine; install the development files it \
                 needs there, or run `{COMMAND}` on a {} machine",
                resolved.name,
                system.name()
            )
        })
    }
}

/// Whether the import folder `dir` holds the module `resolved` names, at its version.
pub(crate) fn holds(dir: &Path, resolved: &Resolved) -> bool {
    let module = dir
        .join("Extensions")
        .join("Bindings")
        .join(&resolved.module)
        .join("module.jai");

    std::fs::read_to_string(module)
        .is_ok_and(|text| text.starts_with(&header(&resolved.name, &resolved.version)))
}

/// The first words of a built module's `module.jai`.
fn header(name: &str, version: &impl std::fmt::Display) -> String {
    format!("// {name} {version}, written by jacket")
}

/// Copies a built module's folder.
fn copy_tree(from: &Path, to: &Path) -> Result<(), String> {
    let fail = |path: &Path, e: std::io::Error| format!("{}: {e}", path.display());

    std::fs::create_dir_all(to).map_err(|e| fail(to, e))?;

    for entry in std::fs::read_dir(from).map_err(|e| fail(from, e))? {
        let entry = entry.map_err(|e| fail(from, e))?;
        let (path, target) = (entry.path(), to.join(entry.file_name()));

        // An archive's symbolic link can lead nowhere on this system, as the ones of an Apple
        // framework do on Windows, which then cannot read them: nothing there needs them.
        let link = entry.file_type().map_err(|e| fail(&path, e))?.is_symlink();

        if link && std::fs::metadata(&path).is_err() {
            continue;
        }

        if path.is_dir() {
            copy_tree(&path, &target)?;
        } else {
            std::fs::copy(&path, &target).map_err(|e| fail(&path, e))?;
        }
    }

    Ok(())
}

impl Cache {
    /// The source with the recipe's patches and configured headers: a copy of the fetched one beside it,
    /// made once for them, or the fetched one itself when there are none.
    fn patched(&self, resolved: &Resolved, source: &Fetched) -> Result<PathBuf, String> {
        self.copy_with_changes(
            resolved,
            &source.tree,
            &source.sha256,
            &resolved.patches,
            &resolved.source.configured,
        )
    }

    /// [`Self::patched`] for the recipe's `[sources]` that have patches of their own.
    fn patch_others(&self, resolved: &Resolved, source: &mut Fetched) -> Result<(), String> {
        for (name, tree) in &mut source.others {
            if let Some(extra) = resolved.sources.iter().find(|extra| extra.name == *name) {
                *tree =
                    self.copy_with_changes(resolved, tree, &extra.sha256, &extra.patch_texts, &[])?;
            }
        }

        Ok(())
    }

    fn copy_with_changes(
        &self,
        resolved: &Resolved,
        source: &Path,
        sha256: &str,
        patches: &[(String, String)],
        configured: &[String],
    ) -> Result<PathBuf, String> {
        if patches.is_empty() && configured.is_empty() {
            return Ok(source.to_path_buf());
        }

        // Strings and pairs of them always serialize.
        let text = serde_json::to_string(&(patches, configured)).unwrap_or_default();
        let key = &crate::sha256::hex_of(text.as_bytes())[..24];
        let tree = source.with_file_name(format!("{}-{key}", short(sha256)));

        if tree.is_dir() {
            return Ok(tree);
        }

        let folder = self.root.join("sources").join(&resolved.name);
        let staging = Staging::new(&folder, &resolved.version)?;
        let copy = staging.path().join("patched");

        copy_tree(source, &copy)?;

        for (name, text) in patches {
            patch::apply(text, &copy).map_err(|e| {
                format!(
                    "the {} recipe's `{name}` does not apply to {}: {e}",
                    resolved.name, resolved.version
                )
            })?;
        }

        for name in configured {
            configured::write(name, &resolved.version, &copy).map_err(|e| {
                format!(
                    "the {} recipe cannot configure {}: {e}",
                    resolved.name, resolved.version
                )
            })?;
        }

        publish(&copy, &tree)?;

        Ok(tree)
    }

    /// The folder with the headers that stand for the target's own, written once for a text.
    fn system_headers(&self, resolved: &Resolved) -> Result<PathBuf, String> {
        // Pairs of strings always serialize.
        let text = serde_json::to_string(&resolved.system_headers).unwrap_or_default();
        let key = &crate::sha256::hex_of(text.as_bytes())[..24];
        let parent = self.root.join("system-headers").join(&resolved.name);
        let dir = parent.join(key);

        if dir.is_dir() {
            return Ok(dir);
        }

        let staging = Staging::new(&parent, key)?;

        for (name, text) in &resolved.system_headers {
            let file = staging.path().join(name);
            let failed = |e: std::io::Error| format!("{}: {e}", file.display());

            if let Some(folder) = file.parent() {
                std::fs::create_dir_all(folder).map_err(failed)?;
            }

            std::fs::write(&file, text).map_err(failed)?;
        }

        publish(staging.path(), &dir)?;

        Ok(dir)
    }

    /// Fills `out` with the default version of the recipes, as an installation ships them:
    /// `<out>/<os>-<cpu>/Extensions/Bindings/<Module>`. A library jacket compiles is built for
    /// this machine, when its recipe builds for it. Declarations that need neither a compiler nor
    /// the target's headers are written for every system of their recipe. A module that is there
    /// already is replaced.
    ///
    /// ```ignore
    /// let built = Cache::user()?.fill(&Recipe::all()?, Path::new("dist/bindings"), &tools)?;
    /// ```
    pub fn fill(
        &self,
        recipes: &[Recipe],
        out: &Path,
        tools: &Tools,
    ) -> Result<Vec<(String, String)>, String> {
        let host = target::host();
        let mut filled = Vec::new();
        let ordered = order(recipes.iter().map(Recipe::name), |name| {
            let recipe = Recipe::find(name)?;
            let version = recipe.shipped_version().to_string();

            Ok((recipe, version))
        })?;
        // The folder each library was built into, for the ones after it.
        let mut dirs: Vec<BTreeMap<String, PathBuf>> = Vec::new();

        for chosen in &ordered {
            let (recipe, version) = (&chosen.recipe, chosen.version.as_str());

            dirs.push(BTreeMap::new());

            let targets = if tools.declarations.is_empty() {
                recipe.shipped_targets(host)?
            } else {
                tools.declarations.clone()
            };

            for target in targets {
                let platform = target
                    .bindings_platform()
                    .ok_or_else(|| format!("jacket builds no libraries for {target}"))?;
                let resolved = recipe.resolve_for(version, target)?;
                let fetched = self.fetch(&resolved, resolved.sha256.as_deref())?;
                let mut needs = Vec::new();

                for place in &chosen.needs {
                    let need = &ordered[*place];

                    needs.push(Needed {
                        recipe: &need.recipe,
                        version: &need.version,
                        sha256: None,
                        dir: dirs[*place].get(&platform).ok_or_else(|| {
                            format!(
                                "the {} recipe needs {}, which a release does not hold for {platform}",
                                recipe.name(),
                                need.recipe.name()
                            )
                        })?,
                    });
                }

                let built = self.build(
                    recipe,
                    version,
                    Some(&fetched.sha256),
                    tools,
                    target,
                    &needs,
                )?;
                let relative = Path::new("Extensions/Bindings").join(&resolved.module);
                let module = out.join(&platform).join(&relative);

                if module.exists() {
                    remove(&module)?;
                }

                copy_tree(&built.dir.join(&relative), &module)?;
                relink(&module.join("module.jai"), "..", &needs)?;

                for (_, without) in resolved.bindings.optional_files() {
                    relink(&module.join(without).join("module.jai"), "../..", &needs)?;
                }

                if let Some(last) = dirs.last_mut() {
                    last.insert(platform.clone(), built.dir);
                }

                filled.push((recipe.name().to_string(), format!("{version} ({platform})")));
            }
        }

        Ok(filled)
    }
}

impl Recipe {
    /// Whether the import folder `dir` holds the version jacket ships.
    pub(crate) fn ships_in(&self, dir: &Path) -> bool {
        std::fs::read_to_string(dir.join(self.import()).join("module.jai"))
            .is_ok_and(|text| text.starts_with(&header(self.name(), &self.shipped_version())))
    }

    /// The targets a release made on `host` has the library for.
    pub(super) fn shipped_targets(&self, host: Target) -> Result<Vec<Target>, String> {
        let mut found = Vec::new();

        for system in System::ALL {
            if self.builds_for(system).is_err() {
                continue;
            }

            let resolved = self.resolve(self.shipped_version(), system)?;

            if resolved.binds_system_library() && !resolved.system_headers.is_empty() {
                found.extend(target::targets(system));
            } else if system == target::system_of(host)? {
                found.push(host);
            }
        }

        Ok(found)
    }
}

fn cannot_run(tools: &Tools, error: &std::io::Error) -> String {
    format!(
        "could not run the bindings generator {}: {error}",
        tools.generator.display()
    )
}

fn said(output: &std::process::Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

/// The text before the declarations: the imports, the library they bind, the system libraries it
/// needs and the recipe's own, for the file of the group `group` (empty for the declarations in none).
pub(super) fn preamble(resolved: &Resolved, group: &str) -> String {
    let bindings = &resolved.bindings;
    // The modules of the dependencies that only another file's declarations use.
    let theirs: Vec<String> = bindings
        .groups
        .iter()
        .filter(|other| other.name != group)
        .flat_map(|other| &other.dependencies)
        .filter_map(|name| Recipe::find(name).ok())
        .map(|recipe| recipe.import())
        .collect();
    let mut lines: Vec<String> = bindings
        .imports
        .iter()
        .filter(|module| !theirs.contains(module))
        .map(|module| format!("#import \"{module}\";"))
        .collect();

    if resolved.binds_system_library() {
        lines.push(format!(
            "{} :: #library,system \"{}\"; @native(external)",
            bindings.library, bindings.system_library
        ));
    } else if !resolved.binds_types_only() {
        lines.push(format!(
            "{} :: #library \"lib{}\";",
            bindings.library, resolved.name
        ));
    }

    let system = resolved
        .build
        .libraries
        .iter()
        .chain(&resolved.build.frameworks);

    for library in system {
        // `stdc++` is a library's name, but not one Jai can declare.
        let name = library
            .to_lowercase()
            .replace(|c: char| !c.is_ascii_alphanumeric(), "_");

        lines.push(format!(
            "link_{name} :: #library,system,link_always \"{library}\"; @native(external)",
        ));
    }

    if !bindings.preamble.is_empty() {
        lines.push(bindings.preamble.clone());
    }

    lines.join("\n")
}

/// What the generator reads (tools/bindings/generator/jaibindgen.jai).
fn request(
    resolved: &Resolved,
    system: System,
    source: &Fetched,
    headers: &Headers,
    group: &str,
    out: &Path,
) -> serde_json::Value {
    let mut bindings = resolved.bindings.clone();
    // The pin's name, then the path: `@<name>/...` names its own.
    let inside = |paths: &mut Vec<String>| {
        for path in paths {
            *path = match path.strip_prefix('@') {
                Some(named) => named.to_string(),
                None => format!("source/{path}"),
            };
        }
    };

    bindings.name.clone_from(&resolved.name);
    bindings.preamble = preamble(resolved, group);

    if bindings.folder.is_empty() {
        for header in &mut bindings.headers {
            // The generator reads `@<pin>/...` as a path of that pin's own.
            if !header.starts_with('@') {
                *header = format!("source/{header}");
            }
        }
    } else {
        bindings.folder = format!("source/{}", bindings.folder);
    }

    // A header that starts with `@` is in a pinned folder of its own.
    bindings.headers.extend(
        resolved
            .build
            .sources
            .iter()
            .map(|name| format!("@recipe/{name}")),
    );
    let written = |name: &str, wanted: bool| {
        if wanted {
            source
                .place("@recipe")
                .join(name)
                .to_string_lossy()
                .into_owned()
        } else {
            String::new()
        }
    };
    let wrappers = written(WRAPPERS, !bindings.wrapper_prefix.is_empty());
    let inline = written(
        INLINE,
        bindings.cplusplus && group.is_empty() && !resolved.binds_system_library(),
    );

    if !resolved.build.headers.is_empty() {
        bindings.includes.insert(0, "@recipe".into());
    }

    // The library's units, the wrappers among them, are compiled with these already.
    let forced = resolved
        .build
        .forced_includes
        .iter()
        .flat_map(|header| ["-include", header.as_str()]);
    let arguments: Vec<&str> = headers
        .args
        .iter()
        .map(String::as_str)
        .chain(forced)
        .collect();

    // What a dependency's headers declare is in its own module, which this one imports.
    let (theirs, own): (Vec<String>, Vec<String>) = std::mem::take(&mut bindings.includes)
        .into_iter()
        .partition(|path| {
            path.strip_prefix('@').is_some_and(|path| {
                let name = path.split('/').next().unwrap_or_default();

                resolved.dependencies.contains_key(name)
            })
        });

    bindings.includes = own;
    bindings.system_includes.splice(0..0, theirs);
    inside(&mut bindings.includes);
    inside(&mut bindings.system_includes);
    inside(&mut bindings.record_constants);

    let header = format!(
        "// From {0} {1}, by the `{0}` recipe. Do not edit.\n",
        resolved.name, resolved.version
    );

    let mut pins = vec![("source".to_string(), source.tree.to_string_lossy())];

    pins.extend(
        source
            .others
            .iter()
            .map(|(name, tree)| (name.clone(), tree.to_string_lossy())),
    );

    serde_json::json!({
        "os": system.name(),
        "system_include_paths": headers.include,
        "clang_arguments": arguments,
        "module": bindings,
        "group": group,
        "pins": pins,
        "header": header,
        "output": out.to_string_lossy(),
        "wrappers": wrappers,
        "inline_definitions": inline,
    })
}

/// The variable that has the loader find libraries in `dir`.
///
/// On a Mac it is the fallback path, which is searched for what is found nowhere else: the generator
/// names libclang by `@rpath` alone, and a folder searched first would also replace system libraries
/// (conda's LLVM holds its own `libiconv`) in the generator and in `xcrun`, which it runs.
fn loader_path(dir: &Path) -> Result<(&'static str, OsString), String> {
    let name = if cfg!(target_os = "macos") {
        "DYLD_FALLBACK_LIBRARY_PATH"
    } else if cfg!(windows) {
        "PATH"
    } else {
        "LD_LIBRARY_PATH"
    };
    let mut folders = vec![dir.to_path_buf()];

    if cfg!(windows) {
        folders.extend(ThisMachine.path_dirs());
    }

    let joined = std::env::join_paths(folders).map_err(|e| format!("{}: {e}", dir.display()))?;

    Ok((name, joined))
}

fn generate(
    resolved: &Resolved,
    system: System,
    source: &Fetched,
    tools: &Tools,
    libclang: &Libclang,
    headers: &Headers,
    staging: &Path,
) -> Result<(), String> {
    let groups = resolved
        .bindings
        .groups
        .iter()
        .map(|group| group.name.as_str());

    // The declarations in no group, then each group's.
    for group in std::iter::once("").chain(groups) {
        let out = staging.join(if group.is_empty() {
            "declarations.jai".to_string()
        } else {
            format!("{group}.jai")
        });
        let text = request(resolved, system, source, headers, group, &out);

        run_generator(resolved, tools, libclang, &text, &out)?;
    }

    for table in &resolved.bindings.procedure_tables {
        if !table.without.is_empty() {
            move_table(staging, &table.name)?;
        }
    }

    Ok(())
}

/// Moves the struct `name` from `declarations.jai` to the file `<name in lowercase>.jai`, with the
/// imports and libraries its members name.
fn move_table(staging: &Path, name: &str) -> Result<(), String> {
    let declarations = staging.join("declarations.jai");
    let text = std::fs::read_to_string(&declarations)
        .map_err(|e| format!("{}: {e}", declarations.display()))?;
    let (rest, table) = split_table(&text, name)
        .ok_or_else(|| format!("{}: no struct `{name}` to move", declarations.display()))?;
    let out = staging.join(format!("{}.jai", name.to_lowercase()));

    std::fs::write(&declarations, rest).map_err(|e| format!("{}: {e}", declarations.display()))?;
    std::fs::write(&out, table).map_err(|e| format!("{}: {e}", out.display()))
}

/// The declarations `text` without the procedure table `name`, and the text of a file that has it.
fn split_table(text: &str, name: &str) -> Option<(String, String)> {
    let head = text.find(&format!("\n{name} :: struct "))?;
    let start = text[..head].rfind("\n#scope_export\n")?;
    let end = head + text[head..].find("\n}\n")? + "\n}\n".len();
    // A function that every library has stays foreign in the struct, so the file needs the
    // library's declaration as well as the imports.
    let imports: String = text[..start]
        .lines()
        .filter(|line| line.starts_with("#import ") || line.contains(":: #library"))
        .map(|line| format!("{line}\n"))
        .collect();
    let comments: String = text
        .lines()
        .take_while(|line| line.starts_with("//"))
        .map(|line| format!("{line}\n"))
        .collect();
    let table = format!("{comments}\n#scope_file\n{imports}{}", &text[start..end]);

    Some((format!("{}{}", &text[..start], &text[end..]), table))
}

/// Runs the generator with the request `text`, which has it write `out`.
fn run_generator(
    resolved: &Resolved,
    tools: &Tools,
    libclang: &Libclang,
    text: &serde_json::Value,
    out: &Path,
) -> Result<(), String> {
    let file = out.with_file_name("request.json");

    std::fs::write(&file, text.to_string()).map_err(|e| format!("{}: {e}", file.display()))?;
    let (variable, folders) = loader_path(&libclang.dir)?;
    let output = Command::new(&tools.generator)
        .arg(&file)
        .env(variable, folders)
        .output()
        .map_err(|e| cannot_run(tools, &e))?;

    std::fs::remove_file(&file).map_err(|e| format!("{}: {e}", file.display()))?;

    if output.status.success() && out.is_file() {
        if resolved.binds_types_only() {
            let text =
                std::fs::read_to_string(out).map_err(|e| format!("{}: {e}", out.display()))?;

            let linked = |line: &&str| line.contains(" #foreign") || line.contains(" #elsewhere");

            if let Some(line) = text.lines().find(linked) {
                return Err(format!(
                    "the headers of {} declare functions or variables: the recipe needs a `build` \
                     table or a `system-library`, and `bindings.library`, or leaves out `{}`",
                    resolved.name,
                    line.trim()
                ));
            }
        }

        return Ok(());
    }

    Err(generator_failure(resolved, &said(&output)))
}

/// The error for a generator that failed saying `said`.
fn generator_failure(resolved: &Resolved, said: &str) -> String {
    // What dyld and ld.so print when a library the program links is not there.
    let unloaded = said.contains("Library not loaded") || said.contains("shared libraries");

    if unloaded && said.contains("libclang") {
        let missing = crate::prerequisite::missing(&Need::Libclang, "libclang", COMMAND);

        return format!("{missing}\n{}", said.trim());
    }

    format!(
        "generating the {} {} bindings failed\n{}",
        resolved.name,
        resolved.version,
        said.trim()
    )
}

/// Has the installed module file `module` take the libraries `needs` from the other libraries'
/// folders, which are in the folder `above` it.
fn relink(module: &Path, above: &str, needs: &[Needed]) -> Result<(), String> {
    if needs.is_empty() {
        return Ok(());
    }

    let failed = |e: std::io::Error| format!("{}: {e}", module.display());
    let mut text = std::fs::read_to_string(module).map_err(failed)?;

    for need in needs {
        let folder = need.recipe.import();
        let name = folder.rsplit('/').next().unwrap_or_default();

        text = text.replace(
            &quoted(&need.path()),
            &format!("{above}/{name}/lib{}", need.recipe.name()),
        );
    }

    std::fs::write(module, text).map_err(failed)
}

/// `path` as a Jai string holds it.
fn quoted(path: &str) -> String {
    path.replace('\\', "\\\\").replace('"', "\\\"")
}

/// The lines of `module.jai` that link the libraries `needs`, in order. `link_always` has them
/// loaded first when code runs at compile time, so that the library finds the ones it was linked
/// to already there, whatever folder they are in.
fn links(needs: &[String]) -> String {
    let mut lines = String::new();

    for (number, library) in needs.iter().enumerate() {
        lines.push_str(&format!(
            "need_{number} :: #library,link_always \"{}\";\n",
            quoted(library)
        ));
    }

    if lines.is_empty() {
        return lines;
    }

    format!("\n#scope_file\n\n{lines}")
}

/// Writes `module.jai`, the modules without a group, the helpers and the licenses.
fn finish(
    resolved: &Resolved,
    source: &Fetched,
    staging: &Path,
    needs: &[String],
) -> Result<(), String> {
    let write = |name: &str, text: &str| {
        let path = staging.join(name);

        std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))
    };

    for (name, text) in &resolved.helpers {
        write(name, text)?;
    }

    let optional: Vec<(String, &str)> = resolved.bindings.optional_files().collect();
    // The text of a module without the file `left_out`, whose files are at `above`.
    let module = |left_out: &str, above: &str| {
        // A library that only the group left out uses is not linked.
        let unused = resolved
            .bindings
            .groups
            .iter()
            .filter(|group| group.name == left_out)
            .flat_map(|group| &group.dependencies);
        let needs: Vec<String> = needs
            .iter()
            .filter(|need| {
                !unused
                    .clone()
                    .any(|name| need.ends_with(&format!("lib{name}")))
            })
            .cloned()
            .collect();
        let files = std::iter::once("declarations.jai".to_string())
            .chain(
                optional
                    .iter()
                    .filter(|(file, _)| file != left_out)
                    .map(|(file, _)| format!("{file}.jai")),
            )
            .chain(resolved.helpers.iter().map(|(name, _)| name.clone()));
        let loads: String = files
            .map(|file| format!("#load \"{above}{file}\";\n"))
            .collect();

        format!(
            "{} from its recipe. Do not edit.\n\n{loads}{}",
            header(&resolved.name, &resolved.version),
            links(&needs)
        )
    };

    write("module.jai", &module("", ""))?;

    for (file, without) in &optional {
        std::fs::create_dir_all(staging.join(without))
            .map_err(|e| format!("{}: {e}", staging.display()))?;
        write(&format!("{without}/module.jai"), &module(file, "../"))?;
    }

    for license in &resolved.source.license {
        let from = source.tree.join(license);
        let to = staging.join(license.replace('/', "-"));

        std::fs::copy(&from, to).map_err(|e| format!("{}: {e}", from.display()))?;
    }

    if let Some(folder) = &source.crates {
        let from = folder.join(prebuilt::CRATES);

        std::fs::copy(&from, staging.join(prebuilt::CRATES))
            .map_err(|e| format!("{}: {e}", from.display()))?;
    }

    let mut gathered = Vec::new();

    if !resolved.source.notices.is_empty() {
        gathered.push(notices::gather(&source.tree, &resolved.source.notices)?);
    }

    for other in &resolved.sources {
        let tree = source.place(&format!("@{}", other.name));

        for license in &other.license {
            let from = tree.join(license);
            let to = staging.join(format!("{}-{}", other.name, license.replace('/', "-")));

            std::fs::copy(&from, to).map_err(|e| format!("{}: {e}", from.display()))?;
        }

        if !other.notices.is_empty() {
            gathered.push(notices::gather(&tree, &other.notices)?);
        }
    }

    if !gathered.is_empty() {
        write(notices::FILE, &gathered.join("\n"))?;
    }

    Ok(())
}

#[cfg(all(test, unix))]
mod tests {
    use test_support::TempDir;

    use super::*;

    #[test]
    fn an_extra_source_is_patched_in_a_copy() {
        let dir = TempDir::new("recipe-extra-patched");

        dir.write("more/more.h", "int old;\n");
        let cache = Cache::new(dir.path().join("cache"));
        let text = crate::recipe::tests::SMALL.replace(
            "[build]",
            &format!(
                "[sources.more]\nversion = \"1\"\nurl = \"https://example.com/more.tar.gz\"\nroot = \"more\"\n\
                 sha256 = \"{}\"\nlicense = [\"LICENSE\"]\npatches = [\"more.patch\"]\n\n[build]",
                "a".repeat(64)
            ),
        );
        let patch = "Why.\n--- a/more.h\n+++ b/more.h\n@@ -1 +1 @@\n-int old;\n+int new;\n";
        let recipe = Recipe::parse("small", &text, &[("more.patch", patch)]).unwrap();
        let resolved = recipe.resolve("1.0", System::Linux).unwrap();
        let fetched = dir.path().join("more");
        let mut source = Fetched {
            tree: dir.path().to_path_buf(),
            sha256: "b".repeat(64),
            others: vec![("more".into(), fetched.clone())],
            crates: None,
        };

        cache.patch_others(&resolved, &mut source).unwrap();

        let read = |tree: &Path| std::fs::read_to_string(tree.join("more.h")).unwrap();

        assert_eq!(read(&source.others[0].1), "int new;\n");
        assert_eq!(read(&fetched), "int old;\n");
    }

    #[test]
    fn a_copy_leaves_out_a_link_that_leads_nowhere() {
        let dir = TempDir::new("recipe-copy");
        let (from, to) = (dir.path().join("from"), dir.path().join("to"));

        std::fs::create_dir(&from).unwrap();
        std::fs::write(from.join("a.c"), "a").unwrap();
        std::os::unix::fs::symlink("Versions/Current/Headers", from.join("Headers")).unwrap();
        copy_tree(&from, &to).unwrap();

        assert!(to.join("a.c").is_file());
        assert!(!to.join("Headers").exists());
    }
}
