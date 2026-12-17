#import "Basic";
D :: #import "Debug";
N :: #import "Debug"(USE_GRAPHICS = false);
Reporting :: #import,file "../../internal/debug-state/reporting.jai";

main :: () {
    Setter :: #type (interactive: bool);
    setter: Setter = D.set_report_mode;
    previous := Reporting.interactive_reporting;

    defer D.set_report_mode(previous);

    D.set_report_mode(interactive = true);
    assert(Reporting.interactive_reporting);
    N.set_report_mode(interactive = false);
    assert(!Reporting.interactive_reporting);
    setter(true);
    assert(Reporting.interactive_reporting);
    N.set_report_mode(false);
    assert(!Reporting.interactive_reporting);

    print("ok\n");
}

// Cites: [@kevinw/peel, src/host.jai:35]
//= exit 0
