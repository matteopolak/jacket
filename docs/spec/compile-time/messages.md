# The compiler message loop

`compiler_wait_for_message`, message kinds, message order and intercepting a build.

## Retrieving messages

`compiler_wait_for_message()` returns the next message from the compiler to its caller. Each call releases the message delivered by the previous call, so the compiler can take the code it describes further. A message records the workspace that produced it, and the call receives messages from every intercepted workspace.[1][2][3]

A caller normally invokes the function repeatedly inside a loop. A null result means that no messages remain, so the loop stops at that point.[4][5]

```jai
while true {
    message := compiler_wait_for_message();
    if !message break;
}
```

A metaprogram that leaves its loop without calling `compiler_wait_for_message` again can call `compiler_finished_with_message` to mark the current message as handled.[6]

## Message kinds

Each message has a kind that a caller can test to choose how to handle it. The kind `.COMPLETE` marks the end of compilation.[7][8][1]

### Completion

Once a `COMPLETE` message has arrived, compilation of that workspace is over, and no later event reaches the metaprogram. The message can be read as a `Message_Complete`, whose `error_code` is `.NONE` when the build succeeded.[4][9][1]

### Phase messages

Each time compilation reaches a new step of the compilation phase enum, the compiler sends a phase message. The steps include the point at which all source code has been parsed, the point at which type checking has covered everything it can, and the point at which all target code has been built. When custom linking is enabled, the compiler also sends a `READY_FOR_CUSTOM_LINK_COMMAND` phase message.[10][11][12][13]

The phase message that follows writing the executable is sent even when linking fails, and it says whether the write succeeded.[14]

### Declaration messages

A `TYPECHECKED` message is sent each time some code finishes type checking, and that code's declarations can then be inspected. It carries the syntax tree of each procedure it lists, with type annotations, and keeps declarations, procedure headers, procedure bodies, structs and enums apart.[15][16][17]

The bodies of macros and polymorphic procedures are not type checked without a call, so `procedure_bodies` does not list them. They are reached through `body_or_null` of their headers in `procedure_headers`.[18]

A `FILE` message is sent once for each file loaded for compilation, so importing one module usually produces one or more `FILE` messages.[19]

### Code added during compilation

Code that a metaprogram modifies or inserts is parsed and type checked like other code, and it appears in the message loop.[20]

### Type checking completion

The `TYPECHECKED_ALL_WE_CAN` message includes `num_items_waiting_to_typecheck`, which tells whether anything is still waiting. When it is 0 and the metaprogram adds no source, compilation goes on.[21][22] If a metaprogram adds code while compilation runs, the compiler parses and type checks that code and then reports the phase again, as many times as code keeps being added.[23]

## Message order

### Between messages

A metaprogram is told about something only after everything it refers to has been delivered. An item that refers to something unfinished is held back until that is ready.[24]

The header of a called procedure is delivered before the procedure that calls it, or in the same message.[25]

A procedure's header and body are delivered separately, and the body may arrive in a much later message. Callers do not wait for it. The body points at its header. The header's `body_or_null` may be null when the header is first seen and is filled in later.[26][27]

A body that a metaprogram modifies and resubmits is delivered again.[28]

### Between messages and compilation

The compiler waits for the metaprogram to handle a message about parsed or type checked code before it takes that code further.[29]

A `#run` is not held back for messages: it may be compiled and executed before the metaprogram receives the `TYPECHECKED` message for a struct that it depends on. Compilation is pipelined and messages are sent as soon as they can be.[30][31]

The way to make a `#run` wait for the metaprogram is to make it use a `#placeholder` that only the metaprogram fills. Reading data that the metaprogram stored this way is well defined.[31][32]

## Intercepting a build

Compilation and type-checking events can be hooked by a build script, which processes them while the compiler runs. Through the messages it receives, a metaprogram can read or change code. A metaprogram can also follow status reports about the target program during the build.[33][34][35]

A metaprogram begins interception by calling `compiler_begin_intercept`, before it adds any source to the target workspace. Interception can be restricted to declarations that have notes, or it can cover every message.[36][37][38]

