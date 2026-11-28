// A small alternative to `Default_Metaprogram` for programs that need only source files and a few options,
// with no plugins.
//
// [build] takes the source files and the options `-release`, `-no_cwd`, `-x64` and `-llvm` from the
// compile-time command line. Other options are ignored.

// Returns whether `path` starts with `/` or `\`, or is at least three bytes long with `:` as its second byte.
// The empty string is not absolute. A heuristic: drive letters are not validated.
is_absolute_path :: Impl.is_absolute_path;
// Compiles the sources named on the compile-time command line into an executable in a workspace called `Target
// Program`, and returns when the workspace is set up.
//
// The first source decides the executable's name and folder. Unless `-no_cwd` is given, the working directory
// moves to that source's folder and the other relative sources are rewritten to still point at their files.
// `-release` selects optimized output without stack traces. If the workspace can't be created, prints a
// message and returns.
build :: Impl.build;

#scope_file
Impl :: #import "internal/build/minimal";
