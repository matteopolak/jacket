//! A Debug Adapter Protocol server for the code `jaic` runs while it compiles
//! (docs/tools/debugging-compile-time-code.md). The compiler side is `jaic::debugger`.
pub mod native;
mod server;
mod transport;
mod wire;

pub use server::Server;
pub use transport::{Listening, Mode, Session, parse_mode, start};
pub use wire::{read_message, write_message};
