//! `[dependencies]` entries and `[resolver]`, the policy `jacket dep` chooses their versions by.
use serde::{Deserialize, Serialize};

/// One `[dependencies]` entry: where the module comes from and what was asked for. The
/// submodule's commit is what builds; this records the request.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub struct Dependency {
    /// `user/repo` (GitHub), `host/path` (HTTPS), or a full URL or `git@...` address.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub git: String,
    /// A library jacket fetches and builds from a recipe, instead of `git`: the entry's own name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bindings: Option<String>,
    /// The version of `bindings` that `version` resolved to, written by `jacket dep`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolved: Option<String>,
    /// The hash of the source archive of `resolved`, which every fetch must match.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    /// A version range (`^1.2`, `>=1.0, <2.0`); the newest allowed tag is pinned.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// An exact tag.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tag: Option<String>,
    /// A commit, for a repository with no usable tags.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rev: Option<String>,
    /// The submodule folder, relative to the project. Default `modules/<name>`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// The folder of the repository that holds `module.jai`. Default: its `[package] module`,
    /// else the root.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub module: Option<String>,
    /// How tags are read: `semver` (default), `calendar` or `integer`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scheme: Option<String>,
    /// A fixed text stripped from tags before they are read (`alpha-`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tag_prefix: Option<String>,
    /// Replaces `[resolver] min_release_age` for this entry (`"0"` waives it and the jitter).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_release_age: Option<String>,
    /// Written by `jacket dep` under `[resolver] dedupe`: another package asks for this one and
    /// it is shared, so it is removed with the last package that needs it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub shared: bool,
    /// `{ workspace = true }`: take this entry from `[workspace.dependencies]`. The other keys
    /// may not be set, except `version`, which narrows the pinned one.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub workspace: bool,
}

/// `[resolver]`: the release-age policy and the experimental shared-dependency mode.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub struct Resolver {
    /// How long ago a version must have been published (`3d`, `12h`, `0`). Default:
    /// [`Resolver::DEFAULT_MIN_RELEASE_AGE`]; `0` turns the policy off, and the jitter with it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_release_age: Option<String>,
    /// Adds a per-version offset in `[0, jitter]` to the age, so a bad release reaches projects
    /// in stages. Default: [`Resolver::DEFAULT_RELEASE_AGE_JITTER`]; ignored when
    /// `min-release-age` is `0`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release_age_jitter: Option<String>,
    /// Random text the jitter is hashed from, written by `jacket dep init` and the first
    /// `jacket dep add`. Without one the jitter is hashed from the package and version alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seed: Option<String>,
    /// Solve every package's ranges together and share one copy per compatible version group (default `true`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dedupe: Option<bool>,
}

impl Resolver {
    /// `min-release-age` when none is set.
    pub const DEFAULT_MIN_RELEASE_AGE: &'static str = "2w";
    /// `release-age-jitter` when none is set.
    pub const DEFAULT_RELEASE_AGE_JITTER: &'static str = "3d";

    /// Whether no key is set.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}
