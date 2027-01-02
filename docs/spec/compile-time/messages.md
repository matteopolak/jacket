# The compiler message loop

A metaprogram follows and changes a build by reading the messages the compiler sends it.

## Retrieving messages

`compiler_wait_for_message()` returns the next message from the compiler to its caller. Each call releases the message delivered by the previous call, so the compiler can take the code it describes further. A message records the workspace that produced it, and the call receives messages from every intercepted workspace.[1][2][3]

A caller normally invokes the procedure repeatedly inside a loop. A null result means that no messages remain, so the loop stops at that point.[4][5]

```jai
while true {
    message := compiler_wait_for_message();
    if !message break;
}
```

A metaprogram that leaves its loop without calling `compiler_wait_for_message` again can call `compiler_finished_with_message` to mark the current message as handled.[6]

## Message kinds

Each message has a kind that a caller can test to choose how to handle it, and the kind `.COMPLETE` marks the end of compilation.[7][8][1]

### Completion

The last message of a workspace is `COMPLETE`, whose `error_code` says whether the build succeeded.[4][1][9] Once it has arrived, compilation of that workspace is over, and no later event reaches the metaprogram. The message can be read as a `Message_Complete`, whose `error_code` is `.NONE` when the build succeeded.[4][10][1] It follows the writing of the workspace's output, so it marks a point where a program-wide audit can run.[11][10][12]

### Phase messages

Each time compilation reaches a new step of the compilation phase enum, the compiler sends a phase message. The steps include the point at which all source code has been parsed, the point at which type checking has covered everything it can and the point at which all target code has been built. When custom linking is enabled, the compiler also sends a `READY_FOR_CUSTOM_LINK_COMMAND` phase message.[13][14][15][16]

The phase message that follows writing the executable is sent even when linking fails, and it says whether the write succeeded.[11]

### Declaration messages

A `TYPECHECKED` message is sent each time some code finishes type checking, and that code's declarations can then be inspected. It carries the syntax tree of each procedure it lists, with type annotations, and keeps declarations, procedure headers, procedure bodies, structs and enums apart.[17][18][19]

The bodies of macros and polymorphic procedures are not type checked without a call, so `procedure_bodies` does not list them. They are reached through `body_or_null` of their headers in `procedure_headers`.[20]

A `FILE` message is sent once for each file loaded for compilation, so importing one module usually produces one or more `FILE` messages.[21]

### Code added during compilation

Code that a metaprogram modifies or inserts is parsed and type checked like other code, and it appears in the message loop.[22]

### Type checking completion

The `TYPECHECKED_ALL_WE_CAN` message includes `num_items_waiting_to_typecheck`, which tells whether anything is still waiting. When it is 0 and the metaprogram adds no source, compilation goes on.[23][24] If a metaprogram adds code while compilation runs, the compiler parses and type checks that code and then reports the phase again, as many times as code keeps being added.[25]

## Message order

### Between messages

Items reach a metaprogram in dependency order as the compiler resolves their dependencies.[26] A metaprogram is told about something only after everything it refers to has been delivered, so an item that refers to something unfinished is held back until that is ready.[27]

The header of a called procedure is delivered before the procedure that calls it, or in the same message.[28]

A procedure's header and body are delivered separately, and the body may arrive in a much later message. Callers do not wait for it. The body points at its header. The header's `body_or_null` may be null when the header is first seen and is filled in later.[29][30]

A body that a metaprogram modifies and resubmits is delivered again.[31]

### Between messages and compilation

The compiler waits for the metaprogram to handle a message about parsed or type checked code before it takes that code further.[32][33][32]

A `#run` is not held back for messages: it may be compiled and executed before the metaprogram receives the `TYPECHECKED` message for a struct that it depends on. Compilation is pipelined and messages are sent as soon as they can be.[34][35]

## `#placeholder`

A `#placeholder` declaration tells the compiler that a metaprogram is expected to add the name.[36][37][38] The way to make a `#run` wait for the metaprogram is to make it use a `#placeholder` that only the metaprogram fills, and reading data that the metaprogram stored this way is well defined.[35][39]

