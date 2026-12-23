# Environment variables

The Jacket tools read environment variables to find a standard library or native libraries, to tune a build, to hand a setting from one tool to another and to follow conventions such as `NO_COLOR`. All of them are listed, with their defaults and which programs read them, in the [reference](../reference/tools.md#environment-variables), which is generated from the code and so can't fall behind it.

A few rules hold for every one. A variable that is set has to work: if `JAIC_STDLIB`, `JAIC_NATIVE_LIBS`, `LLVM_PREFIX` or `SDKROOT` names a folder that isn't there, or `MACOSX_DEPLOYMENT_TARGET` doesn't parse, you get an error that names the variable and says how to fix it, rather than a tool that quietly looks somewhere else. An empty value counts as unset, which matters in PowerShell 7.5, where an unset variable is passed on as an empty one. A relative path is resolved once, where it's read, and from the working directory, except that `JACKET_OUTPUT_DIR`, the `native-libs/` lookup and the test prerequisites take it from the checkout the standard library is in.

The reference covers what the tools and installers read, standard variables such as `PATH`, `HOME` and `CI` included, in a group of their own. Programs you build read what they like with `getenv`, and the standard library's modules document their own (`JAI_IO_*`, `JACKET_PG_*` and so on).

For what particular variables change, see [colours and layout](diagnostics.md#colors-and-layout), [where output goes](output-folder.md) and [which compiler and libraries are used](prerequisites.md).
