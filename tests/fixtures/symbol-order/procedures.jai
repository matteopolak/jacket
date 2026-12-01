// What a metaprogram hears about procedures, the `#dump` text and the polymorph report must not
// depend on how the compiler numbers procedures.
#import "Basic";
#import "Compiler";

TARGET :: #string JAI
#import "Basic";

twice :: (x: $T) -> T { return x + x; }
pick :: (a: $T, b: T) -> T { if a < b return a; return b; }
apply :: (f: (int) -> int, x: int) -> int { return f(f(x)); }
inc :: (x: int) -> int { return x + 1; }
compute :: () -> int { return twice(20) + pick(3, 4); }
traced :: (x: int) -> int #dump { return apply(inc, x) * 2; }

VALUE :: #run compute();

main :: () {
    print("% % % % %\n", VALUE, twice(1), twice(2.5), pick(1.5, 0.5), traced(1));
}
JAI

#run {
    w := compiler_create_workspace("target");
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, w);
    compiler_begin_intercept(w, .DO_PERFORMANCE_REPORT_POLYMORPHS);
    add_build_string(TARGET, w);

    while true {
        message := compiler_wait_for_message();

        if message.kind == {
            case .TYPECHECKED;
                checked := cast(*Message_Typechecked) message;
                for checked.procedure_headers print("header %\n", it.expression.name);
                for checked.procedure_bodies print("body %\n", it.expression.header.name);
            case .DEBUG_DUMP;
                print("%\n", (cast(*Message_Debug_Dump) message).dump_text);
            case .PERFORMANCE_REPORT;
                polys := (cast(*Message_Performance_Report) message).polymorph_report;
                for polys.records if it.source {
                    print("polymorph % calls % instances %\n", it.source.name, it.num_call_sites, it.distinct_polymorphs.count);
                }
        }

        if message.kind == .COMPLETE break;
    }

    compiler_end_intercept(w);
}

main :: () {}