## Ending interception

Calling `compiler_end_intercept` with a workspace ends interception for that workspace. A metaprogram that does so before receiving `COMPLETE` clears the messages that are still waiting.[39][40]

```jai
compiler_end_intercept(w);
```

## Extensions

[Metaprogram extensions](../extensions/metaprogram-extensions.md): the order of items in a message, repeated phases and failed builds.

[1]: @jblow-stream-2022-07-31-value-go-brrrrrrr 0:13:44
[2]: @jblow-stream-2019-01-29-game-engine-programming-compile-time-checks 1:03:24
[3]: @jblow-stream-2019-09-04-compiler-game-bug-divestment-program-qh0e7yvpss 0:24:00
[4]: @jblow-stream-2023-06-29-try-editor 0:36:13
[5]: @jblow-stream-2019-01-29-saturday-night-compiler-improvement-stream-party 1:12:22
[6]: @jblow-stream-2021-03-25-shipping-bugsnax-may-be-involved 0:59:39
[7]: @unofficial-abner-coimbre-2019-01-11-4-jai-wednesday-tagging-your-code 0:15:07
[8]: @nuno-afonso-2020-01-29-joy-programming-jai-part-11-advanced 0:07:31
[9]: @jblow-stream-2023-03-30-highlight-programming-language-q 0:32:20
[10]: @jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one-m5ghhq8wlec 1:29:55
[11]: @jblow-stream-2023-06-14-compiler-de-buge 0:17:04
[12]: @unofficial-abner-coimbre-2019-01-11-4-jai-wednesday-tagging-your-code 0:14:32
[13]: @jblow-stream-2019-01-29-short-pre-workday-livestream-custom-link 0:20:00
[14]: @jblow-stream-2019-01-29-compiler-bug-fixin 0:11:12
[15]: @jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one-m5ghhq8wlec 1:31:34
[16]: @jblow-clips-2026-10-11-jais-goal-1-million-lines-per 0:15:58
[17]: @jblow-stream-2021-09-16-value 0:29:03
[18]: @jblow-stream-2023-10-11-gang-gang-ice-cream-so-good 5:33:02
[19]: @jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one-m5ghhq8wlec 1:32:54
[20]: @valigo-2025-11-23-opengl-work-will-continue-until-morale 0:48:22
[21]: @jblow-stream-2021-03-25-shipping-bugsnax-may-be-involved 1:09:30
[22]: @jblow-stream-2021-03-25-shipping-bugsnax-may-be-involved 0:08:42
[23]: @valigo-2026-06-16-power-simplicity-jai 0:14:11
[24]: @jblow-stream-2020-12-03-programming 1:52:13
[25]: @jblow-stream-2021-09-16-value 0:35:57
[26]: @jblow-stream-2021-09-16-value 0:35:00
[27]: @jblow-stream-2021-09-16-value 0:37:04
[28]: @jblow-stream-2021-09-16-value 0:39:33
[29]: @jblow-stream-2020-12-03-compiler-bug-fixin-maybe-string-surgery 0:09:25
[30]: @jblow-stream-2021-03-21-compiler-programming 4:17:01
[31]: @jblow-stream-2021-03-21-compiler-programming 4:18:06
[32]: @jblow-stream-2021-03-21-compiler-programming 4:19:51
[33]: @tsoding-daily-2025-01-18-jai-situation-insane 1:06:36
[34]: @nwcpp-northwest-c-2024-10-22-productive-programming-jai-programming-language 0:34:59
[35]: @jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one-m5ghhq8wlec 1:25:44
[36]: @lambdaconf-2025-07-09-jonathan-blow-jai-demo-design-explanation 0:12:17
[37]: @jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one-m5ghhq8wlec 1:26:43
[38]: @jblow-stream-2019-01-29-compiler-progress-report-demo 1:55:21
[39]: @valigo-2025-11-05-systems-programming-linux-jai-test-runner 0:35:17
[40]: @jblow-stream-2021-03-25-shipping-bugsnax-may-be-involved 1:09:02
