//! `[[test.setup]]`: a program that makes files tests read.
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// A program that makes files some tests read, which `jacket test` runs when a test that needs
/// them is selected and they are missing (`[[test.setup]]`).
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub struct TestSetup {
    /// What it makes, for messages: `the fixture data`.
    #[serde(default)]
    pub name: String,
    /// The program, relative to the file. A `.py` file runs under `python3`; anything else runs
    /// as it is.
    #[serde(default)]
    pub run: String,
    /// Arguments for it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<String>,
    /// A test needs this when its code (comments left out) contains one of these texts.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mentions: Vec<String>,
    /// A test needs this when its file is below this folder of the standard library.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub below: Option<String>,
    /// What it makes, relative to `root`. A trailing `*` stands for any file name that starts
    /// with the text before it. It has run when all of these exist; an output is also out of
    /// date when `run` changed after it was written, unless `root` is `project`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub outputs: Vec<String>,
    /// Where `outputs` are: `output` (the folder that tools write to and tests read from,
    /// `target/` or `JACKET_OUTPUT_DIR`; the default) or `project` (the folder with this file).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub root: Option<String>,
    /// The test programs read the outputs while they compile (`#insert #run`), so it runs
    /// before they are built instead of after.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub before_build: bool,
    /// The outputs describe the machine that made them (its processor), so `run` runs before every
    /// run that needs them: a `target/` or checkout taken to another machine holds the old one's.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub every_run: bool,
    /// Arguments that make `run` check that `outputs` are what it would build now. It runs with
    /// them when the outputs exist, and exits nonzero when they are out of date.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub check: Vec<String>,
    /// Environment variables for it; `{project}` in a value is the folder with this file.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub env: BTreeMap<String, String>,
}
