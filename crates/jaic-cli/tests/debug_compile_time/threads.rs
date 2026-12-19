//! Compile-time debugging with several threads and fibers.
use super::*;

#[test]
fn a_stop_in_one_thread_lists_every_thread_with_its_stack() {
    let (child, mut client) = session("threads.jai");

    // `worker`'s first statement: `waiter` is blocked on the mutex main holds, main waits for
    // `worker`, and `worker` runs.
    break_at(&mut client, "threads.jai", json!([{"line": 16}]));
    client.ok("configurationDone", json!({}));

    let stopped = client.event("stopped");
    let worker = stopped["body"]["threadId"].as_i64().unwrap();
    let threads = client.ok("threads", json!({}));
    let listed: Vec<(i64, String)> = threads["threads"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| {
            (
                t["id"].as_i64().unwrap(),
                t["name"].as_str().unwrap().to_string(),
            )
        })
        .collect();

    assert_eq!(listed.len(), 3, "{listed:?}");
    assert_eq!(listed[0], (1, "compiler".to_string()));
    assert!(
        listed
            .iter()
            .any(|(id, name)| *id == worker && name.contains("worker")),
        "{listed:?}"
    );
    assert!(
        listed.iter().any(|(_, name)| name.contains("lock")),
        "{listed:?}"
    );

    let frames = |client: &mut Client, id: i64| -> Vec<String> {
        let trace = client.ok("stackTrace", json!({"threadId": id}));

        trace["stackFrames"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| f["name"].as_str().unwrap().to_string())
            .collect()
    };

    // The stopped thread has variables; the waiting ones show where they wait.
    assert_eq!(frames(&mut client, worker)[0], "worker");
    assert_eq!(locals_of(&mut client, worker)["local"], shown("7", "s64"));

    let main = frames(&mut client, 1);

    // Where it waits is a Win32 call inside `thread_is_done` on Windows, a semaphore elsewhere.
    let waiting = if cfg!(windows) {
        "thread_is_done"
    } else {
        "wait_for"
    };

    assert_eq!(main.first().map(String::as_str), Some(waiting), "{main:?}");
    assert!(main.contains(&"run_threads".to_string()), "{main:?}");

    let blocked = listed.iter().find(|(_, n)| n.contains("lock")).unwrap().0;
    let blocked = frames(&mut client, blocked);

    assert!(blocked.contains(&"waiter".to_string()), "{blocked:?}");

    // Continue: `worker` ends, main lets `waiter` go, and the compile finishes.
    break_at(&mut client, "threads.jai", json!([]));
    client.ok("continue", json!({"threadId": worker}));
    finish(child, client);
}

#[test]
fn a_breakpoint_in_a_thread_is_not_hit_by_the_others() {
    let (child, mut client) = session("threads.jai");

    // `waiter`'s statement after the lock: reached only once main lets it go.
    break_at(&mut client, "threads.jai", json!([{"line": 9}]));
    client.ok("configurationDone", json!({}));

    let stopped = client.event("stopped");
    let waiter = stopped["body"]["threadId"].as_i64().unwrap();

    assert_ne!(waiter, 1);
    assert_eq!(top_frame_of(&mut client, waiter), ("waiter".to_string(), 9));

    // Stepping stays in this thread, whatever the others do meanwhile.
    client.ok("next", json!({"threadId": waiter}));

    let next = client.event("stopped");

    assert_eq!(next["body"]["threadId"], waiter);
    assert_eq!(
        top_frame_of(&mut client, waiter),
        ("waiter".to_string(), 10)
    );

    break_at(&mut client, "threads.jai", json!([]));
    client.ok("continue", json!({"threadId": waiter}));
    finish(child, client);
}

