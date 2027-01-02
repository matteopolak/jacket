# Maintainer documentation

How to change the compiler, the standard library and the tools. Pages for people using jacket start at the [documentation index](../README.md).

## Start here

- [Build from source](../building.md)
- [Development](tools/development.md): commands, git hooks, dependencies and CI
- [Testing](tools/testing.md): which tests to run and how to add one

## Compiler and native back ends

- [Architecture](compiler/architecture.md), [the `direct` backend](compiler/direct-backend.md): how a compile works and where each crate fits
- [Typed lowering plan](compiler/typed-lowering-plan.md): the working plan for splitting checking from lowering
- The module docs of `crates/jaic`, `crates/jaic-llvm`, `crates/jaic-direct` and `crates/jaic-native` describe the details.
- Each script under `tools/` describes itself in its docstring, and `tools/README.md` lists them.

## Standard library

- [How Extensions are organized](stdlib/organization.md)
- [Writing doc comments](stdlib/doc-comments.md)
- [API guidelines for Extensions](stdlib/api-guidelines.md)
- [C library bindings](tools/native-bindings.md)

## Other tasks

- [Benchmarks and profiling](tools/benchmarks.md)
- [Upstream corpus](tools/upstream-corpus.md)
- [Releases](tools/releases.md)
- [The README's terminal images](../assets/readme/screens.md)

## Writing these pages

Each kind of page has a shape, and a section with nothing to say is left out:

- **Tool:** what it is for, a short working example, a section per task with the commonest first, configuration, errors, and a link to the flag reference.
- **Module:** what it is for, a runnable example with its output, a section per task, errors and ownership, limits, credits, and a link to the API page.
- **Target:** what to install, the command that builds and runs, what differs, limits and errors.
- **Maintainer:** how the parts fit and why, at the level of crates and modules, and the commands you type. Leave file names, function names and walkthroughs to the code.
- **Spec:** one line on the construct, a section per group of rules with citations, errors and sources.

Write to a colleague who programs, in full sentences. State facts and steps, and leave out taglines, praise, plans and remarks about the page itself. Headings name the subject or task. User pages don't mention crates, source files, tests, CI or timings. Compile every example you write, and check option names and limits against the code. Before moving a page or a heading, search the repository for links to it.
