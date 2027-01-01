# Plugins and test runners

Metaprogram plugins and test runners.

## Metaprogram plugins

Compiler plugins can execute arbitrary computation at compile time.[1]

### Setup

A metaprogram that imports `Metaprogram_Plugins` calls `init_plugins()`, even with an empty list of plugins. The call fills in the placeholder that holds the code importing and creating the requested plugins, so a metaprogram that imports the module without calling it does not compile.[2]

### Usage

A plugin may store long-term state in a custom struct, and on entry to its functions the `*Metaprogram_Plugin` pointer is cast to that struct to access the state. A program can invoke several metaprogram plugins programmatically from its custom metaprogram.[3][4]

## Test framework

A test framework can be written as a metaprogram plugin and added to an ordinary program. Such a plugin can give the test runner a workspace of its own, and it discovers tests by metaprogramming: it reads the declarations of each workspace and selects procedures whose names begin with `test`.[5][6][7]

## Test runner

A runner written this way can produce one executable that starts the separately compiled test executables.[8]

## Extensions

[Metaprogram extensions](../extensions/metaprogram-extensions.md): plugins and tests.

[1]: @jblow-stream-2020-12-04-more-kompilerkleanup 1:21:11
[2]: @jblow-stream-2025-07-14-compiler-game-programming 0:58:40
[3]: @jblow-stream-2025-07-14-compiler-game-programming 1:42:22
[4]: @valigo-2026-06-16-power-simplicity-jai 0:36:52
[5]: @valigo-2025-11-05-systems-programming-linux-jai-test-runner 2:09:13
[6]: @valigo-2025-10-15-test-runner-from-scratch-advanced 0:22:27
[7]: @jblow-stream-2019-01-29-compiler-debugging-simplification-programming 0:30:54
[8]: @valigo-2025-10-15-test-runner-from-scratch-advanced 3:16:44