#[test]
fn a_pause_during_a_native_call_says_it_is_waiting_for_it() {
    let (child, mut client) = session("native_wait.jai");

    client.ok("configurationDone", json!({}));

    // The program says when it is about to sleep; a pause before that stops somewhere else.
    let mut said = false;

    for _ in 0..1000 {
        let output = client.event("output");

        if output["body"]["output"]
            .as_str()
            .is_some_and(|text| text.contains("in the wait"))
        {
            said = true;
            break;
        }
    }

    assert!(said, "the program never said it was waiting");
    std::thread::sleep(std::time::Duration::from_millis(300));
    client.ok("pause", json!({"threadId": 1}));

    // The sleep returns after 1.5 seconds and the next statement stops.
    let stopped = client.event_of(&["stopped", "terminated"]);

    assert_eq!(
        stopped["event"],
        "stopped",
        "{}{}",
        client.output("stdout"),
        client.output("stderr")
    );

    assert_eq!(stopped["body"]["reason"], "pause");
    assert_eq!(top_frame(&mut client).0, "wait_a_while");

    client.ok("continue", json!({"threadId": 1}));

    let events = finish(child, client);

    assert!(
        events.iter().any(|e| e["body"]["output"]
            .as_str()
            .is_some_and(|t| t.contains("waiting for native code"))),
        "{events:?}"
    );
}

#[test]
fn a_step_over_a_blocking_call_ends_in_the_thread_that_stepped() {
    let (child, mut client) = session("threads.jai");

    // Main waits for `worker` at line 30; stepping over it lets `worker` and `waiter` run lines
    // of their own, which must not end the step.
    break_at(&mut client, "threads.jai", json!([{"line": 30}]));
    client.ok("configurationDone", json!({}));

    let stopped = client.event("stopped");
    let main = stopped["body"]["threadId"].as_i64().unwrap();

    assert_eq!(
        top_frame_of(&mut client, main),
        ("run_threads".to_string(), 30)
    );
    client.ok("next", json!({"threadId": main}));

    let next = client.event("stopped");

    assert_eq!(next["body"]["threadId"], main);
    assert_eq!(
        top_frame_of(&mut client, main),
        ("run_threads".to_string(), 31)
    );

    break_at(&mut client, "threads.jai", json!([]));
    client.ok("continue", json!({"threadId": main}));
    finish(child, client);
}

#[test]
fn a_client_that_dies_while_the_compile_is_stopped_ends_it_with_the_stop_error() {
    let (mut child, mut client) = session("stops.jai");

    break_at(&mut client, "stops.jai", json!([{"line": 4}]));
    client.ok("configurationDone", json!({}));
    client.event("stopped");

    // No `disconnect`: the pipes close as they do when an editor is killed.
    drop(client);

    assert!(!child.wait().unwrap().success());
}

#[test]
#[cfg(target_os = "linux")]
fn a_listening_session_is_reachable_from_this_machine_only() {
    let mut child = listener(&[]);
    let (port, _) = listening(&mut child);
    let sockets = ["/proc/net/tcp", "/proc/net/tcp6"]
        .iter()
        .filter_map(|file| std::fs::read_to_string(file).ok())
        .collect::<String>();
    let listening: Vec<&str> = sockets
        .lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace().skip(1);
            let (address, port_of) = fields.next()?.rsplit_once(':')?;
            let state = fields.nth(1)?;

            (state == "0A" && u16::from_str_radix(port_of, 16).ok() == Some(port))
                .then_some(address)
        })
        .collect();

    child.kill().unwrap();
    child.wait().unwrap();

    // 127.0.0.1 is `0100007F` in the kernel's table; `00000000` would be every interface.
    assert_eq!(listening, ["0100007F"], "port {port}");
}

#[test]
fn a_condition_on_a_hot_loop_stops_once_at_its_last_iteration() {
    let (child, mut client) = session("hot.jai");

    break_at(
        &mut client,
        "hot.jai",
        json!([{"line": 8, "condition": "i == 100000"}]),
    );
    client.ok("configurationDone", json!({}));

    let stopped = client.event("stopped");

    assert_eq!(stopped["body"]["reason"], "breakpoint");
    assert_eq!(top_frame(&mut client), ("count_up".to_string(), 8));

    let total = client.ok(
        "evaluate",
        json!({"expression": "total", "context": "watch"}),
    );

    // The sum of 1 to 99,999: the stop came before the last addition.
    assert_eq!(total["result"], "4999950000");
    client.ok("continue", json!({"threadId": 1}));
    finish(child, client);
}
