// The case table a generated harness hands to `run_cases`, and its command line.

// One fuzzed procedure: its name for `--only` and the output, and the call to make with a seeded
// [Rng].
Case :: struct {
    name: string;
    run: (r: *Rng);
    pointers: bool; // copied to `Rng.pointers`: pointer arguments get fresh allocations
    nullable: bool; // copied to `Rng.nullable`: pointer arguments may also be null
}

// Arguments (after `--`): --seed N, --count N (seeds per case), --only NAME, --max-len N, --list.
// Each case runs over an allocator that releases, when the case ends, whatever it allocated with
// `context.allocator` and did not free. A case keeps no such memory for a later one.
//
// Prints `CASE <name> <seed> <max_len>` before every call so the last line names the culprit when
// the process dies, and `DONE <calls>` at the end. Returns the process exit code.
run_cases :: (cases: [] Case) -> s32 {
    seed: s64 = 1;
    count: s64 = 100;
    max_len: s64 = 256;
    only := "";
    list := false;

    arguments := get_command_line_arguments();
    i := 1;

    while i < arguments.count {
        name := arguments[i];

        i += 1;

        if name == "--list" {
            list = true;
            continue;
        }

        if i >= arguments.count {
            print("missing value for %\n", name);
            return 2;
        }

        value := arguments[i];

        i += 1;
        number, ok := to_integer(value);

        if name == {
            case "--only"; only = value;
            case "--seed"; seed = number;
            case "--count"; count = number;
            case "--max-len"; max_len = number;
            case;
                print("unknown argument %\n", name);
                return 2;
        }

        if name != "--only" && !ok {
            print("bad number for %: %\n", name, value);
            return 2;
        }
    }

    if list {
        for cases print("%\n", it.name);
        return 0;
    }

    if only.count {
        found := false;
        for cases if it.name == only found = true;

        if !found {
            print("no case named %\n", only);
            return 2;
        }
    }

    r: Rng;
    r.max_len = max_len;
    calls: s64 = 0;

    for step: 0..count - 1 {
        for cases {
            if only.count > 0 && it.name != only continue;

            case_seed := seed + step;

            rng_seed(*r, cast(u64) case_seed);
            r.pointers = it.pointers;
            r.nullable = it.nullable;
            print("CASE % % %\n", it.name, case_seed, max_len);
            run_case(it, *r);
            calls += 1;
        }
    }

    print("DONE %\n", calls);

    return 0;
}

// Coverage-guided mode. The program is built with `-sanitize fuzzer` (SanitizerCoverage plus the
// libFuzzer engine without its `main`); `run_engine` hands the engine control, and it calls
// `engine_input` with each input. Command line: libFuzzer's own flags and corpus directories,
// plus `--only NAME` to fuzz one case and `--trace` to print each input's case name (to learn
// which case a stored crash belongs to). The first input byte picks the case.
//
//   harness corpus/ -max_len=1024 -max_total_time=60 -artifact_prefix=crashes/
run_engine :: (cases: [] Case) -> s32 {
    if cases.count == 0 {
        print("no cases to fuzz\n");
        return 2;
    }

    engine_cases = cases;
    engine_only = -1;

    // The engine calls back from C, where a plain `push_context` has no temporary storage: `talloc`
    // would take from the heap and no case's end would give it back. The inputs get storage of
    // their own, so emptying it leaves what the caller keeps in its temporary storage.
    set_initial_data(*engine_temporary, engine_temporary_data.count, engine_temporary_data.data);
    engine_context = context;
    engine_context.temporary_storage = *engine_temporary;

    arguments := get_command_line_arguments();
    forwarded: [..] *u8;
    i := 0;

    while i < arguments.count {
        if arguments[i] == "--only" && i + 1 < arguments.count {
            for cases if it.name == arguments[i + 1] engine_only = it_index;

            if engine_only < 0 {
                print("no case named %\n", arguments[i + 1]);
                return 2;
            }

            i += 2;
            continue;
        }

        if arguments[i] == "--trace" {
            engine_trace = true;
            i += 1;
            continue;
        }

        array_add(*forwarded, to_c_string(arguments[i]));
        i += 1;
    }

    array_add(*forwarded, null);

    count := cast(s32) (forwarded.count - 1);
    argv := forwarded.data;

    return LLVMFuzzerRunDriver(*count, *argv, engine_input);
}

#scope_file

engine_runtime :: #system_library "libc"; @native(external)

LLVMFuzzerRunDriver :: (argc: *s32, argv: ***u8, callback: (data: *u8, size: u64) -> s32 #c_call) -> s32 #foreign engine_runtime;

engine_cases: [] Case;
engine_only: s64;
engine_trace: bool;
engine_rng: Rng;
engine_context: #Context;
engine_temporary: Temporary_Storage;
engine_temporary_data: [65536] u8;

// A harness keeps none of what a procedure returns, so whatever a case allocated and did not free is
// released when it ends. Otherwise a long run grows until it is out of memory.
run_case :: (c: Case, r: *Rng) {
    outer := context.allocator;

    case_outer = outer;
    case_live.allocator = outer;
    // The list of the case's own allocations outlives the case, so it stays out of what is released.
    r.live.allocator = outer;

    tracked := context;
    tracked.allocator = .{ case_allocator_proc, null };

    push_context tracked {
        c.run(r);
        case_end(r);
    }

    for case_live outer.proc(.FREE, 0, 0, it_index, outer.data);

    table_reset(*case_live);
}

// Passes every request on to the allocator the case runs over and records what it has not freed yet.
case_allocator_proc :: (mode: Allocator_Mode, size: s64, old_size: s64, old_memory: *void, data: *void) -> *void {
    result := case_outer.proc(mode, size, old_size, old_memory, case_outer.data);

    if mode == {
        case .ALLOCATE;
            if result table_set(*case_live, result, true);
        case .RESIZE;
            // Memory from before the case stays its owner's, wherever it moves.
            removed := !old_memory || table_remove(*case_live, old_memory);

            if result && removed table_set(*case_live, result, true);
        case .FREE;
            if old_memory table_remove(*case_live, old_memory);
        case; // The other modes hand out no memory of the case's.
    }

    return result;
}

case_outer: Allocator;
case_live: Table(*void, bool);

engine_print_name :: (name: string) {
    print("CASE %\n", name);
}

engine_input :: (data: *u8, size: u64) -> s32 #c_call {
    push_context engine_context {
        r := *engine_rng;
        r.from_input = true;
        r.data = data;
        r.size = cast(s64) size;
        r.position = 0;

        index := engine_only;
        selector := take(r, 1);

        if index < 0 index = cast(s64) (selector % cast(u64) engine_cases.count);

        c := engine_cases[index];

        if engine_trace {
            engine_print_name(c.name);
        }

        r.pointers = c.pointers;
        r.nullable = c.nullable;
        run_case(c, r);
    }

    return 0;
}