## Intercepting a build

A build script can hook compilation and type-checking events and process them while the compiler runs. Through the messages it receives, a metaprogram can read or change code, and it can also follow status reports about the target program during the build.[40][41][42]

A metaprogram begins interception by calling `compiler_begin_intercept`, before it adds any source to the target workspace. Interception can be restricted to declarations that have notes, or it can cover every message.[43][44][45]

## Ending interception

Calling `compiler_end_intercept` with a workspace ends interception for that workspace. A metaprogram that does so before receiving `COMPLETE` clears the messages that are still waiting.[46][47]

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
[9]: @jblow-2023-01-29-programming-language-q-january-2023 0:32:20
[10]: @jblow-stream-2023-03-30-highlight-programming-language-q 0:32:20
[11]: @jblow-stream-2019-01-29-compiler-bug-fixin 0:11:12
[12]: @jblow-2015-10-15-demo-self-browsing-code-compiler-message 1:07:44
[13]: @jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one-m5ghhq8wlec 1:29:55
[14]: @jblow-stream-2023-06-14-compiler-de-buge 0:17:04
[15]: @unofficial-abner-coimbre-2019-01-11-4-jai-wednesday-tagging-your-code 0:14:32
[16]: @jblow-stream-2019-01-29-short-pre-workday-livestream-custom-link 0:20:00
[17]: @jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one-m5ghhq8wlec 1:31:34
[18]: @jblow-clips-2026-10-11-jais-goal-1-million-lines-per 0:15:58
[19]: @jblow-stream-2021-09-16-value 0:29:03
[20]: @jblow-stream-2023-10-11-gang-gang-ice-cream-so-good 5:33:02
[21]: @jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one-m5ghhq8wlec 1:32:54
[22]: @valigo-2025-11-23-opengl-work-will-continue-until-morale 0:48:22
[23]: @jblow-stream-2021-03-25-shipping-bugsnax-may-be-involved 1:09:30
[24]: @jblow-stream-2021-03-25-shipping-bugsnax-may-be-involved 0:08:42
[25]: @valigo-2026-06-16-power-simplicity-jai 0:14:11
[26]: @jblow-stream-2019-09-04-compiler-restructuration 0:29:45
[27]: @jblow-stream-2020-12-03-programming 1:52:13
[28]: @jblow-stream-2021-09-16-value 0:35:57
[29]: @jblow-stream-2021-09-16-value 0:35:00
[30]: @jblow-stream-2021-09-16-value 0:37:04
[31]: @jblow-stream-2021-09-16-value 0:39:33
[32]: @jblow-stream-2020-12-03-compiler-bug-fixin-maybe-string-surgery 0:09:25
[33]: @jblow-2017-07-27-compiler-debugging-message-phase-loop 0:50:34
[34]: @jblow-stream-2021-03-21-compiler-programming 4:17:01
[35]: @jblow-stream-2021-03-21-compiler-programming 4:18:06
[36]: @jblow-2015-05-08-replacing-printf-part-3 0:02:24
[37]: @onelivesleft/jai-cookbook compiling/generate_code_for_tags.jai:59
[38]: @raphael-luba-2026-05-14-jai-compiler-bug-smashing-party 1:08:45
[39]: @jblow-stream-2021-03-21-compiler-programming 4:19:51
[40]: @tsoding-daily-2025-01-18-jai-situation-insane 1:06:36
[41]: @nwcpp-northwest-c-2024-10-22-productive-programming-jai-programming-language 0:34:59
[42]: @jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one-m5ghhq8wlec 1:25:44
[43]: @lambdaconf-2025-07-09-jonathan-blow-jai-demo-design-explanation 0:12:17
[44]: @jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one-m5ghhq8wlec 1:26:43
[45]: @jblow-stream-2019-01-29-compiler-progress-report-demo 1:55:21
[46]: @valigo-2025-11-05-systems-programming-linux-jai-test-runner 0:35:17
[47]: @jblow-stream-2021-03-25-shipping-bugsnax-may-be-involved 1:09:02
