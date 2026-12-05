#if OS == .WINDOWS {
    #import "Basic";
    D :: #import "Debug";

    compile_contract :: () {
        presence: #type () -> bool = D.is_debugger_present;
        capture: #type (trace: [] *void, skip: int) -> int = D.backtrace;
        symbols: #type (trace: [] *void, n: int) -> [] string = D.backtrace_symbols;
        probe: #type (ptr: *void) -> bool = D.is_valid_pointer;

        assert(presence != null && capture != null && symbols != null && probe != null);
        initialize: #type () = D.init;
        enable: #type (interactive: bool) = D.enable_signal_handler;
        disable: #type () = D.disable_signal_handler;

        assert(initialize != null && enable != null && disable != null);
    }
}
