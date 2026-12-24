// The Linux processor counts, read from sysfs trees made up for machines this one is not.
// Ours: processor counts from made-up sysfs trees with several cores and threads
#import "Extensions/Testing";

sibling_threads_are_one_physical_processor :: () {
    #if OS == .LINUX {
        root := sysfs("smt", "0-7");
        defer delete_directory(root);
        for 0..7 add_cpu(root, it, tprint("%,%", it % 4, it % 4 + 4));

        expect_counts(root, all_physical = 4, all_logical = 8, fast_physical = 4, fast_logical = 8);
    }
} @test

// An Intel hybrid chip: two performance cores with two threads each, four efficiency cores, one of them offline.
performance_counts_leave_out_efficiency_cores :: () {
    #if OS == .LINUX {
        root := sysfs("hybrid", "0-6");

        defer delete_directory(root);
        add_cpu(root, 0, "0-1");
        add_cpu(root, 1, "0-1");
        add_cpu(root, 2, "2-3");
        add_cpu(root, 3, "2-3");
        for 4..6 add_cpu(root, it, tprint("%", it));

        put(root, "devices/cpu_core/cpus", "0-3\n");

        expect_counts(root, all_physical = 5, all_logical = 7, fast_physical = 2, fast_logical = 4);
    }
} @test

// Arm chips say how fast each processor is: the fastest ones are the performance processors.
performance_counts_follow_processor_capacity :: () {
    #if OS == .LINUX {
        root := sysfs("capacity", "0-3,5");

        defer delete_directory(root);

        for int.[0, 1, 2, 3, 5] {
            add_cpu(root, it, tprint("%", it));
            put(root, tprint("devices/system/cpu/cpu%/cpu_capacity", it), ifx it < 2 then "1024\n" else "446\n");
        }

        expect_counts(root, all_physical = 5, all_logical = 5, fast_physical = 2, fast_logical = 2);
    }
} @test

a_tree_without_topology_is_reported :: () {
    #if OS == .LINUX {
        root := sysfs("empty", "0-1");
        defer delete_directory(root);

        _, success := Processors_Linux.count_processors(root, .ALL_PHYSICAL);
        expect(!success);
    }
} @test

#scope_file

#if OS == .LINUX {
    #import "Basic";
    #import "File";
    #import "File_Utilities";

    Files :: #import "Extensions/File";
    Processors_Linux :: #import "internal/system-info/linux-processors";

    sysfs :: (name: string, online: string) -> string {
        root := tprint("%/jai-processors-%", Files.temp_root(), name);
        delete_directory(root);
        put(root, "devices/system/cpu/online", tprint("%\n", online));
        return root;
    }

    add_cpu :: (root: string, cpu: int, siblings: string) {
        put(root, tprint("devices/system/cpu/cpu%/topology/thread_siblings_list", cpu), tprint("%\n", siblings));
    }

    put :: (root: string, path: string, text: string) {
        full := tprint("%/%", root, path);
        parts := full;

        for < 0..parts.count - 1 if parts[it] == #char "/" {
            parts.count = it;
            break;
        }

        expect(make_directory_if_it_does_not_exist(parts, recursive = true));
        expect(write_entire_file(full, text));
    }

    expect_counts :: (root: string, all_physical: s32, all_logical: s32, fast_physical: s32, fast_logical: s32) {
        check :: (root: string, kind: type_of(Processors_Linux.Processor_Kind.ALL_LOGICAL), wanted: s32, location := #caller_location) {
            count, success := Processors_Linux.count_processors(root, kind);
            expect(success && count == wanted, loc = location);
        }

        check(root, .ALL_PHYSICAL, all_physical);
        check(root, .ALL_LOGICAL, all_logical);
        check(root, .PERFORMANCE_PHYSICAL, fast_physical);
        check(root, .PERFORMANCE_LOGICAL, fast_logical);
    }
}
