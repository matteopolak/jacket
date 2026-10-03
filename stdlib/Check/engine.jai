// The checks as a module of their own. Check imports it where it exports only [get_plugin], so the checking
// procedures stay out of its scope there.
#module_parameters(CHECK_BINDINGS := true, DEBUG_BINDINGS := false);

#load "porting-check.jai";
#load "check-bindings.jai";
