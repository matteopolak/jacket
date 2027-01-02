//! Compile-time services in the editor: an answer that is not in yet leaves the code that asked
//! for it unknown (no diagnostics), and once it arrives the file is checked again with it.
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use jai_language_server::services::EditorServices;
use jai_language_server::{DocumentUri, Limits, Session};
use jaic::service::{ServiceConfig, ServiceProvider, ServiceStatus, Services};
use test_support::lsp::server::Setup;

/// A time limit for tests that hold a service's answer back themselves: long enough that a
/// loaded machine does not turn a held answer into a failure.
const HELD: Duration = Duration::from_secs(600);

fn session_with_services(jaic: PathBuf, folder: &std::path::Path) -> Session {
    let mut environment = test_support::lsp::environment();

    environment.services = Some(Arc::new(EditorServices::new(Services::new(
        ServiceConfig {
            jaic: Some(jaic),
            timeout: HELD,
            ..ServiceConfig::default()
        },
    ))));
    let mut s = Session::new(Limits::default(), environment);

    s.set_workspace_folders(vec![folder.to_path_buf()]);
    s
}

fn messages(s: &Session, uri: &DocumentUri) -> Vec<String> {
    s.diagnostics(uri)
        .unwrap()
        .into_iter()
        .map(|d| d.message)
        .collect()
}

const PROGRAM: &str = r#"#import "Basic";
Service :: #import "Extensions/Service";
UPPER :: "{UPPER}";
ANSWER :: #run ask("{REQUEST}");
ask :: (request: string) -> string {
    status, reply := Service.call(UPPER, request);
    if status != .OK  Service.unknown(tprint("% %", status, reply));
    return reply;
}
#assert ANSWER != "LATE" "the service answered";
main :: () {}
"#;

fn program(request: &str) -> String {
    let upper = test_support::lsp::repo_path("stdlib/Extensions/Service/tests/services/upper.jai");

    PROGRAM
        .replace("{UPPER}", &jacket_config::slashed(&upper))
        .replace("{REQUEST}", request)
}

#[test]
fn a_pending_answer_is_unknown_until_it_arrives() {
    let jaic = test_support::toolchain::private_jaic();
    let dir = test_support::lsp::project("services-pending", &[]);
    let gate = dir.path().join("gate");
    let request = format!("hold:{}", jacket_config::slashed(&gate));

    dir.write_all(&[("main.jai", &program(&request))]);
    let mut s = session_with_services(jaic, &dir);
    let (uri, _) = test_support::lsp::open_from_disk(&mut s, &dir, "main.jai");

    // The service holds its answer until the gate file exists, however long the first check
    // takes: the first check does not wait.
    assert_eq!(messages(&s, &uri), Vec::<String>::new());
    assert!(s.services_waiting());
    std::fs::write(&gate, "").unwrap();
    let deadline = Instant::now() + Duration::from_secs(60);

    while !s.take_service_arrivals() {
        assert!(Instant::now() < deadline, "the answer never arrived");
        std::thread::sleep(Duration::from_millis(20));
    }

    assert!(!s.services_waiting());
    let after = messages(&s, &uri);

    assert!(
        after.iter().any(|m| m.contains("the service answered")),
        "{after:?}"
    );
}

/// The compile that asks again may be what collects a late answer. What was compiled while it
/// was pending is out of date all the same.
#[test]
fn an_answer_a_compile_collects_still_counts_as_an_arrival() {
    let dir = test_support::lsp::project("services-collected", &[]);
    let gate = dir.path().join("gate");
    let services = EditorServices::new(Services::new(ServiceConfig {
        jaic: Some(test_support::toolchain::private_jaic()),
        timeout: HELD,
        ..ServiceConfig::default()
    }));
    let upper = test_support::lsp::repo_path("stdlib/Extensions/Service/tests/services/upper.jai");
    let request = format!("hold:{}", jacket_config::slashed(&gate)).into_bytes();

    assert_eq!(
        services.ask(&upper, &request).status,
        ServiceStatus::Pending
    );
    std::fs::write(&gate, "").unwrap();
    let deadline = Instant::now() + Duration::from_secs(60);

    while services.ask(&upper, &request).status == ServiceStatus::Pending {
        assert!(Instant::now() < deadline, "the answer never arrived");
        std::thread::sleep(Duration::from_millis(20));
    }

    // The server looks for arrivals only while something is waited for.
    assert!(services.waiting());
    assert!(services.take_arrivals());
    assert!(!services.take_arrivals());
    assert!(!services.waiting());
}

