//! Recipes: a C library described as data, so that any version of it can be fetched, bound and
//! built on the user's machine (docs/tools/recipes.md).
//!
//! [`Recipe::resolve`] gives the options of one version on one system, [`Cache::fetch`] downloads
//! its source, and [`Cache::build`] generates the declarations with the compiled generator and
//! compiles the library. Only `fetch` uses the network.
//!
//! ```no_run
//! use jacket_dep::recipe::{Cache, Recipe, System, Tools};
//! use jaic::target::Target;
//!
//! # fn main() -> Result<(), String> {
//! let recipe = Recipe::shipped("lz4")?;
//! let cache = Cache::user()?;
//!
//! cache.fetch(&recipe.resolve("1.11.1", System::host())?, None)?;
//! let built = cache.build(
//!     &recipe,
//!     "1.11.1",
//!     None,
//!     &Tools::new("/opt/jacket/jaibindgen".into()),
//!     Target::host(),
//!     &[],
//! )?;
//! println!("{}", built.dir.join("module.jai").display());
//! # Ok(())
//! # }
//! ```
mod build;
mod cmake;
mod compile;
mod exports;
mod fetch;
pub mod format;
mod needs;
mod notices;
mod packages;
mod patch;
mod target;
use std::collections::BTreeMap;
use std::path::Path;

pub use build::{Built, KeyInputs, Needed, Tools};
pub(crate) use build::{find_libclang, holds};
pub use fetch::{Cache, Fetched};
use format::{Bindings, Build, Extra, Pin, Source, SourceKind};
use jacket_config::version::{Range, Scheme, Version, parse_range, parse_tag};
pub use needs::{Chosen, order};
use serde::{Deserialize, Serialize};
pub(crate) use target::{host, system_of};
use toml::{Table, Value};

use crate::dep::types::CommitId;

/// A shipped recipe: its name, its text and the helper files beside it, as (name, text).
type Shipped = (
    &'static str,
    &'static str,
    &'static [(&'static str, &'static str)],
);

