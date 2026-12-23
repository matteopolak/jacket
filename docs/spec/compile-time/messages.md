# The compiler message loop

`compiler_wait_for_message`, message kinds and intercepting a build.

## Retrieving messages

`compiler_wait_for_message()` returns the next message from the compiler to its caller. Each call releases the message delivered by the previous call. A message records the workspace that produced it, and the call receives messages from every intercepted workspace.[1][2][3]

A caller normally invokes the function repeatedly inside a loop. A returned value that tests false means that no messages remain, so the loop stops at that point.[4][5]

```jai
while true {
    message := compiler_wait_for_message();
    if !message break;
}
```

## Message kinds

Each message has a kind that a caller can test to choose how to handle it. The kind `.COMPLETE` marks the end of compilation, but on its own it does not show whether compilation passed or failed.[6][7][1]

### Completion

Once a `COMPLETE` message has arrived, compilation of that workspace is over. Status report values are available to a metaprogram while it handles the `COMPLETE` message.[4][8]

### Phase messages

Each time compilation reaches a new step of the compilation phase enum, the compiler sends a phase message. The steps include the point at which all source code has been parsed, the point at which type checking has covered everything it can, and the point at which all target code has been built. When custom linking is enabled, the compiler also sends a `READY_FOR_CUSTOM_LINK_COMMAND` phase message.[9][10][11][12]

### Declaration messages

A `TYPECHECKED` message is sent each time some code finishes type checking, and that code's declarations can then be inspected. A `FILE` message is sent once for each file loaded for compilation, so importing one module usually produces one or more `FILE` messages. A `TYPECHECKED` message carries the syntax tree of each procedure it lists, with type annotations.[13][14][15]

### Type checking completion

The `TYPECHECKED_ALL_WE_CAN` message includes `num_items_waiting_to_typecheck`. A value of 0 means nothing is waiting, and the target workspace has no remaining work. If a metaprogram adds code while compilation runs, the compiler parses and type checks that code and then reports the phase again.[16][17]

## Message order

The compiler delivers messages in a defined order. Message handlers are not guaranteed to run ahead of other ready-to-compile expressions. After type checking, a message lists what exists in the program for metaprograms. After the compiler sends a message, it waits until its recipients have seen and acknowledged it.[18][19][20][21]

## Intercepting a build

Compilation and type-checking events can be hooked by a build script, which processes them while the compiler runs. Through the messages it receives, a metaprogram can read or change code. A metaprogram can also follow status reports about the target program during the build.[22][23][24]

A metaprogram begins interception by calling `compiler_begin_intercept`. Interception can be restricted to declarations that have notes, or it can cover every message.[25][26]

`compiler_wait_for_message` has no form with a timeout: it returns when there is a message or no more can come.

## Ending interception

Calling `compiler_end_intercept` with a workspace ends interception for that workspace. A metaprogram that does so before receiving `COMPLETE` clears the messages that are still waiting.[27][28]

```jai
compiler_end_intercept(w);
```

[1]: @jblow-stream-2022-07-31-value-go-brrrrrrr 0:13:44
[2]: @jblow-stream-2019-01-29-game-engine-programming-compile-time-checks 1:03:24
[3]: @jblow-stream-2019-09-04-compiler-game-bug-divestment-program-qh0e7yvpss 0:24:00
[4]: @jblow-stream-2023-06-29-try-editor 0:36:13
[5]: @jblow-stream-2019-01-29-saturday-night-compiler-improvement-stream-party 1:12:22
[6]: @unofficial-abner-coimbre-2019-01-11-4-jai-wednesday-tagging-your-code 0:15:07
[7]: @nuno-afonso-2020-01-29-joy-programming-jai-part-11-advanced 0:07:31
[8]: @jblow-stream-2023-03-30-highlight-programming-language-q 0:32:20
[9]: @jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one-m5ghhq8wlec 1:29:55
[10]: @jblow-stream-2023-06-14-compiler-de-buge 0:17:04
[11]: @unofficial-abner-coimbre-2019-01-11-4-jai-wednesday-tagging-your-code 0:14:32
[12]: @jblow-stream-2019-01-29-short-pre-workday-livestream-custom-link 0:20:00
[13]: @jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one-m5ghhq8wlec 1:31:34
[14]: @jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one-m5ghhq8wlec 1:32:54
[15]: @jblow-clips-2026-10-11-jais-goal-1-million-lines-per 0:15:58
[16]: @jblow-stream-2021-03-25-shipping-bugsnax-may-be-involved 1:09:30
[17]: @valigo-2026-06-16-power-simplicity-jai 0:14:11
[18]: @jblow-stream-2020-12-03-programming 1:52:13
[19]: @jblow-stream-2021-03-21-compiler-programming 4:16:40
[20]: @jblow-stream-2020-06-22-programming-discussion-making-programming 2:21:01
[21]: @jblow-stream-2020-06-22-programming-discussion-making-programming 2:21:22
[22]: @tsoding-daily-2025-01-18-jai-situation-insane 1:06:36
[23]: @nwcpp-northwest-c-2024-10-22-productive-programming-jai-programming-language 0:34:59
[24]: @jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one-m5ghhq8wlec 1:25:44
[25]: @lambdaconf-2025-07-09-jonathan-blow-jai-demo-design-explanation 0:12:17
[26]: @jblow-stream-2019-01-29-compiler-progress-report-demo 1:55:21
[27]: @valigo-2025-11-05-systems-programming-linux-jai-test-runner 0:35:17
[28]: @jblow-stream-2021-03-25-shipping-bugsnax-may-be-involved 1:09:02
