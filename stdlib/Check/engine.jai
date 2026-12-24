// The checks as a module of their own. Check imports it where it exports only [get_plugin], so the checking
// procedures stay out of its scope there.
// Sources: [@jblow-stream-2026-02-07-slow-day-lets-get-it-done, 1:19:22], [@jblow-stream-2025-02-22-compiler-refactoring-improving-some-internal, 2:37:25], [@jblow-stream-2023-10-22-delivering-value-people, 0:24:34]
#module_parameters(CHECK_BINDINGS := true, DEBUG_BINDINGS := false);

#load "porting-check.jai";
#load "check-bindings.jai";
