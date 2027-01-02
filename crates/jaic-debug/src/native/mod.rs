//! `jacket debug`: a Debug Adapter Protocol server for the running program, over `lldb-dap`.
//!
//! `lldb-dap` controls the process: breakpoints, stepping, threads and stacks go through it. The
//! values of variables and expressions are answered here, from the addresses it gives and the
//! memory it reads, so that they are shown as Jai values.
mod base64;
mod breakpoints;
pub mod lldb_dap;
mod server;
mod session;

pub use server::{Build, Built, refuse, serve};
pub use session::{Lldb, Reply, Session};
