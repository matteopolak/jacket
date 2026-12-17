# Environment variables

The Jacket tools read environment variables for a few jobs: pointing at a standard library or a native library folder, tuning a build, handing a setting from one tool to another, and following common conventions such as `NO_COLOR`. The [reference](../reference/tools.md#environment-variables) lists every variable with its default and the programs that read it. It is generated from the code, so it is always current.

## How the tools treat a variable

- **A variable that is set must work.** A missing folder (`JAIC_STDLIB`, `JAIC_NATIVE_LIBS`, `LLVM_PREFIX`, `SDKROOT`) or a value that does not parse (`MACOSX_DEPLOYMENT_TARGET`) is an error that names the variable and says how to fix it. The tool does not quietly try the next place.
- **An empty value counts as unset.** `VAR=` behaves like no variable at all. This matters in PowerShell 7.5, which passes an empty value for an unset one.
- **A relative path is resolved once, where the variable is read.** `JACKET_OUTPUT_DIR` is the one exception: a relative value is placed below the checkout the standard library is in, not below the working directory. The same holds for the `native-libs/` lookup and the test prerequisites.
- **The page covers what the tools and the installers read.** Programs you build read their own variables with `getenv`, and the standard library's modules document the ones they read (`JAI_IO_*`, `JACKET_PG_*` and so on).
- **Standard variables are listed too.** `PATH`, `HOME`, `NO_COLOR`, `CI` and the like appear in the reference's *Standard variables* group, so it shows everything the tools consult.

## Where to look

- Colors and layout of messages: [diagnostics](diagnostics.md#colors-and-layout).
- Where output goes: [output folder](output-folder.md).
- Which compiler, standard library and native libraries are used: [prerequisites](prerequisites.md).

The code that declares and reads the variables is described in [the environment registry](../maintainers/tools/environment-registry.md).