/// The recipes jacket ships.
const SHIPPED: &[Shipped] = &[
    (
        "basis-universal",
        include_str!("../../../../tools/bindings/recipes/basis-universal.toml"),
        &[],
    ),
    (
        "box2d",
        include_str!("../../../../tools/bindings/recipes/box2d.toml"),
        &[],
    ),
    (
        "box3d",
        include_str!("../../../../tools/bindings/recipes/box3d.toml"),
        &[],
    ),
    (
        "cgltf",
        include_str!("../../../../tools/bindings/recipes/cgltf.toml"),
        &[(
            "cgltf.c",
            include_str!("../../../../tools/bindings/recipes/cgltf.c"),
        )],
    ),
    (
        "curl",
        include_str!("../../../../tools/bindings/recipes/curl.toml"),
        &[(
            "system.h",
            include_str!("../../../../tools/bindings/recipes/curl/system.h"),
        )],
    ),
    (
        "enet",
        include_str!("../../../../tools/bindings/recipes/enet.toml"),
        &[],
    ),
    (
        "evdev",
        include_str!("../../../../tools/bindings/recipes/evdev.toml"),
        &[(
            "system.h",
            include_str!("../../../../tools/bindings/recipes/evdev/system.h"),
        )],
    ),
    (
        "freetype",
        include_str!("../../../../tools/bindings/recipes/freetype.toml"),
        &[],
    ),
    (
        "glfw",
        include_str!("../../../../tools/bindings/recipes/glfw.toml"),
        &[(
            "glfw.cmake",
            include_str!("../../../../tools/bindings/recipes/glfw.cmake"),
        )],
    ),
    (
        "harfbuzz",
        include_str!("../../../../tools/bindings/recipes/harfbuzz.toml"),
        &[],
    ),
    (
        "imgui",
        include_str!("../../../../tools/bindings/recipes/imgui.toml"),
        &[],
    ),
    (
        "ktx",
        include_str!("../../../../tools/bindings/recipes/ktx.toml"),
        &[(
            "ktx.version-header.patch",
            include_str!("../../../../tools/bindings/recipes/ktx/ktx.version-header.patch"),
        )],
    ),
    (
        "lua",
        include_str!("../../../../tools/bindings/recipes/lua.toml"),
        &[],
    ),
    (
        "lz4",
        include_str!("../../../../tools/bindings/recipes/lz4.toml"),
        &[],
    ),
    (
        "mbedtls",
        include_str!("../../../../tools/bindings/recipes/mbedtls.toml"),
        &[
            (
                "explicit-curves.patch",
                include_str!("../../../../tools/bindings/recipes/mbedtls/explicit-curves.patch"),
            ),
            (
                "jai_mbedtls.c",
                include_str!("../../../../tools/bindings/recipes/mbedtls/jai_mbedtls.c"),
            ),
            (
                "jai_mbedtls.h",
                include_str!("../../../../tools/bindings/recipes/mbedtls/jai_mbedtls.h"),
            ),
            (
                "jai_mbedtls_config.h",
                include_str!("../../../../tools/bindings/recipes/mbedtls/jai_mbedtls_config.h"),
            ),
            (
                "threading_alt.h",
                include_str!("../../../../tools/bindings/recipes/mbedtls/threading_alt.h"),
            ),
        ],
    ),
    (
        "meshoptimizer",
        include_str!("../../../../tools/bindings/recipes/meshoptimizer.toml"),
        &[(
            "meshoptimizer.new.cpp",
            include_str!("../../../../tools/bindings/recipes/meshoptimizer.new.cpp"),
        )],
    ),
    (
        "metal",
        include_str!("../../../../tools/bindings/recipes/metal.toml"),
        &[(
            "metal.system.h",
            include_str!("../../../../tools/bindings/recipes/metal.system.h"),
        )],
    ),
    (
        "mimalloc",
        include_str!("../../../../tools/bindings/recipes/mimalloc.toml"),
        &[],
    ),
    (
        "miniaudio",
        include_str!("../../../../tools/bindings/recipes/miniaudio.toml"),
        &[],
    ),
    (
        "mojoshader",
        include_str!("../../../../tools/bindings/recipes/mojoshader.toml"),
        &[],
    ),
    (
        "ogg",
        include_str!("../../../../tools/bindings/recipes/ogg.toml"),
        &[(
            "ogg.types.patch",
            include_str!("../../../../tools/bindings/recipes/ogg.types.patch"),
        )],
    ),
    (
        "openxr",
        include_str!("../../../../tools/bindings/recipes/openxr.toml"),
        &[],
    ),
    (
        "opus",
        include_str!("../../../../tools/bindings/recipes/opus.toml"),
        &[(
            "opus.cmake",
            include_str!("../../../../tools/bindings/recipes/opus.cmake"),
        )],
    ),
    (
        "pl_mpeg",
        include_str!("../../../../tools/bindings/recipes/pl_mpeg.toml"),
        &[(
            "pl_mpeg.c",
            include_str!("../../../../tools/bindings/recipes/pl_mpeg.c"),
        )],
    ),
    (
        "raygui",
        include_str!("../../../../tools/bindings/recipes/raygui.toml"),
        &[(
            "raygui.c",
            include_str!("../../../../tools/bindings/recipes/raygui.c"),
        )],
    ),
    (
        "raylib",
        include_str!("../../../../tools/bindings/recipes/raylib.toml"),
        &[],
    ),
    (
        "renderdoc",
        include_str!("../../../../tools/bindings/recipes/renderdoc.toml"),
        &[],
    ),
    (
        "rpmalloc2",
        include_str!("../../../../tools/bindings/recipes/rpmalloc2.toml"),
        &[
            (
                "first-class-heaps.patch",
                include_str!(
                    "../../../../tools/bindings/recipes/rpmalloc2/first-class-heaps.patch"
                ),
            ),
            (
                "symbols.h",
                include_str!("../../../../tools/bindings/recipes/rpmalloc2/symbols.h"),
            ),
        ],
    ),
    (
        "sdl3",
        include_str!("../../../../tools/bindings/recipes/sdl3.toml"),
        &[
            (
                "sdl3.cmake",
                include_str!("../../../../tools/bindings/recipes/sdl3.cmake"),
            ),
            (
                "sdl3.helpers.jai",
                include_str!("../../../../tools/bindings/recipes/sdl3.helpers.jai"),
            ),
            (
                "sdl3.linux.jai",
                include_str!("../../../../tools/bindings/recipes/sdl3.linux.jai"),
            ),
            (
                "sdl3.macos.jai",
                include_str!("../../../../tools/bindings/recipes/sdl3.macos.jai"),
            ),
            (
                "sdl3.macros.c",
                include_str!("../../../../tools/bindings/recipes/sdl3.macros.c"),
            ),
            (
                "sdl3.windows.jai",
                include_str!("../../../../tools/bindings/recipes/sdl3.windows.jai"),
            ),
        ],
    ),
    (
        "sokol",
        include_str!("../../../../tools/bindings/recipes/sokol.toml"),
        &[(
            "sokol.c",
            include_str!("../../../../tools/bindings/recipes/sokol/sokol.c"),
        )],
    ),
    (
        "spirv-cross",
        include_str!("../../../../tools/bindings/recipes/spirv-cross.toml"),
        &[],
    ),
    (
        "spirv-reflect",
        include_str!("../../../../tools/bindings/recipes/spirv-reflect.toml"),
        &[],
    ),
    (
        "sqlite",
        include_str!("../../../../tools/bindings/recipes/sqlite.toml"),
        &[],
    ),
    (
        "stb",
        include_str!("../../../../tools/bindings/recipes/stb.toml"),
        &[(
            "stb.c",
            include_str!("../../../../tools/bindings/recipes/stb/stb.c"),
        )],
    ),
    (
        "stb_image",
        include_str!("../../../../tools/bindings/recipes/stb_image.toml"),
        &[(
            "stb_image.c",
            include_str!("../../../../tools/bindings/recipes/stb_image.c"),
        )],
    ),
    (
        "stb_image_resize",
        include_str!("../../../../tools/bindings/recipes/stb_image_resize.toml"),
        &[(
            "stb_image_resize.c",
            include_str!("../../../../tools/bindings/recipes/stb_image_resize.c"),
        )],
    ),
    (
        "stb_image_write",
        include_str!("../../../../tools/bindings/recipes/stb_image_write.toml"),
        &[(
            "stb_image_write.c",
            include_str!("../../../../tools/bindings/recipes/stb_image_write.c"),
        )],
    ),
    (
        "stb_vorbis",
        include_str!("../../../../tools/bindings/recipes/stb_vorbis.toml"),
        &[],
    ),
    (
        "tracy",
        include_str!("../../../../tools/bindings/recipes/tracy.toml"),
        &[],
    ),
    (
        "ufbx",
        include_str!("../../../../tools/bindings/recipes/ufbx.toml"),
        &[],
    ),
    (
        "vma",
        include_str!("../../../../tools/bindings/recipes/vma.toml"),
        &[(
            "vma.cpp",
            include_str!("../../../../tools/bindings/recipes/vma.cpp"),
        )],
    ),
    (
        "vorbis",
        include_str!("../../../../tools/bindings/recipes/vorbis.toml"),
        &[],
    ),
    (
        "vulkan",
        include_str!("../../../../tools/bindings/recipes/vulkan.toml"),
        &[(
            "system.h",
            include_str!("../../../../tools/bindings/recipes/vulkan/system.h"),
        )],
    ),
    (
        "xxhash",
        include_str!("../../../../tools/bindings/recipes/xxhash.toml"),
        &[(
            "xxhash.msvc.patch",
            include_str!("../../../../tools/bindings/recipes/xxhash.msvc.patch"),
        )],
    ),
    (
        "zstd",
        include_str!("../../../../tools/bindings/recipes/zstd.toml"),
        &[],
    ),
];

