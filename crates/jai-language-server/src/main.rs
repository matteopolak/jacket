//! Native transport only. The library and wasm caller never touch stdio.

// The server, and what differs between the hosts it runs on.
#[cfg(not(any(unix, windows, target_arch = "wasm32")))]
#[path = "main/other.rs"]
mod host;
#[cfg(unix)]
#[path = "main/unix.rs"]
mod host;
#[cfg(windows)]
#[path = "main/windows.rs"]
mod host;
#[cfg(not(target_arch = "wasm32"))]
#[path = "main/stdio.rs"]
mod stdio;

#[cfg(not(target_arch = "wasm32"))]
fn main() -> std::process::ExitCode {
    stdio::main()
}

#[cfg(target_arch = "wasm32")]
fn main() {
}
