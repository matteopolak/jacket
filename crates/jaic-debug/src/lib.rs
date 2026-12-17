//! A Debug Adapter Protocol server for the code `jaic` runs while it compiles
//! (docs/maintainers/compiler/compile-time-debugging.md). The compiler side is `jaic::debugger`.
mod server;
mod transport;
mod wire;

pub use server::Server;
pub use transport::{Listening, Mode, Session, parse_mode, start};
pub use wire::{read_message, write_message};