/// A system a recipe has options for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum System {
    Macos,
    Linux,
    Windows,
    Ios,
    Android,
    Wasm,
}

impl System {
    const ALL: [System; 6] = [
        System::Macos,
        System::Linux,
        System::Windows,
        System::Ios,
        System::Android,
        System::Wasm,
    ];

    /// The system jacket runs on.
    #[must_use]
    pub fn host() -> System {
        if cfg!(target_os = "macos") {
            System::Macos
        } else if cfg!(windows) {
            System::Windows
        } else {
            System::Linux
        }
    }

    /// The name of its table in a recipe.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            System::Macos => "macos",
            System::Linux => "linux",
            System::Windows => "windows",
            System::Ios => "ios",
            System::Android => "android",
            System::Wasm => "wasm",
        }
    }
}

/// The top level of a recipe file.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    /// One line on what the library does, for `jacket dep search`.
    #[serde(default)]
    description: String,
    /// The `<Name>` of `Extensions/Bindings/<Name>`, the import of the built module.
    module: String,
    /// The version jacket ships, which an entry with no version means.
    #[serde(default)]
    default: String,
    /// The systems its library builds for.
    #[serde(default = "desktop")]
    systems: Vec<String>,
    source: Table,
    #[serde(default)]
    sources: Table,
    /// The recipes the library is built with, each with the versions it takes.
    #[serde(default)]
    dependencies: Table,
    #[serde(default)]
    versions: Table,
    #[serde(default)]
    bindings: Table,
    #[serde(default)]
    build: Table,
    #[serde(default)]
    when: Vec<When>,
    /// What to install for a system header, by the header.
    #[serde(default)]
    packages: BTreeMap<String, packages::Packages>,
}

/// What a recipe with no `systems` builds for.
fn desktop() -> Vec<String> {
    [System::Macos, System::Linux, System::Windows]
        .map(|system| system.name().to_string())
        .to_vec()
}

/// `[[when]]`: values that replace the recipe's for the versions in a range.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct When {
    versions: String,
    #[serde(default)]
    source: Table,
    #[serde(default)]
    sources: Table,
    #[serde(default)]
    dependencies: Table,
    #[serde(default)]
    bindings: Table,
    #[serde(default)]
    build: Table,
}

/// One library's recipe.
#[derive(Debug)]
pub struct Recipe {
    name: String,
    file: File,
    helpers: Vec<(String, String)>,
    pins: BTreeMap<String, Pin>,
}

/// What a recipe says about one version on one system.
#[derive(Debug, Serialize)]
pub struct Resolved {
    pub name: String,
    pub module: String,
    pub version: String,
    pub tag: String,
    pub url: String,
    pub root: String,
    /// The hash of the source archive, when the version is one the recipe was tested with.
    pub sha256: Option<String>,
    pub source: Source,
    /// The other archives, `[sources]`.
    pub sources: Vec<Extra>,
    /// The recipes of `[dependencies]`, each with the range of versions it takes.
    pub dependencies: BTreeMap<String, String>,
    pub bindings: Bindings,
    pub build: Build,
    /// The helper files `bindings.helpers` names, as (name, text).
    pub helpers: Vec<(String, String)>,
    /// The files beside the recipe that the build reads, then the `CMake` script, as (name, text).
    pub files: Vec<(String, String)>,
    /// The files `source.patches` names, as (name, text).
    pub patches: Vec<(String, String)>,
    /// The headers that stand for the target's own, as (name, text); empty when those are read.
    pub system_headers: Vec<(String, String)>,
    /// `[packages]`, which only an error reads.
    #[serde(skip)]
    pub packages: BTreeMap<String, packages::Packages>,
}

impl Resolved {
    /// Whether the library is compiled from C++, or has the unit for a C++ header's inline functions.
    pub(super) fn has_cxx(&self) -> bool {
        self.bindings.cplusplus || self.build.units.iter().any(|unit| compile::is_cxx(unit))
    }

    /// Whether the declarations bind a library of the target's system, so nothing is compiled.
    #[must_use]
    pub fn binds_system_library(&self) -> bool {
        !self.bindings.system_library.is_empty()
    }

