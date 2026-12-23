//! What a command that only prints (`--help`, `--list`, `--version`, completions) writes on standard
//! output. `print!` panics when the write fails; here a reader that has gone (`| head`) is not a
//! failure, and anything else, such as a full disk, is reported.

use std::io::{ErrorKind, Write};

/// Writes `text` to standard output.
///
/// ```
/// assert!(jaic_syntax::stdout::write("jaic\n").is_ok());
/// ```
///
/// # Errors
///
/// Any failure to write other than a closed pipe.
pub fn write(text: &str) -> std::io::Result<()> {
    let mut out = std::io::stdout().lock();

    closed_pipe_is_done(out.write_all(text.as_bytes()).and_then(|()| out.flush()))
}

fn closed_pipe_is_done(written: std::io::Result<()>) -> std::io::Result<()> {
    match written {
        Err(error) if error.kind() == ErrorKind::BrokenPipe => Ok(()),
        written => written,
    }
}

/// [`write`], ending the process with `status` and the reason when it fails.
///
/// ```
/// jaic_syntax::stdout::write_or_exit("jaic\n", 1);
/// ```
pub fn write_or_exit(text: &str, status: i32) {
    finish_or_exit(write(text), status);
}

/// The same judgement for a write that something else made, such as an argument parser printing its
/// help: ends the process with `status` and the reason unless it succeeded or the reader had gone.
///
/// ```
/// jaic_syntax::stdout::finish_or_exit(Ok(()), 1);
/// ```
pub fn finish_or_exit(written: std::io::Result<()>, status: i32) {
    if let Err(error) = closed_pipe_is_done(written) {
        eprintln!("error: cannot write to standard output: {error}");
        std::process::exit(status);
    }
}
