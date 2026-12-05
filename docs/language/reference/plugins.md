# Plugins and test runners

Metaprogram plugins and test runners.

At compile time, compiler plugins can execute arbitrary computation. [@jblow-stream-2020-12-04-more-kompilerkleanup, 1:21:11]

## Metaprogram plugins

### Setup

Compilation fails when a program imports `Metaprogram_Plugins` and does not call `init_plugins()`. [@jblow-stream-2025-07-14-compiler-game-programming, 0:58:40]

Calling `init_plugins()` fills the `PLUGIN_INIT_STRING` placeholder. [@jblow-stream-2025-07-14-compiler-game-programming, 0:58:40]

### Plugin state

A plugin may store long-term state in a custom struct, and on entry to its functions the `*Metaprogram_Plugin` pointer is cast to that struct to access the state. [@jblow-stream-2025-07-14-compiler-game-programming, 1:42:22]

### Invocation

A program can invoke several metaprogram plugins programmatically from its custom metaprogram. [@valigo-2026-06-16-power-simplicity-jai, 0:36:52]

### Restrictions

Inside a macro, the body of a procedure handed over as code cannot be reached. [@valigo-2025-11-05-systems-programming-linux-jai-test-runner, 2:16:18]

## Test framework

When a regular Jai program is compiled, the testing framework is appended to it as a metaprogram plugin. [@valigo-2025-11-05-systems-programming-linux-jai-test-runner, 2:09:13]

The metaprogram plugin gives the test runner a new workspace of its own. [@valigo-2025-10-15-test-runner-from-scratch-advanced, 0:22:27]

### Test discovery

Tests are discovered by metaprogramming: the suite scans every workspace and selects procedures whose names begin with `test`. [@jblow-stream-2019-01-29-compiler-debugging-simplification-programming, 0:30:54]

## Test runner

The test runner produces a master executable that invokes the test executables, which are compiled separately. [@valigo-2025-10-15-test-runner-from-scratch-advanced, 3:16:44]

Each thread runs one test at a time. [@valigo-2025-10-19-test-runner-from-scratch-advanced, 2:09:48]

The test runner reads a test's result from the context once that test has finished. [@valigo-2025-10-19-test-runner-from-scratch-advanced, 2:10:57]