    /// Whether there is no library at all: the headers declare types, and the program gets the
    /// functions while it runs.
    #[must_use]
    pub fn binds_types_only(&self) -> bool {
        self.bindings.library.is_empty()
    }
}

impl Recipe {
    /// Reads the recipe `text` of the library `name`, with the helper files that are beside it.
    /// An unknown key anywhere in it is an error, whatever version or system would read it.
    /// `\r\n` counts as `\n`, so a recipe writes the same declarations from every checkout.
    ///
    /// ```
    /// use jacket_dep::recipe::Recipe;
    ///
    /// let error = Recipe::parse("x", "module = \"X\"\n[source]\ntags = 1", &[])
    ///     .err()
    ///     .unwrap();
    /// assert!(error.contains("`tags`"));
    /// ```
    pub fn parse(name: &str, text: &str, helpers: &[(&str, &str)]) -> Result<Recipe, String> {
        let unix = |text: &str| text.replace("\r\n", "\n");
        let file: File =
            toml::from_str(&unix(text)).map_err(|e| format!("recipe `{name}`: {e}"))?;
        let pins = pins(name, &file.versions)?;
        let recipe = Recipe {
            name: name.to_string(),
            pins,
            file,
            helpers: helpers
                .iter()
                .map(|(name, text)| ((*name).to_string(), unix(text)))
                .collect(),
        };

        let module = &recipe.file.module;

        if !module.starts_with(|c: char| c.is_ascii_alphabetic())
            || !module
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_')
        {
            return Err(format!("recipe `{name}`: `{module}` is not a module name"));
        }

        if let Some(unknown) = recipe
            .file
            .systems
            .iter()
            .find(|wanted| System::ALL.iter().all(|system| system.name() != *wanted))
        {
            return Err(format!("recipe `{name}`: `{unknown}` is not a system"));
        }

        for system in System::ALL {
            let none = std::iter::once(None);

            for when in none.chain(recipe.file.when.iter().map(Some)) {
                recipe.options(when.into_iter(), system).map_err(|e| {
                    let range = when.map_or(String::new(), |w| format!(" for `{}`", w.versions));
                    format!("recipe `{name}`{range} on {}: {e}", system.name())
                })?;
            }
        }

        recipe.check_pins()?;

        Ok(recipe)
    }

    /// Each pinned archive has a URL and a root, from its own entry or `[source]`, and the tag or the commit it is
    /// a copy of.
    fn check_pins(&self) -> Result<(), String> {
        let name = &self.name;

        for system in System::ALL {
            for (version, pin) in &self.pins {
                let resolved = self.resolve(version, system)?;

                if resolved.source.kind != SourceKind::Archive {
                    continue;
                }

                for (key, value) in [("url", &resolved.url), ("root", &resolved.root)] {
                    if value.is_empty() {
                        return Err(format!(
                            "recipe `{name}`: version {version} has no `{key}`, and `[source]` \
                             gives none"
                        ));
                    }
                }

                if pin.commit.is_empty() && resolved.tag.is_empty() {
                    return Err(format!(
                        "recipe `{name}`: version {version} has no `commit`, and `[source]` has no `tag`"
                    ));
                }
            }
        }

        Ok(())
    }

    /// The recipe of `name`: one of the folder `JACKET_RECIPES` names, else the shipped one.
    pub fn find(name: &str) -> Result<Recipe, String> {
        if let Some(folder) = jacket_config::env::RECIPES.non_empty() {
            let file = Path::new(&folder).join(format!("{name}.toml"));

            match std::fs::read_to_string(&file) {
                Ok(text) => {
                    let helpers = files_beside(Path::new(&folder), name)?;
                    let helpers: Vec<(&str, &str)> = helpers
                        .iter()
                        .map(|(name, text)| (name.as_str(), text.as_str()))
                        .collect();

                    return Recipe::parse(name, &text, &helpers);
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(format!("{}: {e}", file.display())),
            }
        }

        Recipe::shipped(name)
    }

    /// Every recipe there is, by name.
    pub fn all() -> Result<Vec<Recipe>, String> {
        let mut names: std::collections::BTreeSet<String> =
            Recipe::shipped_names().map(str::to_string).collect();

        if let Some(folder) = jacket_config::env::RECIPES.non_empty() {
            let entries = std::fs::read_dir(&folder)
                .map_err(|e| format!("{}: {e}", folder.to_string_lossy()))?;

            for entry in entries.flatten() {
                let path = entry.path();

                if path.extension().is_some_and(|e| e == "toml")
                    && let Some(name) = path.file_stem().and_then(|n| n.to_str())
                {
                    names.insert(name.to_string());
                }
            }
        }

        names.iter().map(|name| Recipe::find(name)).collect()
    }

    /// The version jacket ships.
    #[must_use]
    pub fn shipped_version(&self) -> &str {
        &self.file.default
    }

    /// The git repository whose tags are the releases.
    #[must_use]
    pub fn repository(&self) -> Option<&str> {
        self.file.source.get("repository").and_then(Value::as_str)
    }

    /// The version the upstream tag `tag` releases; `None` for a tag that is not a release. A
    /// version of [`Recipe::commits`], which has no tag, stands for its own.
    ///
    /// ```
    /// use jacket_dep::recipe::Recipe;
    ///
    /// let raylib = Recipe::shipped("raylib").unwrap();
    ///
    /// assert_eq!(raylib.version_of_tag("5.5").as_deref(), Some("5.5"));
    /// assert_eq!(raylib.version_of_tag("nightly"), None);
    /// ```
    #[must_use]
    pub fn version_of_tag(&self, tag: &str) -> Option<String> {
        if self.commits().any(|(version, _)| version == tag) {
            return Some(tag.to_string());
        }

        let system = System::host();

        std::iter::once(None)
            .chain(self.file.when.iter().map(Some))
            .find_map(|when| {
                let source = self.options(when.into_iter(), system).ok()?.source;
                let (prefix, rest) = source.tag.split_once("{version}")?;
                let tail = tag.strip_prefix(prefix)?;
                // A tag can write the version twice; `resolve` below checks the whole of it.
                let numbers = match rest.split_once("{version}") {
                    Some((between, _)) if !between.is_empty() => tail.split_once(between)?.0,
                    _ => tail.strip_suffix(rest)?,
                };
                let version = if source.separator.is_empty() {
                    numbers.to_string()
                } else {
                    numbers.replace(&source.separator, ".")
                };

                if !version.starts_with(|c: char| c.is_ascii_digit()) {
                    return None;
                }

                (self.resolve(&version, system).ok()?.tag == tag).then_some(version)
            })
    }

    /// The names of the recipes jacket ships.
    pub fn shipped_names() -> impl Iterator<Item = &'static str> {
        SHIPPED.iter().map(|(name, ..)| *name)
    }

