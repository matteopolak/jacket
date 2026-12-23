# Plugins and test runners

Metaprogram plugins and test runners.

## Metaprogram plugins

Compiler plugins can execute arbitrary computation at compile time.[1]

### Setup

A metaprogram that imports `Metaprogram_Plugins` calls `init_plugins()`, even with an empty list of plugins. The call fills in the placeholder that holds the code importing and creating the requested plugins, so skipping it leaves the plugins uninitialized.[2]

### Usage

A plugin may store long-term state in a custom struct, and on entry to its functions the `*Metaprogram_Plugin` pointer is cast to that struct to access the state. A program can invoke several metaprogram plugins programmatically from its custom metaprogram. Inside a macro, the body of a procedure handed over as code cannot be reached.[3][4][5]

## Test framework

A test framework can be written as a metaprogram plugin and added to an ordinary program. Such a plugin can give the test runner a workspace of its own, and it discovers tests by metaprogramming: it reads the declarations of each workspace and selects procedures whose names begin with `test`. jaic builds no test framework into a program; `jacket test` is a separate tool.[6][7][8]

## Test runner

A runner written this way produces a master executable that invokes the test executables, which are compiled separately. Each thread runs one test at a time. The test runner reads a test's result from the context once that test has finished.[9][10][11]

[1]: @jblow-stream-2020-12-04-more-kompilerkleanup 1:21:11
[2]: @jblow-stream-2025-07-14-compiler-game-programming 0:58:40
[3]: @jblow-stream-2025-07-14-compiler-game-programming 1:42:22
[4]: @valigo-2026-06-16-power-simplicity-jai 0:36:52
[5]: @valigo-2025-11-05-systems-programming-linux-jai-test-runner 2:16:18
[6]: @valigo-2025-11-05-systems-programming-linux-jai-test-runner 2:09:13
[7]: @valigo-2025-10-15-test-runner-from-scratch-advanced 0:22:27
[8]: @jblow-stream-2019-01-29-compiler-debugging-simplification-programming 0:30:54
[9]: @valigo-2025-10-15-test-runner-from-scratch-advanced 3:16:44
[10]: @valigo-2025-10-19-test-runner-from-scratch-advanced 2:09:48
[11]: @valigo-2025-10-19-test-runner-from-scratch-advanced 2:10:57
