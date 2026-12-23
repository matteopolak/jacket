# Build system extensions

How `jaic` picks a code generator, and its command-line options.

Extends [The build system](../modules/build-system.md).

## Code generators

`-backend` chooses the code generator, `direct` or `llvm`. `jaic` does not read the `backend` field of `Build_Options`.

## Command-line options

`jaic -help` lists the options. The [command-line reference](../../reference/tools.md) describes each.