    /// The recipe jacket ships for `name`.
    pub fn shipped(name: &str) -> Result<Recipe, String> {
        let (name, text, helpers) = SHIPPED
            .iter()
            .find(|(known, ..)| *known == name)
            .ok_or_else(|| {
                let known: Vec<&str> = Recipe::shipped_names().collect();
                format!("no recipe `{name}`; the recipes are {}", known.join(", "))
            })?;

        Recipe::parse(name, text, helpers)
    }

    /// The library's name, as a `[dependencies]` entry writes it.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// What a program imports: `Extensions/Bindings/<Name>`.
    #[must_use]
    pub fn import(&self) -> String {
        format!("Extensions/Bindings/{}", self.file.module)
    }

    /// Refuses a system the recipe's library does not build for.
    pub(crate) fn builds_for(&self, system: System) -> Result<(), String> {
        if self.file.systems.iter().any(|s| s == system.name()) {
            return Ok(());
        }

        Err(format!(
            "the {} recipe does not build for {}; it builds for {}",
            self.name,
            system.name(),
            self.file.systems.join(", ")
        ))
    }

    /// One line on what the library does.
    #[must_use]
    pub fn description(&self) -> &str {
        &self.file.description
    }

    /// The versions the recipe pins the source hash of, with the hash.
    pub fn tested(&self) -> impl Iterator<Item = (&str, &str)> {
        self.pins
            .iter()
            .map(|(version, pin)| (version.as_str(), pin.sha256.as_str()))
    }

    /// The versions that are commits no tag names, with the commit.
    pub fn commits(&self) -> impl Iterator<Item = (&str, &str)> {
        self.pins
            .iter()
            .filter(|(_, pin)| !pin.commit.is_empty())
            .map(|(version, pin)| (version.as_str(), pin.commit.as_str()))
    }

    /// The release whose options `version` has. A range leaves pre-releases out, but a listed
    /// commit has what its next patch will have.
    fn release_of(&self, version: &str) -> Result<Version, String> {
        let release = match version.split_once('-') {
            Some((next, _)) if self.commits().any(|(listed, _)| listed == version) => next,
            _ => version,
        };

        self.parse_version(release).ok_or_else(|| {
            let scheme = self.scheme().map_or("version", Scheme::name);

            format!("`{version}` is not a {scheme} version")
        })
    }

    /// Whether `version` is in `range`. A listed commit also counts as the release after it.
    pub fn takes(&self, version: &str, range: &Range) -> Result<bool, String> {
        let named = self.parse_version(version);
        let release = self
            .release_of(version)
            .map_err(|e| format!("recipe `{}`: {e}", self.name))?;

        Ok(range.matches(&release) || named.is_some_and(|named| range.matches(&named)))
    }

    /// Reads `text` as a range of the library's versions.
    pub fn range(&self, text: &str) -> Result<Range, String> {
        parse_range(self.scheme()?, text)
            .map_err(|e| format!("version `{text}` is not a range: {e}"))
    }

    /// The recipes `version` is built with, each with the range of versions it takes.
    pub fn dependencies(&self, version: &str) -> Result<BTreeMap<String, String>, String> {
        Ok(self.resolve(version, System::host())?.dependencies)
    }

