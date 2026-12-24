# Triage: the `network` and `programs-network` entries of the unfixed list

A report, not to be merged. Checked against `next` at `971014eea` on Linux x64. "Read" means judged from the code or docs, not run.

## network: bugs

| # | Entry | State | Evidence |
|---|---|---|---|
| 1 | `TCPOPT_TSTAMP_HDR` value | still there | prints 281474993489930; the fault is in the bindings generator |
| 2 | recursive map schema, native | fixed | builds and runs (commit not identified) |
| 3 | `connect_unix` on epoll, full backlog | still there | connects 2 and 3 end in `TIMED_OUT`; io_uring fails them at once with `OTHER` |
| 4 | io_uring drops connections accepted ahead | still there | second `io_run` ends in `TIMED_OUT`; epoll gets the connection |
| 5 | empty lines restart `header_timeout` | still there | still open after 5 s with a 1 s limit |
| 6 | Mail recipient reaches `RCPT TO` unchecked | still there | server logs `RCPT TO:<b@example.test> NOTIFY=NEVER>`; a display name in `from` also gives a malformed `MAIL FROM` |

## network: decisions

| Entry | State | Evidence |
|---|---|---|
| Postgres `service`, `requirepeer` ignored | fixed | `ab5b2056d` |
| `verify-full` with `hostaddr` checks `localhost` | fixed | `ab5b2056d` |
| pooled connection keeps session state | still there, needs a decision | read: `release` only rolls back |
| `COPY` through `query_dynamic` | fixed | `ab5b2056d` |
| Storage `.part` files stay | still there | read: they are hidden, never removed |
| Storage `list` follows links out of the folder | answered | read: saving and loading follow links, so `list` does on purpose |
| Http body and write timeouts count each read or write | still there, needs a decision | read: documented per read; a fix needs a total or a minimum rate |
| `Path` and `Rest` can hold `..` | answered, docs incomplete | read: `file_response` and `folder_path` refuse it; the extractor docs do not warn |
| Tls server with `client_auth` ignores `crl_pem` | **still there, security** | a revoked client certificate is accepted |
| Mail display names outside ASCII | still there | `From: Zoë <...>` is sent raw |

## programs-network: bugs

| # | Entry | State | Evidence |
|---|---|---|---|
| 1 | changed standard library ignored by the cache | fixed | second run prints the new text |
| 2 | `Io.lock` in a canceled fiber | fixed | `0581743a1`: ignoring the result warns |
| 3 | `expect_equal` rejects an enum literal | fixed | `502447ff2` |
| 4 | `File_Watcher` in no guide | fixed | `85aeba95a` |
| 5 | temporary result kept too long | mostly fixed | `jacket lint` reports it; `file.md` still does not say `executable_path` is temporary |
| 6 | `#insert` arguments on the wrong side | fixed | `9b6b7f683` |
| 7a | `F.write` takes no `string` | fixed | `d3c2a6ba1` |
| 7b | `create_process` gives no reason | still there | read: it returns only `bool` |
| 7c | `Args` help messages | still there | same message; the missing-help warning points into `Args/generate.jai` |
| 7d | `Io.join` suggestions | still there, minor | names other modules' `join`, nothing about `Wait_Group` |
| 7e | `make_temp_dir` result type, `seek`'s `from` in docs | still there | read: neither is in `file.md` |
| 7f | reading a line from standard input | fixed | `file.md` shows `standard_input` |
| 7g | waking a fiber blocked in a WebSocket `read` | still there | read: `websocket.md` does not say how |
| 7h | `jacket.md` and `cli.md` on piped output | fixed | `cc13b696b` |
| 7i | library line numbers in compile-fail output | fixed | `6cf21ff74` |

## programs-network: questions

| # | Question | State |
|---|---|---|
| 1 | line numbers in compile-fail output | answered: masked (`6cf21ff74`) |
| 2 | `Pg.Pool` across threads | answered: one pool per thread, documented |
| 3 | two `expect_equal` | answered: `605e2f617` |
| 4 | cookie helpers and jar | answered: added (`ad9857ac2`) |
| 5 | `Io.lock` `@UseResult` | answered: added (`0581743a1`) |
| 6 | `-interp` with several executables | cannot tell: my build file ran no program and exited 0, so the reported case was not reproduced |
| 7 | repeated named `#import` | answered: allowed |
| 8 | public enum-from-name | answered: `Reflection.enum_name_to_value` |
| 9 | format arguments in `expect`, `require` | answered: added (`502447ff2`) |
| 10 | UDP in `Io` | answered: added (`5cf445897`) |

## Order of fixing

1. Tls `client_auth` with `crl_pem` (accepts revoked clients).
2. `header_timeout` restarted by empty lines (a client holds connections open).
3. Mail recipients and sender (a recipient string adds ESMTP parameters).
4. io_uring drops accepted connections; `connect_unix` on epoll.
5. `TCPOPT_TSTAMP_HDR`; Mail display names; `.part` files; `Args` warning place; docs (`executable_path`, `Temp_Dir`, `Seek_From`, WebSocket wake, `Path` warning).

Waiting on an owner: pooled session state, a total limit for bodies and writes, `create_process` reason.
