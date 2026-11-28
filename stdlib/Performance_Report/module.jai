// A build plugin that prints the compiler's performance report when the build ends. Enable it with
// `+Performance_Report`.
//
// The report lists the time spent in `#run` and in bytecode generation and inlining, the number of bytecode
// instructions and calls, each `#run` by elapsed time, and the polymorph solves. It warns instead if the
// compiler sent no report.

#load "../internal/developer-tools/performance-report.jai";
