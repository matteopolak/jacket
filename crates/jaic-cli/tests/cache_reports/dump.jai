// `run` prints what the messages of the workspace that builds `file` hold. The test adds the `#run`.
#import "Basic";
#import "Program_Print";
#import "Compiler";

n_name :: (e: *Code_Node) -> string {
    if !e return "null";

    d := cast(*Code_Declaration) e;
    if e.kind == .DECLARATION return tprint("decl %", d.name);
    if e.kind == .PROCEDURE_HEADER return tprint("header %", (cast(*Code_Procedure_Header) e).name);

    return tprint("%", e.kind);
}

ty :: (t: *Type_Info) -> string {
    if !t return "-";
    return tprint("%:%", t.type, t.runtime_size);
}

item :: (label: string, t: *$T) {
    b: String_Builder;

    print_expression(*b, cast(*Code_Node) t.expression);
    s := builder_to_string(*b);

    print("  % % % sub % len % %:%\n", label, n_name(cast(*Code_Node) t.expression), ty((cast(*Code_Node) t.expression).type), t.subexpressions.count, s.count, t.expression.location.l0, t.expression.location.c0);
    for t.subexpressions print("%/% ", it.kind, ty(it.type));

    print("\n");
}

run :: (file: string) {
    set_build_options_dc(.{ do_output = false });
    w := compiler_create_workspace("program");
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, w);
    compiler_begin_intercept(w, .DO_PERFORMANCE_REPORT_RUNS | .DO_PERFORMANCE_REPORT_POLYMORPHS);
    add_build_file(file, w);

    while true {
        m := compiler_wait_for_message();
        if m.workspace != w continue;

        print("MSG %\n", m.kind);

        if m.kind == {
            case .FILE;
                f := cast(*Message_File) m;

                print("  % %\n", f.fully_pathed_filename, f.from_a_string);
            case .IMPORT;
                f := cast(*Message_Import) m;

                print("  % % %\n", f.module_name, f.fully_pathed_filename, f.module_type);
            case .PHASE;
                f := cast(*Message_Phase) m;

                print("  % waiting % libs % %\n", f.phase, f.num_items_waiting_to_typecheck, f.system_libraries, f.user_libraries);
            case .PERFORMANCE_REPORT; f := cast(*Message_Performance_Report) m;

                print("  runs %\n", f.run_directive_report.records.count);
                print("  poly % % %\n", f.polymorph_report.num_solves_invoked, f.polymorph_report.num_solves_used, f.polymorph_report.records.count);
                for f.polymorph_report.records print("    % % %\n", it.num_call_sites, it.num_deduplications_by_constants, it.distinct_polymorphs.count);

                print("  bytecode % %\n", f.bytecode_report.num_calls_total, f.bytecode_report.num_instructions_total);
            case .TYPECHECKED; t := cast(*Message_Typechecked) m;

                print("  counts % % % % %\n", t.declarations.count, t.procedure_headers.count, t.procedure_bodies.count, t.structs.count, t.all.count);
                for *t.declarations item("D", it);
                for *t.procedure_headers item("H", it);
                for *t.procedure_bodies item("B", it);
                for *t.structs item("S", it);
            case .COMPLETE; print("  %\n", (cast(*Message_Complete) m).error_code);
            case;
        }

        if m.kind == .COMPLETE break;
    }

    compiler_end_intercept(w);
}

main :: () {}