    /// The options of `version`, spelled as upstream writes it, on `system`: the recipe's own,
    /// replaced by each `[[when]]` whose range holds the version, then extended by the system's
    /// tables.
    pub fn resolve(&self, version: &str, system: System) -> Result<Resolved, String> {
        let name = &self.name;
        let plain = |e: String| format!("recipe `{name}`: {e}");
        let scheme = self.scheme().map_err(plain)?;
        let parsed = self.release_of(version).map_err(plain)?;
        let mut matching = Vec::new();

        for when in &self.file.when {
            if parse_range(scheme, &when.versions)
                .map_err(plain)?
                .matches(&parsed)
            {
                matching.push(when);
            }
        }

        let Options {
            source,
            sources,
            dependencies,
            bindings,
            mut build,
        } = self.options(matching.into_iter(), system).map_err(plain)?;
        let numbers = if source.separator.is_empty() {
            version.to_string()
        } else {
            version.replace('.', &source.separator)
        };
        let tag = source.tag.replace("{version}", &numbers);
        let fill = |text: &str| {
            text.replace("{tag}", &tag)
                .replace("{numbers}", &numbers)
                .replace("{version}", version)
        };
        let beside = |wanted: &str| self.beside(wanted).cloned().map_err(plain);

        for define in &mut build.defines {
            *define = fill(define);
        }

        let helpers = bindings
            .helpers
            .iter()
            .map(|name| beside(name))
            .collect::<Result<_, _>>()?;
        let script = build.cmake.as_ref().and_then(|c| c.script.as_deref());
        let files = build
            .beside()
            .chain(script)
            .map(beside)
            .collect::<Result<_, _>>()?;
        let patches = source
            .patches
            .iter()
            .map(|name| beside(name))
            .collect::<Result<_, _>>()?;
        let system_headers = match &bindings.system_headers {
            Some(headers) => {
                let (file, text) = beside(&headers.file)?;
                let include = format!("#include <{file}>\n");

                headers
                    .names
                    .iter()
                    .map(|name| (name.clone(), include.clone()))
                    .chain([(file, text)])
                    .collect()
            }
            None => Vec::new(),
        };

        let pin = self.pins.get(version);
        let chosen = |own: Option<&String>, general: &str| {
            fill(
                own.filter(|own| !own.is_empty())
                    .map_or(general, String::as_str),
            )
        };

        Ok(Resolved {
            name: name.clone(),
            module: self.file.module.clone(),
            version: version.to_string(),
            url: chosen(pin.map(|p| &p.url), &source.url),
            root: chosen(pin.map(|p| &p.root), &source.root),
            sha256: pin.map(|p| p.sha256.clone()),
            tag,
            source,
            sources,
            dependencies,
            bindings,
            build,
            helpers,
            files,
            patches,
            system_headers,
            packages: self.file.packages.clone(),
        })
    }

    /// `version`, spelled as upstream writes it, as its releases order; `None` when it is not one.
    /// A semver release named by one number is the first of that number.
    ///
    /// ```
    /// use jacket_dep::recipe::Recipe;
    ///
    /// let metal = Recipe::shipped("metal").unwrap();
    ///
    /// assert!(metal.parse_version("27") < metal.parse_version("27.0.1"));
    /// assert_eq!(metal.parse_version("latest"), None);
    /// ```
    #[must_use]
    pub fn parse_version(&self, version: &str) -> Option<Version> {
        let scheme = self.scheme().ok()?;

        if scheme == Scheme::Semver && version.bytes().all(|b| b.is_ascii_digit()) {
            return parse_tag(scheme, None, &format!("{version}.0"));
        }

        parse_tag(scheme, None, version)
    }

    /// How its versions order.
    pub fn scheme(&self) -> Result<Scheme, String> {
        match self.file.source.get("scheme").and_then(Value::as_str) {
            Some(name) => Scheme::parse(name),
            None => Ok(Scheme::Semver),
        }
    }

    /// The tables with the overrides of `whens` and the tables of `system` applied.
    fn options<'a>(
        &self,
        whens: impl Iterator<Item = &'a When>,
        system: System,
    ) -> Result<Options, String> {
        let mut source = self.file.source.clone();
        let mut sources = self.file.sources.clone();
        let mut dependencies = self.file.dependencies.clone();
        let mut bindings = self.file.bindings.clone();
        let mut build = self.file.build.clone();

        for when in whens {
            parse_range(self.scheme()?, &when.versions)?;
            replace(&mut source, &when.source);
            replace(&mut sources, &when.sources);
            replace(&mut dependencies, &when.dependencies);
            replace(&mut bindings, &when.bindings);
            replace(&mut build, &when.build);
        }

        for table in [&mut bindings, &mut build] {
            for other in System::ALL {
                let Some(overlay) = table.remove(other.name()) else {
                    continue;
                };
                let Value::Table(overlay) = overlay else {
                    return Err(format!("`{}` is not a table", other.name()));
                };

                if other == system {
                    extend(table, overlay);
                }
            }
        }

        let (source, bindings, build): (Source, Bindings, Build) =
            (typed(source)?, typed(bindings)?, typed(build)?);
        let compiles = !build.units.is_empty()
            || !build.sources.is_empty()
            || build.cmake.is_some()
            || !bindings.wrapper_prefix.is_empty();

        if compiles && !bindings.system_library.is_empty() {
            return Err("a recipe with a `system-library` compiles nothing".into());
        }

        if bindings.library.is_empty() == (compiles || !bindings.system_library.is_empty()) {
            return Err(
                "`bindings.library` names what is compiled or the `system-library`, and a recipe \
                 with neither binds types only and names none"
                    .into(),
            );
        }

        let sources = extras(&sources)?;
        let dependencies: BTreeMap<String, String> = typed(dependencies)?;

        self.check_dependencies(&dependencies, &sources, &build)?;
        check_paths(&sources, &dependencies, &bindings, &build)?;

        check_exports(&build)?;
        check_groups(&bindings)?;

        if build.cmake.is_some() && !(build.headers.is_empty() && build.forced_includes.is_empty())
        {
            return Err(
                "`headers` and `forced-includes` are for `units`: a CMake `script` sets them for \
                 its targets"
                    .into(),
            );
        }

        let script = build.cmake.as_ref().and_then(|c| c.script.as_deref());
        let headers = bindings.system_headers.as_ref().map(|h| h.file.as_str());

        for wanted in bindings
            .helpers
            .iter()
            .chain(&source.patches)
            .map(String::as_str)
            .chain(build.beside())
            .chain(script)
            .chain(headers)
        {
            self.beside(wanted)?;
        }

        Ok(Options {
            source,
            sources,
            dependencies,
            bindings,
            build,
        })
    }

    fn check_dependencies(
        &self,
        dependencies: &BTreeMap<String, String>,
        sources: &[Extra],
        build: &Build,
    ) -> Result<(), String> {
        for name in dependencies.keys() {
            if *name == self.name {
                return Err("`[dependencies]` names the recipe itself".into());
            }

            if OWN_PINS.contains(&name.as_str()) || sources.iter().any(|s| s.name == *name) {
                return Err(format!(
                    "`@{name}/` would name both a dependency and another source"
                ));
            }
        }

        if build.cmake.is_some() && !dependencies.is_empty() {
            return Err(
                "`[dependencies]` is for `units`: a CMake build is not told where they are".into(),
            );
        }

        Ok(())
    }

    /// The file `wanted` that is beside the recipe, as (name, text).
    fn beside(&self, wanted: &str) -> Result<&(String, String), String> {
        self.helpers
            .iter()
            .find(|(name, _)| name == wanted)
            .ok_or_else(|| format!("`{wanted}` is not beside it"))
    }
}

