// Queries and controls x86-64 CPU features, and wraps the processor's timing, random-number, prefetch and
// fence instructions.
//
// - [get_cpu_info] reads the running CPU's vendor and feature bits into a [Cpu_X86]; [check_feature] tests one [x86_Feature_Flag].
// - [get_machine_options_x86] gives the feature words of a build-options struct, which [enable_feature] and [disable_feature] edit.
// - [rdtsc], [rdtscp], [rdrand] and [rdseed] read hardware counters and random sources.
// - [prefetch], [pause], [sfence], [lfence] and [mfence] are cache and ordering hints.
//
// The instruction wrappers are `#expand` procedures that assemble inline and are only valid when compiling
// for x64. [prefetch] and [pause] compile to nothing on other CPUs, and [get_cpu_info] reports no features
// there.

// Canonical types are declared in this module instance; private helpers stay local.
#load "../internal/machine/x64-types.jai";
#load "../internal/machine/x64-query.jai";
#load "../internal/machine/x64-hints.jai";
#load "../internal/machine/x64-counters.jai";
