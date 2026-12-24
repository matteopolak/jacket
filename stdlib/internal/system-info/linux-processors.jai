// Counts a Linux machine's processors from the files under `root`, the sysfs mount (`/sys` on a running system).
#import "Basic";
#import "File";
Processors :: #import "internal/system-info/processors";

Processor_Kind :: Processors.Processor_Kind;

// The online processors of a kind. A physical processor is counted at the first of its threads. The performance
// ones are those Intel's hybrid chips list as cores; elsewhere those of the highest capacity, which is all of
// them when the kernel gives no capacities. False when the online list or a thread list cannot be read.
count_processors :: (root: string, kind: Processor_Kind) -> count: s32, success: bool {
    online, found := read_line(tprint("%/devices/system/cpu/online", root));
    if !found return 0, false;

    cpus, parsed := parse_cpu_list(online);
    if !parsed return 0, false;

    if kind == .PERFORMANCE_PHYSICAL || kind == .PERFORMANCE_LOGICAL {
        fast, listed := performance_processors(root, cpus);
        if !listed return 0, false;
        cpus = fast;
    }

    count: s32;

    for cpu: cpus {
        if kind == .ALL_PHYSICAL || kind == .PERFORMANCE_PHYSICAL {
            text, read := read_line(tprint("%/devices/system/cpu/cpu%/topology/thread_siblings_list", root, cpu));
            if !read return 0, false;

            siblings, listed := parse_cpu_list(text);
            if !listed return 0, false;
            if siblings[0] != cpu continue;
        }

        count += 1;
    }

    return count, count > 0;
}

#scope_file

// A sysfs file's text without its newline, in temporary storage.
read_line :: (path: string) -> string, success: bool {
    text, ok := read_entire_file(path,, allocator = temp);
    if !ok return "", false;
    while text.count && text[text.count - 1] == #char "\n" text.count -= 1;
    return text, true;
}

// The processors of a kernel CPU list such as "0-3,8".
parse_cpu_list :: (list: string) -> [] s64, success: bool {
    cpus: [..] s64;
    cpus.allocator = temp;
    rest := list;

    while rest.count {
        first, ok := take_number(*rest);
        if !ok return .[], false;

        last := first;

        if rest.count && rest[0] == #char "-" {
            advance(*rest);
            last, ok = take_number(*rest);
            if !ok || last < first return .[], false;
        }

        for first..last array_add(*cpus, it);

        if rest.count {
            if rest[0] != #char "," return .[], false;
            advance(*rest);
        }
    }

    return cpus, cpus.count > 0;
}

// The kernel numbers far fewer processors than this.
take_number :: (text: *string) -> s64, success: bool {
    value: s64;
    digits: int;

    while text.count && text.data[0] >= #char "0" && text.data[0] <= #char "9" {
        value = value * 10 + (text.data[0] - #char "0");
        if value > 0xffffff return 0, false;
        digits += 1;
        advance(text);
    }

    return value, digits > 0;
}

performance_processors :: (root: string, online: [] s64) -> [] s64, success: bool {
    fast: [..] s64;
    fast.allocator = temp;

    hybrid, found := read_line(tprint("%/devices/cpu_core/cpus", root));
    if found {
        cores, parsed := parse_cpu_list(hybrid);
        if !parsed return .[], false;
        for online if array_find(cores, it) array_add(*fast, it);
        return fast, true;
    }

    best: s64;

    for online {
        // No file: the kernel does not rank this machine's processors.
        capacity: s64;
        text, ranked := read_line(tprint("%/devices/system/cpu/cpu%/cpu_capacity", root, it));

        if ranked {
            value, ok := take_number(*text);
            if !ok return .[], false;
            capacity = value;
        }

        if capacity > best {
            best = capacity;
            fast.count = 0;
        }

        if capacity == best array_add(*fast, it);
    }

    return fast, true;
}