/// What [`Recipe::options`] reads.
struct Options {
    source: Source,
    sources: Vec<Extra>,
    dependencies: BTreeMap<String, String>,
    bindings: Bindings,
    build: Build,
}

/// The pins of the generator that `[sources]` cannot take.
const OWN_PINS: [&str; 3] = ["source", "recipe", "sdk"];

/// `[sources]`, in name order, each complete.
fn extras(tables: &Table) -> Result<Vec<Extra>, String> {
    let mut found = Vec::new();

    for (name, value) in tables {
        let plain = |e: String| format!("source `{name}`: {e}");

        if OWN_PINS.contains(&name.as_str())
            || !name
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        {
            return Err(plain(
                "a name is lower-case letters, digits and `-`, and not `source`, `recipe` or `sdk`"
                    .into(),
            ));
        }

        let Value::Table(table) = value else {
            return Err(plain("not a table".into()));
        };
        let mut extra: Extra = typed(table.clone()).map_err(plain)?;

        extra.name.clone_from(name);

        for (key, value) in [
            ("version", &extra.version),
            ("url", &extra.url),
            ("root", &extra.root),
        ] {
            if value.is_empty() {
                return Err(plain(format!("has no `{key}`")));
            }
        }

        if !is_sha256(&extra.sha256) {
            return Err(plain("`sha256` is not 64 hexadecimal digits".into()));
        }

        if extra.license.is_empty() {
            return Err(plain("has no `license`".into()));
        }

        extra.url = extra.url.replace("{version}", &extra.version);
        extra.root = extra.root.replace("{version}", &extra.version);
        found.push(extra);
    }

    Ok(found)
}

/// Each group of declarations has a file and a module of its own, and declarations in it.
fn check_groups(bindings: &Bindings) -> Result<(), String> {
    let groups = &bindings.groups;

    for (place, group) in groups.iter().enumerate() {
        let name = &group.name;
        let word = |text: &str, first: fn(char) -> bool| {
            text.starts_with(first) && text.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        };

        if !word(name, |c| c.is_ascii_lowercase()) || ["declarations", "module"].contains(&&**name)
        {
            return Err(format!(
                "`{name}` in `bindings.groups` names a file, `prototypes` for `prototypes.jai`: \
                 letters, digits and `_`, and not `declarations` or `module`"
            ));
        }

        if !word(&group.without, |c| c.is_ascii_uppercase()) {
            return Err(format!(
                "the group `{name}` needs `without`, the name of the module that leaves it out, \
                 as `No_Prototypes`"
            ));
        }

        if let Some(same) = groups[..place]
            .iter()
            .find(|other| other.name == *name || other.without == group.without)
        {
            return Err(format!(
                "the groups `{}` and `{name}` share a name",
                same.name
            ));
        }

        if !(group.functions || group.unlocated_functions)
            && group.names.is_empty()
            && group.paths.is_empty()
        {
            return Err(format!(
                "the group `{name}` selects nothing: it needs `functions`, `names` or `paths`"
            ));
        }
    }

    // Each is written with every group's declarations, so a program would have it twice.
    let once = [
        ("exported", !bindings.exported.is_empty()),
        ("record-aliases", !bindings.record_aliases.is_empty()),
        ("record-constants", !bindings.record_constants.is_empty()),
        ("wrapper-prefix", !bindings.wrapper_prefix.is_empty()),
    ];

    match once.iter().find(|(_, set)| *set) {
        Some((key, _)) if !groups.is_empty() => {
            Err(format!("`{key}` does not work with `bindings.groups`"))
        }
        _ => Ok(()),
    }
}

