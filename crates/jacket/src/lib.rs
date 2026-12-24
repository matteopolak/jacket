//! The parts of `jacket` that other programs reuse: dependency resolution (`dep`) and the git,
//! HTTP and prerequisite checks it stands on, library recipes (`recipe`), and the readers and colourers the fuzz targets
//! check (`coverage`, `deb`, `highlight`). The `jacket` command is the binary of this package.
#![forbid(unsafe_code)]

pub mod coverage_run;
pub mod deb;
pub mod dep;
pub mod git;
pub mod highlight;
pub mod markup;
pub mod net;
pub mod parallel;
pub mod prerequisite;
pub mod recipe;
pub mod sha256;
pub mod staging;
pub mod style;
pub mod target_triples;
mod unzip;
