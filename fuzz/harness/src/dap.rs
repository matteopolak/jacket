//! The Debug Adapter Protocol server of compile-time debugging (`crates/jaic-debug`) on arbitrary
//! bytes read as a client's stream: every input is read, answered or refused without panicking.
//!
//! The hub has no compiler behind it, so requests that need a stopped program get the errors a
//! client would see before the program starts.
use std::io::Cursor;
use std::sync::Arc;

use jaic::debugger::{Event, Hub};
use jaic_debug::Server;

pub fn dap(data: &[u8]) {
    let hub = Hub::new();

    Server::new(Arc::clone(&hub), None).serve(Cursor::new(data.to_vec()), std::io::sink());
    // The server's event thread ends with the session.
    hub.emit(Event::Terminated {
        exit_code: 0,
    });
}
