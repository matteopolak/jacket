//! Compiler hooks called from a thread a compile-time run started see the same symbols and record
//! names as the compiling thread.
//!
//! Ours: jaic's internals: interpreter, memory, IR and compile limits
#![cfg(unix)]
use std::sync::Arc;

use jaic::build::{BuildEnv, Workspaces};
use jaic::sema::{Compiler, NativeFs, Options, ProgramSource};

const PROGRAM: &str = r#"
#import "Basic";
#import "Compiler";

libc :: #system_library "libc";
pthread_create :: (thread: *u64, attributes: *void, entry: *void, data: *void) -> s32 #foreign libc;
pthread_join :: (thread: u64, result: **void) -> s32 #foreign libc;

source: Code;
made: Code;

reparse :: () {
    root := compiler_get_nodes(source);
    made = compiler_get_code(root);
}

worker :: (data: *void) -> *void #c_call {
    ctx: #Context;
    push_context ctx { reparse(); }
    return null;
}

ident_name :: (code: Code) -> string {
    root := compiler_get_nodes(code);
    binary := cast(*Code_Binary_Operator) root;
    ident := cast(*Code_Ident) binary.left;
    return copy_string(ident.name);
}

#run {
    source = #code jacket_threaded_name + 1;
    // Everything the thread calls is compiled first, on the compiling thread.
    reparse();
    assert(ident_name(made) == "jacket_threaded_name");
    made = source;
    thread: u64;
    assert(pthread_create(*thread, null, cast(*void) worker, null) == 0);
    assert(pthread_join(thread, null) == 0);
    assert(ident_name(made) == "jacket_threaded_name");
}

main :: () {}
"#;

/// A thread layer that answers `nanosleep` leaves a request for no time to what answers it
/// without threads, which refuses it: -1 and `EINVAL`.
const SLEEPS: &str = r#"
#import "Basic";
#import "POSIX";

worker :: (data: *void) -> *void #c_call { return null; }

refused :: (seconds: s64, nanos: s64) -> bool {
    request: timespec;
    request.tv_sec = xx seconds;
    request.tv_nsec = xx nanos;
    return nanosleep(*request, null) == -1 && errno() == EINVAL;
}

#run {
    thread: pthread_t;
    assert(pthread_create(*thread, null, worker, null) == 0);
    assert(refused(-1, 0));
    assert(refused(0, 1_000_000_000));
    assert(refused(0, -1));
    assert(pthread_join(thread, null) == 0);
}

main :: () {}
"#;

/// `pthread_tryjoin_np` takes a thread of the scheduler's, and reports one that still runs.
const TRY_JOIN: &str = r#"
#import "Basic";
#import "POSIX";

libc :: #system_library "libc";
pthread_tryjoin_np :: (thread: pthread_t, result: **void) -> s32 #foreign libc;

gate: pthread_mutex_t;

worker :: (data: *void) -> *void #c_call {
    pthread_mutex_lock(*gate);
    pthread_mutex_unlock(*gate);
    return data;
}

#run {
    pthread_mutex_init(*gate, null);
    pthread_mutex_lock(*gate);
    thread: pthread_t;
    assert(pthread_create(*thread, null, worker, cast(*void) 5) == 0);
    assert(pthread_tryjoin_np(thread, null) == EBUSY);
    pthread_mutex_unlock(*gate);

    result: *void;
    while pthread_tryjoin_np(thread, *result) == EBUSY {}
    assert(result == cast(*void) 5);
}

main :: () {}
"#;

/// Compile `program`, whose `#run` code runs on a host `host` makes.
fn compile_time(program: &str, host: fn() -> Box<dyn jaic::interp::Host>) {
    let library = test_support::repo::stdlib().canonicalize().unwrap();
    let mut options = Options::host();

    options.set_stdlib(&jaic::sema::NativeFs, &library);
    options.import_paths = vec![library];
    let fs = Arc::new(NativeFs);
    let workspaces = Workspaces::new(BuildEnv {
        fs: fs.clone(),
        options: options.clone(),
        backend: None,
        unwritten_output_hint: None,
        command_line: Vec::new(),
        make_host: Box::new(move |_, _| host()),
        report: Box::new(|_, message| panic!("unexpected diagnostic: {message}")),
        observer: None,
    });
    let mut compiler = Compiler::new(options, fs);

    compiler.attach_workspaces(&workspaces);

    if let Err(error) = compiler.compile_sources(&[ProgramSource::String(program.into())]) {
        panic!("{}", error.render(&compiler.src.sources));
    }
}

#[test]
fn code_parsed_on_a_started_thread_keeps_its_names() {
    compile_time(PROGRAM, || Box::new(jaic::interp::NativeHost));
}

#[test]
fn a_sleep_for_no_time_is_refused_once_a_thread_runs() {
    compile_time(SLEEPS, || Box::new(jaic::interp::NativeHost));
}

#[test]
fn a_sleep_for_no_time_is_refused_once_a_cooperative_thread_runs() {
    compile_time(SLEEPS, || Box::new(jaic::interp::SandboxHost::default()));
}

#[cfg(target_os = "linux")]
#[test]
fn a_running_thread_is_not_joined_by_a_try() {
    compile_time(TRY_JOIN, || Box::new(jaic::interp::NativeHost));
}

#[cfg(target_os = "linux")]
#[test]
fn a_running_cooperative_thread_is_not_joined_by_a_try() {
    compile_time(TRY_JOIN, || Box::new(jaic::interp::SandboxHost::default()));
}