/// A service that never answers is stopped at the time limit, and is not asked again at once.
#[test]
fn a_service_that_never_answers_fails_at_its_time_limit() {
    let dir = test_support::lsp::project("services-silent", &[]);
    let services = Services::new(ServiceConfig {
        jaic: Some(test_support::toolchain::private_jaic()),
        timeout: Duration::from_secs(1),
        // The second call comes before the back-off ends, however long this test is off the CPU.
        backoff_min: HELD,
        backoff_max: HELD,
        ..ServiceConfig::default()
    });
    let upper = test_support::lsp::repo_path("stdlib/Extensions/Service/tests/services/upper.jai");
    // The service waits for a file that is never made.
    let request = format!("hold:{}", jacket_config::slashed(&dir.path().join("gate")));
    let reply = services.call(&upper, request.into_bytes());
    let body = String::from_utf8_lossy(&reply.body);

    assert_eq!(reply.status, ServiceStatus::Failed, "{body}");
    assert!(
        body.starts_with("the service did not answer within 1 s"),
        "{body}"
    );

    let next = services.call(&upper, b"again".to_vec());
    let body = String::from_utf8_lossy(&next.body);

    assert_eq!(next.status, ServiceStatus::Failed, "{body}");
    assert!(body.contains("is not restarted for"), "{body}");
}

#[test]
fn an_unavailable_service_reports_nothing_in_the_editor() {
    let jaic = test_support::toolchain::private_jaic();
    let dir = test_support::lsp::project("services-gone", &[]);
    let gate = dir.path().join("gate");
    let request = format!("gone-after:{}", jacket_config::slashed(&gate));

    dir.write_all(&[("main.jai", &program(&request))]);
    let mut s = session_with_services(jaic, &dir);
    let (uri, _) = test_support::lsp::open_from_disk(&mut s, &dir, "main.jai");

    // The answer is held back, so the first check cannot have it.
    assert_eq!(messages(&s, &uri), Vec::<String>::new());
    assert!(s.services_waiting());
    std::fs::write(&gate, "").unwrap();
    let deadline = Instant::now() + Duration::from_secs(60);

    while !s.take_service_arrivals() {
        assert!(Instant::now() < deadline, "the answer never arrived");
        std::thread::sleep(Duration::from_millis(20));
    }

    // The check made after the answer reports nothing either.
    assert_eq!(messages(&s, &uri), Vec::<String>::new());
}

#[test]
fn an_untrusted_workspace_never_asks() {
    let jaic = test_support::toolchain::private_jaic();
    let dir = test_support::lsp::project("services-untrusted", &[("main.jai", &program("late"))]);
    let mut s = session_with_services(jaic, &dir);

    s.set_trusted(false);
    let (uri, _) = test_support::lsp::open_from_disk(&mut s, &dir, "main.jai");

    assert_eq!(messages(&s, &uri), Vec::<String>::new());
    assert!(!s.services_waiting());
}

const READS_PATH: &str = r#"#import "Basic";
libc :: #system_library "libc";
c_getenv :: (name: *u8) -> *u8 #foreign libc "getenv";
SEEN :: #run c_getenv("PATH") != null;
#assert !SEEN "the environment is visible";
main :: () {}
"#;

#[test]
fn trusted_compile_time_code_reads_the_real_environment() {
    let mut server = Setup::stdlib().project(&[("main.jai", READS_PATH)]).start();
    let main = server.open_disk("main.jai");
    let found = server.diagnostics(&main);

    assert!(
        found
            .iter()
            .any(|d| d.message.contains("the environment is visible")),
        "{found:?}\n{READS_PATH}"
    );
}
