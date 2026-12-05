# The compiler message loop

`compiler_wait_for_message`, message kinds and intercepting a build.

## Message type

The `Compiler_Message` definition carries the `@Volatile` mark and has to agree with the matching definitions in `Preload.jai`. [@jblow-stream-2019-09-04-prematurely-optimizing-left-pad-js, 0:33:31]

## Starting interception

The default metaprogram starts intercepting by calling `compiler begin intercept`. [@lambdaconf-2025-07-09-jonathan-blow-jai-demo-design-explanation, 0:12:17]

An option can limit a metaprogram to messages about declarations that carry notes, or let it receive messages about everything. [@jblow-stream-2019-01-29-compiler-progress-report-demo, 1:55:21]

Intercept flags control whether performance information about polymorphs is reported. [@jblow-stream-2023-08-24-chaice-cream-plus-compiler, 0:08:01]

A non-declaration handed to an external program is first represented as a declaration, so the external program only ever sees declarations. [@jblow-stream-2019-01-29-im-not-sleeping-right-now-so, 0:53:15]

A metaprogram can insert items into the program with the `insert` directive or with `compiler modify procedure`. [@jblow-stream-2021-06-29-delivering-value-people, 0:29:42]

## Receiving messages

The wait operation receives events from every workspace and is intended to return the handle of the workspace each event came from. [@jblow-stream-2019-09-04-compiler-game-bug-divestment-program-qh0e7yvpss, 0:24:00]

A loop that calls `compiler_wait_for_message` on each pass ends when the call returns no message. [@jblow-stream-2023-06-29-try-editor, 0:36:13]

```jai
while true {
    message := compiler_wait_for_message();
    if !message break;
}
```

If no message arrives within a set time, execution continues past the wait. [@unofficial-abner-coimbre-2019-01-11-4-jai-wednesday-tagging-your-code, 0:14:26]

Calling the wait operation frees the message delivered by the previous call, which lets the compiler keep moving that message through its pipeline. [@jblow-stream-2019-01-29-game-engine-programming-compile-time-checks, 1:03:24]

If the process monitoring a workspace exits, the compiler drops that workspace's messages. [@jblow-stream-2020-12-03-programming-3, 2:20:35]

## Message kinds

### Phase messages

Whenever compilation moves into a phase of the compilation phase enum, the compiler sends a message for that phase. [@jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one-m5ghhq8wlec, 1:29:55]

The phases include one for when all source code has been parsed, one for when type checking has done all it can, and one for when all target code has been built. [@jblow-stream-2023-06-14-compiler-de-buge, 0:17:04]

With custom linking enabled, a phase message named `READY_FOR_CUSTOM_LINK_COMMAND` is sent. [@jblow-stream-2019-01-29-short-pre-workday-livestream-custom-link-8c7zhwchkxo, 0:20:00]

`TYPECHECKED_ALL_WE_CAN` can be reported more than once. [@valigo-2026-06-16-power-simplicity-jai, 0:14:11]

When a metaprogram inserts code during compilation, that code is parsed and type checked before the phase is reported again. [@valigo-2026-06-16-power-simplicity-jai, 0:14:11]

The `TYPECHECKED_ALL_WE_CAN` message carries `num_items_waiting_to_typecheck`, and a value of 0 means the target workspace has no outstanding work. [@jblow-stream-2021-03-25-shipping-bugsnax-may-be-involved, 1:09:30]

### Other messages

Whenever a unit of code passes type checking, a `CODE_TYPECHECKED` message is sent, and the declarations of that code can be inspected. [@jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one-m5ghhq8wlec, 1:31:34]

Once type checking has run, the compiler sends metaprograms a message describing what the program contains. [@jblow-stream-2020-06-22-programming-discussion-making-programming, 2:21:01]

Each file loaded for compilation produces one `FILE` message. [@jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one-m5ghhq8wlec, 1:32:54]

An import of a module is generally followed by one or more `FILE` messages. [@jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one-m5ghhq8wlec, 1:32:54]

Some messages report that a file has been loaded, some carry the syntax tree of a type-checked procedure together with its type annotations, and some report that an executable is being written. [@jblow-clips-2026-10-11-jais-goal-1-million-lines-per, 0:15:58]

### Completion

The `COMPLETE` message marks the end of compilation. [@unofficial-abner-coimbre-2019-01-11-4-jai-wednesday-tagging-your-code, 0:15:07]

The `COMPLETE` message alone does not establish whether the build succeeded or failed. [@nuno-afonso-2020-01-29-joy-programming-jai-part-11-advanced, 0:07:31]

Once `COMPLETE` has arrived, the compiler's data structures are built and an executable can be generated. [@jblow-stream-2023-06-29-try-editor, 0:36:13]

A metaprogram may read the status report values that accompany `COMPLETE`. [@jblow-stream-2023-03-30-highlight-programming-language-q, 0:32:20]

## Ordering and acknowledgement

Messages about compilation arrive in a defined sequence, which is a conceptual interface separate from the compiler's internal implementation. [@jblow-stream-2020-12-03-programming, 1:52:13]

Intercepted messages carry no guarantee that they are handled before other expressions that are ready for compilation. [@jblow-stream-2021-03-21-compiler-programming, 4:16:40]

Once a message has been sent, the compiler pauses until its recipients have seen it and acknowledged it. [@jblow-stream-2020-06-22-programming-discussion-making-programming, 2:21:22]

Once a metaprogram finishes handling a message, the compiler records which waiting recipients must be resumed. [@jblow-stream-2021-09-16-value, 1:18:55]

## Ending interception

Calling `compiler.compiler_end_intercept` stops interception for the workspace given as its argument. [@valigo-2025-11-05-systems-programming-linux-jai-test-runner, 0:35:17]

```jai
compiler.compiler_end_intercept(p.tests_workspace);
```

A metaprogram that exits its loop early, before `COMPLETE` arrives, has the messages still pending discarded by `compiler_end_intercept`. [@jblow-stream-2021-03-25-shipping-bugsnax-may-be-involved, 1:09:02]