/// `build.exports` holds prefixes of C names, for a library jacket compiles itself.
fn check_exports(build: &Build) -> Result<(), String> {
    if !build.exports.is_empty() && build.cmake.is_some() {
        return Err(
            "`exports` is for `units`: CMake's own build says what a library exports".into(),
        );
    }

    for prefix in &build.exports {
        if prefix.is_empty()
            || !prefix
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_')
        {
            return Err(format!(
                "`exports` holds name prefixes such as `cgltf_`, not `{prefix}`"
            ));
        }
    }

    Ok(())
}

/// Every `@<name>/` path names a source or a dependency of the recipe's, and a bound header of
/// `@recipe/` is one that the build writes out.
fn check_paths(
    sources: &[Extra],
    dependencies: &BTreeMap<String, String>,
    bindings: &Bindings,
    build: &Build,
) -> Result<(), String> {
    let mut own = Vec::new();
    let mut headers = Vec::new();

    for header in &bindings.headers {
        match header.strip_prefix("@recipe/") {
            Some(name) => own.push(name),
            None => headers.push(header),
        }
    }

    if let Some(name) = own
        .iter()
        .find(|name| !build.headers.iter().any(|header| header == *name))
    {
        return Err(format!(
            "`@recipe/{name}` is in `bindings.headers` and not in `build.headers`"
        ));
    }

    let paths = headers
        .into_iter()
        .chain(&bindings.includes)
        .chain(&bindings.system_includes)
        .chain(&bindings.record_constants)
        .chain(
            build
                .units
                .iter()
                .filter(|unit| !unit.starts_with("@recipe/")),
        )
        .chain(&build.include);

    for path in paths {
        let Some(rest) = path.strip_prefix('@') else {
            continue;
        };
        let name = rest.split('/').next().unwrap_or_default();

        if !sources.iter().any(|source| source.name == name) && !dependencies.contains_key(name) {
            return Err(format!(
                "`{path}` names no source of `[sources]` and no recipe of `[dependencies]`"
            ));
        }
    }

    Ok(())
}

fn is_sha256(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| b.is_ascii_hexdigit())
}

/// `[versions]`: each value a hash, or a `Pin`.
fn pins(name: &str, versions: &Table) -> Result<BTreeMap<String, Pin>, String> {
    let mut pins = BTreeMap::new();

    for (version, value) in versions {
        let plain = |e: String| format!("recipe `{name}`: version {version}: {e}");
        let pin = match value {
            Value::String(sha256) => Pin {
                sha256: sha256.clone(),
                ..Pin::default()
            },
            Value::Table(table) => typed::<Pin>(table.clone()).map_err(plain)?,
            _ => return Err(plain("neither a sha256 nor a table".into())),
        };

        if !is_sha256(&pin.sha256) {
            return Err(plain("`sha256` is not 64 hexadecimal digits".into()));
        }

        if !pin.commit.is_empty() {
            CommitId::parse(&pin.commit).map_err(|e| plain(format!("`commit`: {e}")))?;

            let named = version
                .split_once('-')
                .is_some_and(|(_, start)| start.len() >= 7 && pin.commit.starts_with(start));

            if !named {
                return Err(plain(
                    "a version with a `commit` must end in `-` and the first 7 or more digits of it"
                        .into(),
                ));
            }
        }

        pins.insert(version.clone(), pin);
    }

    Ok(pins)
}

/// The files the recipe `name` of a recipe folder can name, as (name, text): Jai helpers, C and
/// C++ sources and headers, `CMake` scripts and patches. A recipe with a folder of its own, called
/// `name`, has them there, and the others have them beside the `.toml`.
fn files_beside(recipes: &Path, name: &str) -> Result<Vec<(String, String)>, String> {
    let own = recipes.join(name);
    let folder = if own.is_dir() {
        own.as_path()
    } else {
        recipes
    };
    let entries = std::fs::read_dir(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    let mut found = Vec::new();

    for path in entries.flatten().map(|entry| entry.path()) {
        if path.extension().is_some_and(|e| {
            ["jai", "c", "cpp", "h", "cmake", "patch"]
                .iter()
                .any(|known| e == *known)
        }) && let Some(name) = path.file_name().and_then(|n| n.to_str())
        {
            let text =
                std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;

            found.push((name.to_string(), text));
        }
    }

    Ok(found)
}

fn typed<T: serde::de::DeserializeOwned>(table: Table) -> Result<T, String> {
    T::deserialize(Value::Table(table)).map_err(|e| e.to_string())
}

/// `[[when]]`: a value replaces the one of the same key, and a table is replaced key by key.
fn replace(base: &mut Table, with: &Table) {
    for (key, value) in with {
        match (base.get_mut(key), value) {
            (Some(Value::Table(base)), Value::Table(value)) => replace(base, value),
            _ => {
                base.insert(key.clone(), value.clone());
            }
        }
    }
}

/// A system's table: lists are added to the end, tables are merged, other values replace.
fn extend(base: &mut Table, with: Table) {
    for (key, value) in with {
        match (base.get_mut(&key), value) {
            (Some(Value::Array(base)), Value::Array(value)) => base.extend(value),
            (Some(Value::Table(base)), Value::Table(value)) => extend(base, value),
            (_, value) => {
                base.insert(key, value);
            }
        }
    }
}

#[cfg(test)]
mod tests;
