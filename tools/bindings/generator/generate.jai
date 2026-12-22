// Writes the declarations of one stdlib binding module from pinned C headers, with Bindings_Generator.
//
// jaic generate.jai -interp -add "BINDINGS_OS :: OS;" -- MODULE OUTPUT HEADER PIN=FOLDER... [-- CLANG_ARGUMENT...]
//
// BINDINGS_OS is the system the declarations are for. OUTPUT is the declarations file and HEADER a file
// holding the comment that leads it. Each PIN=FOLDER names the folder a pinned source was fetched into.
// Arguments after `--` go to clang: the target and C library headers of another system. Each module's
// headers, defines and libraries are in `MODULES` below. Run it through `generate.py`, which fetches the
// pins and formats the result.
#import "Basic";
#import "String";
#import "File";
#import "Hash_Table";
B :: #import "Bindings_Generator"(TARGET_OS = BINDINGS_OS);

// How one module is generated. A path starts with the name of the pin it is in: `lz4/lib/lz4.h`.
Module :: struct {
    name: string;
    headers: [] string;
    includes: [] string;
    // Searched as system folders: the listed headers include from them, and their own declarations are not bound.
    system_includes: [] string;
    // The folder, within its pin, that `headers` are in.
    folder: string;
    // Headers read before the listed ones, so that they can name the types these declare, found in `system_includes`.
    forced_includes: [] string;
    // The same, when the declarations are for Windows.
    windows_forced_includes: [] string;
    // System types to bind anyway, because a listed header names them.
    system_types: [] string;
    // Passed to clang as `-D` arguments.
    defines: [] string;
    // The `#library` constant every function binds to.
    library: string;
    // Functions with a name prefix that bind to another `#library` constant, as {prefix, constant}.
    prefix_libraries: [][2] string;
    // File-scope text written before the declarations: the `#library` constant and the imports.
    preamble: string;
    // Writes `ptrdiff_t` before the preamble, as wide as a pointer on the CPU the declarations are for, for headers that
    // name the type without declaring it.
    pointer_difference: bool;
    // Text written after `#scope_export`, before the declarations: a `#library` constant that programs name in their own
    // `#foreign` declarations.
    exported: string;
    // Names to leave out, for declarations the headers keep for the library's own build.
    omit: [] string;
    // Names to leave out by prefix.
    omit_prefixes: [] string;
    // The only top-level declarations to write, by name, when the list is not empty: a module that binds a few
    // symbols of headers that declare far more. What they name from elsewhere must resolve where the file is loaded.
    only: [] string;
    // Headers whose declarations another module holds, and this one imports: each declaration from one is left out.
    shared_headers: [] string;
    // Headers whose related integer macros are also written as enums (`Bindings_Generator`'s `infer_macro_enums`).
    infer_macro_enums: [] string;
    // Integer typedefs written as enums of the macros that name their values, as {typedef, macro prefix, header}
    // (`Bindings_Generator`'s `typedef_enums_from_macros`).
    typedef_enums_from_macros: [][3] string;
    // C enums whose values are bits to combine are written as `enum_flags`.
    bit_enums_are_flags: bool;
    // C enums are enums, and each member is also an untyped integer constant under its C name, as C programs use them
    // (`Bindings_Generator`'s `enum_values_as_constants`).
    enum_constants: bool;
    // A function that takes a text as a pair of pointers (`text_begin`, `text_end`) also takes a `string`
    // (`Bindings_Generator`'s `string_pair_overloads`).
    string_pair_overloads: bool;
    // Integer parameters written as another type, as {function, parameter, type}: a parameter the header takes as a plain
    // integer that holds the values of an enum or `enum_flags` the module declares.
    parameter_types: [][3] string;
    // The same for the integer a function returns, as {function, type}.
    result_types: [][2] string;
    // C enums, by name, whose constants under their C names have the enum's type instead of being untyped integers
    // (`Bindings_Generator`'s `typed_enum_constants`).
    typed_enum_constants: [] string;
    // Pointer parameters written as a pointer to another type, as {function, parameter, type}: a parameter the header
    // takes as a pointer to a union of a 64-bit integer, which public code passes a pointer to the integer.
    pointer_parameter_types: [][3] string;
    // The same for members of records, as {record, member, type}; a `*` in the record's name stands for any text.
    member_types: [][3] string;
    // Typedefs of an integer written as an enum the module declares, as {typedef, enum}.
    typedef_types: [][2] string;
    // The headers are in the macOS SDK, which the `sdk` pin names.
    host_sdk: bool;
    // Headers whose path holds one of these are bound although they are system headers, as the umbrella header's own.
    bound_paths: [] string;
    // Enum values keep the C names and are visible in the module itself, as C programs use them.
    c_enums: bool;
    // Functions to leave out by name, for a function that a record of the same name stays beside.
    omit_functions: [] string;
    // Enums are enums, and their values are also visible in the module itself under their C names.
    typed_enums: bool;
    // Enums whose values share a prefix that the header's own last value (`CURL_LAST`) hides, as {enum, prefix}.
    enum_prefixes: [][2] string;
    // Typedefs written as the type they stand for.
    unwrap: [] string;
    // Parses the headers as C++, for COM interfaces.
    cplusplus: bool;
    // Parses the headers as Objective-C, so that classes and protocols are bound.
    objective_c: bool;
    // With `objc_methods_only`, an Objective-C class or protocol keeps only the methods `objc_methods` names, as {class,
    // selectors}: a module binds what the standard library calls and not a whole framework. A class that is not named
    // stays as a record with no methods, so that the types the others name resolve. An entry without selectors binds
    // every method of its class. A selector is written as the header does (`setTitle:`).
    objc_methods_only: bool;
    objc_methods: [] Objc_Methods;
    // The headers declare COM interfaces: their non-virtual member functions are inline helpers with no symbol.
    com_interfaces: bool;
    // `typedef int X;` next to `enum X_ { ... }`: the enum is named X and stands for the typedef.
    paired_enums: bool;
    // C++ namespaces whose members are written at file scope, and prefixes taken off every name.
    flatten: [] string;
    strip_prefix: [] string;
    // Leaves out the accessors for bitfield members; the members stay as their storage.
    omit_bitfield_helpers: bool;
    // Records and variables written under another name, as {C name, name}: a record that shares its name with a function.
    renames: [][2] string;
    // Functions written under another name and still linked under their own, as {C name, name}: a function that a
    // hand-written wrapper of the same name calls (`.["stat", "c_stat"]` writes `c_stat :: ... #foreign libc "stat";`).
    rename_functions: [][2] string;
    // Records written as a type the preamble brings in, as {C name, type}: `.["ImVec2", "Vector2"]` leaves the record out
    // and writes `ImVec2 :: Vector2;`. The type must have the record's layout.
    // A type of the same name only leaves the record out, for one the preamble imports under its own name.
    record_aliases: [][2] string;
    // A variadic function with a printf format is bound as `<name>_CFormat`, and `<name>` takes a Jai format string and
    // its arguments (`Bindings_Generator`'s `generate_printf_wrappers`).
    printf_wrappers: bool;
    // More headers and defines when the declarations are for Windows.
    // Typedefs the module declares differently without changing the size: `bool` for a byte, or an
    // integer type whose first letter, `u` or `s`, sets the signedness while the width stays the typedef's.
    typedef_overrides: [][2] string;
    // Typedefs declared as distinct integer types that take other integers as their own bits, as {C name, types}:
    // `.{"GLsizei", .["s32", "u32"]}` writes `GLsizei :: #type,isa s32 #from(s32, u32);` (docs/extensions/distinct-from.md).
    typedef_from: [] Typedef_From;
    // The system types that the bound declarations name are bound too, from whichever header declares them.
    bind_referenced_types: bool;
    // What differs when the declarations are for Linux, which has a file for each CPU read from that CPU's own headers:
    // the preamble (when it is not empty) and whether the system types the declarations name are bound.
    linux_preamble: string;
    linux_bind_referenced_types: bool;
    // Function-like macros are inline procedures when their bodies give their types (`bind_function_like_macros`).
    // `function_macro_types` gives the types of a macro whose body does not, and `function_macro_parameter_types`
    // writes a type in place of one the body gives, as {inferred, written}.
    function_macros: bool;
    function_macro_types: [] Macro_Types;
    function_macro_parameter_types: [][2] string;
    // A file of `function identifier library` lines: the library each listed function is in, with the identifier it is
    // declared as. `generate.py` writes it from the import definitions of the MinGW-w64 C runtime.
    libraries_file: string;
    // A file of `function parameter...` lines: the parameters of each listed function that its metadata marks optional.
    // A pointer among them gets the default `null`, so a call can name the arguments after it. `generate.py` writes it.
    optional_arguments_file: string;
    // A file of `function parameter name default` lines: the name a parameter is written under and the value it takes
    // when the call leaves it out, each `-` when the parameter keeps its name or has no default. `generate.py` writes it
    // from `windows-parameters.json`.
    parameter_names_file: string;
    // A file of `record member type over` lines: a member the headers lack, added to its record over another member.
    // `generate.py` writes it from `windows-members.json`.
    member_overlays_file: string;
    // A file of the types the module's metadata gives that the headers write as integers, one per line:
    // `enum NAME INTEGER flags|plain MEMBER VALUE...` declares an enum, `alias TYPEDEF NAME` says the header spells
    // the type NAME as the typedef TYPEDEF, `parameter FUNCTION PARAMETER NAME` types an integer parameter, and
    // `untyped MACRO VALUE` writes a macro that casts an enum member as the member's untyped value. A header typedef of
    // the enum's own name is written as the enum. `generate.py` writes it from the Windows metadata.
    metadata_types_file: string;
    // The functions the headers define `static` are bound to wrapper symbols named `<wrapper_prefix><name>`, and C source
    // that exports each (`--wrappers=FILE`) is written for the library to compile in. So are the functions the headers
    // declare under the prefix, which a C file of wrappers for macros holds: the prefix is taken off their names, and so
    // is anything after a `__` (`JAI_X_Name__Type` and `JAI_X_Name__Other` are two overloads of `Name`). The next two
    // complete a wrapper's declaration, before its return type and before its name (`SDL_DECLSPEC`, `SDLCALL`).
    wrapper_prefix: string;
    wrapper_specifiers: string;
    wrapper_convention: string;
    windows_headers: [] string;
    windows_defines: [] string;
    // The members of a record take the values of the header's initializer macro for it (`member_defaults_from_initializer_macros`).
    member_defaults: bool;
    // An enum value whose name ends so is left out (`strip_enum_values_with_suffix`).
    strip_enum_values_with_suffix: string;
    // Integer typedefs are the enums of the `static const` values named for them (`typedef_enums_from_constants`).
    typedef_enums_from_constants: bool;
    // Declarations written to files of their own, each beside the module's file with the group's name added
    // (`declarations-prototypes.jai` next to `declarations.jai`), so that the module can load or leave out each group
    // with a module parameter. A declaration belongs to the first group that selects it; the others stay in the module's
    // own file. `generate.py` asks for the names with `--groups` and has one run write each group (`--group=NAME`).
    groups: [] Output_Group;
    // The group that holds what no group selects, including a declaration that a macro expands to and so has no
    // header. The module's own file is then empty and is not written.
    remainder: string;
    // Leaves out the `#assert`s of record layouts, which hold for the CPU the headers were read for only.
    no_layout_checks: bool;
}

// The methods of one Objective-C class that a module binds (`Module.objc_methods`).
Objc_Methods :: struct {
    class: string;
    selectors: [] string;
}

// The types of one function-like macro, as `function_like_macro_types` takes them.
Macro_Types :: struct {
    name: string;
    parameters: [] string;
    result: string;
}

// A set of top-level declarations that are written to a file of their own.
Typedef_From :: struct {
    name: string;
    from: [] string;
}

Output_Group :: struct {
    name: string;
    // Selects the functions declared at file scope.
    functions: bool;
    // Selects the functions that no header declares because a macro expands to them (the C library's math functions).
    unlocated_functions: bool;
    // Selects the declarations with these names.
    names: [] string;
    // Selects every declaration made in a header whose path holds one of these.
    paths: [] string;
    // Does not select a declaration made in a header whose path holds one of these, whatever `paths` says.
    except_paths: [] string;
}

// The parts the Windows declarations are written in, one module each (`internal/bindings/windows-api/<name>`): a
// declaration goes to the first part that selects it by the header that declares it, so a library module imports just
// the parts of the headers it names, and `Windows` imports them all. `types` takes the headers no other part selects
// (the base types, `winnt.h` and what has no header: the COM interface tables a macro expands to follow their
// interface into its part). A part imports the parts that declare what it uses, and no part imports one that
// imports it: `kernel` (files, processes, threads, memory, the console and the registry) and the parts that are
// not about windows use `types` and `kernel`, and `user`, which holds the shell and its COM interfaces, uses most
// of the others.
WINDOWS_PARTS :: Output_Group.[
    // What the parts below share with `user`: the message record the window procedures and the COM interfaces take,
    // and the first message number of an application.
    .{ name = "types", names = .["MSG", "tagMSG", "LPMSG", "PMSG", "NPMSG", "WM_USER"] },
    // The calls the library makes for the folders of the user and the memory the shell gives back: the whole of `com` and
    // `user` hold the other 40 000 lines of the headers that declare them.
    .{ name = "profile", names = .["CoTaskMemFree", "SHGetKnownFolderPath", "GetUserProfileDirectoryW", "KNOWNFOLDERID"] },
    .{ name = "errors", names = .["RPC_STATUS"], paths = .[
        "/winerror.h",
    ] },
    .{ name = "kernel", paths = .[
        "/winbase.h", "/fileapi.h", "/processthreadsapi.h", "/synchapi.h", "/memoryapi.h", "/libloaderapi.h",
        "/handleapi.h", "/errhandlingapi.h", "/sysinfoapi.h", "/timezoneapi.h", "/profileapi.h", "/ioapiset.h",
        "/namedpipeapi.h", "/heapapi.h", "/processenv.h", "/jobapi.h", "/securitybaseapi.h", "/wow64apiset.h",
        "/threadpoolapiset.h", "/debugapi.h", "/realtimeapiset.h", "/stringapiset.h", "/consoleapi", "/wincon.h",
        "/wincontypes.h", "/winnls.h", "/winreg.h", "/winver.h", "/winioctl.h", "/virtdisk.h", "/winperf.h",
        "/sddl.h",
    ] },
    .{ name = "process-tools", paths = .[
        "/psapi.h", "/tlhelp32.h", "/winsvc.h", "/dbghelp.h", "/_dbg_",
    ] },
    .{ name = "shell-api", paths = .[
        "/shellapi.h",
    ] },
    .{ name = "gdi", paths = .[
        "/wingdi.h",
    ] },
    .{ name = "crypto", paths = .[
        "/wincrypt.h", "/bcrypt.h", "/ncrypt.h", "/winscard.h", "/winsmcrd.h", "/winefs.h",
    ] },
    .{ name = "network", paths = .[
        "/winnetwk.h", "/psdk_inc/_ip_types.h", "/psdk_inc/_fd_types.h", "/psdk_inc/_wsadata.h",
        "/psdk_inc/_ip_mreq1.h", "/psdk_inc/_xmitfile.h", "/inaddr.h", "/nb30.h", "/mcx.h",
    ] },
    .{ name = "com", paths = .[
        "/objidl.h", "/objidlbase.h", "/oaidl.h", "/ocidl.h", "/oleidl.h", "/wtypes.h", "/wtypesbase.h",
        "/unknwnbase.h", "/rpcndr.h", "/rpcdce.h", "/rpcdcep.h", "/rpcasync.h", "/propidl.h", "/propsys.h",
        "/docobj.h", "/exdisp.h", "/ole2.h", "/oleauto.h", "/objbase.h", "/combaseapi.h", "/comcat.h", "/msxml.h",
        "/urlmon.h", "/structuredquerycondition.h", "/objectarray.h",
        // The user profile functions: the policy ones take the WMI interfaces of `wbemcli.h`, which userenv.h includes.
        "/userenv.h", "/wbemcli.h",
    ] },
    .{ name = "user", paths = .[
        "/winuser.h", "/shlobj.h", "/shtypes.h", "/shellscalingapi.h", "/commdlg.h", "/imm.h", "/dwmapi.h",
        "/shlwapi.h", "/dbt.h", "/shobjidl.h", "/prsht.h", "/shldisp.h", "/commctrl.h", "/uxtheme.h", "/winspool.h",
        "/ddeml.h", "/dde.h",
    ] },
    .{ name = "devices", paths = .[
        "/mmsystem.h", "/mmeapi.h", "/timeapi.h", "/playsoundapi.h", "/xinput.h", "/hidsdi.h", "/hidpi.h",
        "/hidusage.h", "/setupapi.h", "/mciapi.h", "/mmsyscom.h", "/mmiscapi.h", "/joystickapi.h", "/tvout.h",
    ] },
];

// The parts the POSIX declarations are written in, one module each (`internal/bindings/posix/<name>`): a declaration
// goes to the first part that selects it by the header that declares it, so a library module imports just the parts of
// the headers it names. A path fragment is lowercase, the way the generator reads header locations. `system` takes
// the headers no other part selects, and `types` what has no header: the declarations that a macro expands to.
POSIX_PARTS :: Output_Group.[
    // The few system queries that `Extensions/SIMD`, the system random generator, `Process` and `System` make: the processor
    // features (`sysctlbyname`, `getauxval`), the random bytes (`getentropy`) and the executable path and environment block on
    // Apple systems. They are placed by name, so those modules do not parse the whole of `system` and `files` for them.
    .{ name = "platform", names = .["sysctlbyname", "getauxval", "getentropy", "_NSGetExecutablePath", "_NSGetEnviron"] },
    // The Mach semaphores that `Thread` makes its semaphores from, and the task they belong to. Placed by name, so a program that
    // starts a thread does not parse the whole `mach` part (about 600 KB) for them.
    .{ name = "mach_semaphore", names = .["semaphore_create", "semaphore_destroy", "SYNC_POLICY_FIFO", "mach_task_self_"] },
    .{ name = "errno", paths = .[
        "/errno.h", "/bits/errno", "/asm/errno", "/asm-generic/errno", "/linux/errno", "/sys/errno.h",
        "/_errno", "/sys/_types/_errno_t",
    ] },
    .{ name = "time", paths = .[
        "/time.h", "/sys/time.h", "/bits/timex", "/sys/timex", "/sys/times.h", "/utime.h", "/sys/timeb",
        "/tzfile.h", "/_time.h", "/xlocale/_time", "/linux/times.h", "/linux/utime.h", "/linux/timex",
        "/bits/types/clockid_t",
    ], except_paths = .[
        "/linux/time.h",
    ] },
    .{ name = "limits", paths = .[
        "/stdint.h", "/limits.h", "/bits/local_lim", "/bits/posix1_lim", "/bits/posix2_lim", "/bits/xopen_lim",
        "/bits/stdio_lim", "/bits/posix_limits", "/i386/limits", "/arm/limits", "/i386/_limits",
        "/arm/_limits", "/bits/wchar_limits",
    ], except_paths = .[
        "/linux/limits.h", "/sys/syslimits",
    ] },
    .{ name = "types", paths = .[
        "/mach_debug/ipc_info.h", "/xlocale.h", "/linux/uio.h", "/bits/struct_file", "/mach/arm/_structs",
        "/mach/i386/_structs", "/mach/mach_types.h", "/mach/kern_return.h", "/mach/arm/kern_return.h",
        "/mach/i386/kern_return.h", "/mach/clock_types.h", "/mach/port.h", "/mach/boolean.h",
        "/mach/vm_types.h", "/mach/arm/vm_types.h", "/mach/i386/vm_types.h", "/linux/hugetlb",
        "/asm-generic/hugetlb", "/os/base.h", "/bits/wchar.h", "/bits/setjmp", "/sys/types.h", "/bits/types.h",
        "/bits/types/", "/bits/typesizes", "/bits/timesize", "/bits/wordsize", "/bits/endian", "/endian.h",
        "/bits/byteswap", "/bits/uintn", "/bits/stdint", "/bits/pthreadtypes", "/bits/thread-shared-types",
        "/bits/struct_mutex", "/bits/struct_rwlock", "/bits/atomic_wide_counter", "/bits/floatn",
        "/bits/long-double", "/features", "/stdc-predef", "/bits/libc-header", "/sys/cdefs", "/asm/types.h",
        "/asm-generic/types", "/asm-generic/int-ll64", "/asm/bitsperlong", "/asm-generic/bitsperlong",
        "/linux/types.h", "/linux/posix_types", "/asm/posix_types", "/asm-generic/posix_types", "/asm/param",
        "/asm-generic/param", "/bits/param", "/lib/clang/", "/sys/_types", "/_types/", "/_types.h",
        "/i386/_types", "/arm/_types", "/sys/_pthread/", "/i386/types.h", "/arm/types.h", "/sys/__endian",
        "/i386/endian", "/arm/endian", "/i386/_endian", "/arm/_endian", "/libkern/", "/bits/pthread_types",
        "/bits/timespec", "/bits/sa_family_t", "/bits/mbstate_t", "/bits/page_size", "/bits/seek_constants",
        "/bits/swab", "/linux/swab", "/sys/endian.h", "/bits/in_addr", "/linux/time_types", "/linux/time.h",
        "/sys/param.h", "/sys/_select.h", "/i386/param", "/arm/param", "/i386/_param", "/arm/_param",
        "/linux/libc-compat", "/bits/flt-eval", "/bits/endianness", "/bits/uintn-identity", "/linux/limits.h",
        "/sys/syslimits", "/bits/uio_lim",
    ], except_paths = .[
        "/sys/_types/_vnode_t", "/sys/_types/_ucontext", "/res_state", "/struct_semid", "/struct_shmid",
        "/struct_msqid", "/struct_osockaddr",
    ] },
    .{ name = "memory", paths = .[
        "/sys/mman.h", "/bits/mman", "/asm/mman", "/asm-generic/mman", "/linux/mman", "/malloc.h", "/alloca.h",
        "/linux/memfd",
    ], except_paths = .[
        "/malloc/",
    ] },
    .{ name = "signals", paths = .[
        "/sys/user.h", "/asm/ptrace", "/sys/_types/_ucontext", "/signal.h", "/sys/signal.h", "/bits/signum",
        "/bits/sigaction", "/bits/siginfo", "/bits/sigcontext", "/bits/sigevent", "/bits/ss_flags",
        "/bits/sigstack", "/bits/sigthread", "/bits/signal", "/asm/sigcontext", "/asm/signal",
        "/asm-generic/signal", "/asm-generic/siginfo", "/linux/signal", "/sys/ucontext", "/ucontext.h",
        "/setjmp.h", "/i386/signal", "/arm/signal", "/i386/_mcontext", "/arm/_mcontext", "/asm/sve_context",
        "/strsignal", "/sys/procfs", "/bits/procfs",
    ] },
    .{ name = "threads", paths = .[
        "/pthread.h", "/pthread/", "/bits/pthread", "/semaphore.h", "/bits/semaphore", "/sys/semaphore.h",
        "/sched.h", "/bits/sched", "/bits/cpu-set", "/os/lock.h", "/linux/sched", "/sys/qos",
        "/bits/sigthread",
    ] },
    .{ name = "poll", paths = .[
        "/linux/signalfd", "/bits/signalfd", "/sys/signalfd", "/bits/timerfd", "/sys/timerfd", "/poll.h",
        "/sys/poll.h", "/bits/poll", "/asm-generic/poll", "/sys/select.h", "/bits/select", "/sys/epoll",
        "/bits/epoll", "/linux/eventpoll", "/sys/event.h", "/sys/eventfd", "/bits/eventfd", "/sys/inotify",
        "/bits/inotify", "/linux/inotify", "/sys/fanotify", "/linux/fanotify", "/bits/epoll_event",
    ] },
    .{ name = "process", paths = .[
        "/mach/machine.h", "/mach/exception_types.h", "/mach/thread_status.h", "/mach/arm/thread_status.h",
        "/mach/i386/thread_status.h", "/mach/machine/", "/mach/arm/exception.h", "/mach/i386/exception.h",
        "/sys/vm.h", "/sys/_types/_vnode_t", "/sys/proc.h", "/sys/wait.h", "/bits/waitflags",
        "/bits/waitstatus", "/wait.h", "/spawn.h", "/sys/spawn", "/sys/resource.h", "/bits/resource",
        "/asm-generic/resource", "/linux/resource", "/sys/ptrace", "/bits/ptrace", "/linux/ptrace",
        "/sys/prctl", "/linux/prctl", "/sys/personality", "/linux/personality", "/sys/reg.h", "/sys/acct",
        "/linux/wait", "/linux/capability", "/sys/capability", "/sys/pidfd",
    ] },
    .{ name = "users", paths = .[
        "/pwd.h", "/grp.h", "/shadow.h", "/utmp.h", "/utmpx.h", "/bits/utmp", "/sys/ucred", "/sys/kauth",
        "/bsm/", "/uuid/", "/paths.h", "/sys/paths",
    ] },
    .{ name = "terminal", paths = .[
        "/termios.h", "/sys/termios", "/bits/termios", "/asm-generic/termios", "/asm-generic/termbits",
        "/asm/termbits", "/asm/termios", "/sys/ioctl.h", "/bits/ioctl", "/asm/ioctl", "/asm-generic/ioctl",
        "/asm/ioctls", "/bits/ioctls", "/sys/ioccom", "/sys/ttycom", "/sys/ttydefaults", "/sys/filio",
        "/pty.h", "/sgtty.h", "/linux/kd.h", "/linux/vt.h", "/linux/tty.h", "/linux/tty_flags", "/sys/ttydev",
        "/bits/ioctl-types",
    ] },
    .{ name = "sockets", paths = .[
        "/linux/hdlc/", "/sys/socket.h", "/sys/un.h", "/netinet/", "/netinet6/", "/arpa/", "/netdb.h", "/net/",
        "/ifaddrs.h", "/bits/socket", "/bits/sockaddr", "/bits/in.h", "/bits/netdb", "/asm/socket",
        "/asm-generic/socket", "/asm-generic/sockios", "/linux/in.h", "/linux/in6", "/linux/if.h",
        "/linux/if_", "/linux/socket", "/linux/sockios", "/linux/netlink", "/linux/tcp", "/linux/udp",
        "/linux/icmp", "/linux/ipv6", "/linux/netdevice", "/linux/route", "/linux/un.h", "/netpacket/",
        "/resolv.h", "/rpc/", "/res_state", "/struct_osockaddr", "/bits/ip_", "/bits/tcphdr", "/sys/sockio",
        "/_socklen", "/sys/_types/_sa_family", "/sys/_types/_socklen", "/sys/_types/_in_",
        "/sys/_types/_iovec", "/dns.h", "/linux/ethtool",
    ] },
    .{ name = "dynamic-loading", paths = .[
        "/dlfcn.h", "/bits/dlfcn",
    ] },
    .{ name = "stdlib", paths = .[
        "/stdlib.h", "/_stdlib.h", "/bits/stdlib", "/xlocale/_stdlib", "/inttypes.h", "/_inttypes.h",
    ] },
    .{ name = "text", unlocated_functions = true, paths = .[
        "/string.h", "/strings.h", "/_string.h", "/_strings.h", "/secure/_string", "/bits/strcasecmp",
        "/locale.h", "/_locale", "/xlocale", "/__xlocale", "/bits/locale", "/langinfo.h", "/_langinfo",
        "/wchar.h", "/_wchar.h", "/wctype.h", "/___wctype", "/bits/wctype", "/ctype.h", "/_ctype.h",
        "/regex.h", "/_regex.h", "/iconv.h", "/fnmatch.h", "/glob.h", "/wordexp.h", "/libintl.h",
        "/nl_types.h", "/uchar.h", "/argz.h", "/envz.h", "/runetype.h", "/monetary.h", "/_monetary",
        "/stringlist.h", "/search.h", "/libgen.h", "/_mb_cur_max", "/printf.h", "/getopt.h", "/bits/getopt",
        "/bits/mathcalls", "/math.h", "/bits/math", "/fenv.h", "/bits/fenv", "/float.h", "/bits/floatn",
        "/tgmath", "/ftw.h", "/fts.h", "/fts_compat.h",
    ] },
    // The system call numbers (`SYS_read`, `__NR_read`): a program that makes raw system calls imports them, and the
    // rest of the declarations do not carry them.
    .{ name = "syscalls", paths = .[
        "/sys/syscall.h", "/bits/syscall", "/asm/unistd", "/asm-generic/unistd", "/bits/glibc-syscalls",
    ] },
    .{ name = "files", paths = .[
        "/bits/sysconf", "/obstack.h", "/unistd.h", "/sys/unistd.h", "/bits/unistd", "/bits/confname",
        "/bits/posix_opt", "/bits/environments", "/bits/posix", "/fcntl.h", "/sys/fcntl.h", "/bits/fcntl",
        "/asm-generic/fcntl", "/asm/fcntl", "/linux/fcntl", "/bits/flock", "/bits/lockf", "/sys/file.h",
        "/sys/stat.h", "/bits/stat", "/bits/struct_stat", "/linux/stat.h", "/bits/statx", "/dirent.h",
        "/sys/dirent.h", "/bits/dirent", "/stdio.h", "/_stdio.h", "/sys/stdio", "/bits/stdio",
        "/secure/_stdio", "/xlocale/_stdio", "/sys/dir.h", "/sys/uio.h", "/sys/attr.h",
    ] },
    .{ name = "mach", paths = .[
        "/malloc/", "/mach/", "/mach_debug/",
    ] },
    .{ name = "system", paths = .[
        "/",
    ] },
];

// The parameters of the socket calls that hold the values of an enum the socket headers' macros give (`infer_macro_enums`),
// as {function, parameter, type}. glibc names the socket type's enum `__socket_type`; the other systems' macros give `SOCK`.
SOCKET_PARAMETERS_LINUX :: [3] string.[
    .["socket", "__type", "__socket_type"], .["socket", "__protocol", "IPPROTO"],
    .["socketpair", "__type", "__socket_type"], .["socketpair", "__protocol", "IPPROTO"],
    .["accept4", "__flags", "__socket_type"], .["shutdown", "__how", "SHUT"],
    .["send", "__flags", "MSG"], .["sendto", "__flags", "MSG"], .["sendmsg", "__flags", "MSG"], .["sendmmsg", "__flags", "MSG"],
    .["recv", "__flags", "MSG"], .["recvfrom", "__flags", "MSG"], .["recvmsg", "__flags", "MSG"], .["recvmmsg", "__flags", "MSG"],
];

// The macOS SDK names no parameter of the socket calls, so the generator names them by position (`unknown1`).
SOCKET_PARAMETERS_MACOS :: [3] string.[
    .["socket", "unknown1", "SOCK"], .["socket", "unknown2", "IPPROTO"],
    .["socketpair", "unknown1", "SOCK"], .["socketpair", "unknown2", "IPPROTO"], .["shutdown", "unknown1", "SHUT"],
    .["send", "unknown3", "MSG"], .["sendto", "unknown3", "MSG"], .["sendmsg", "unknown2", "MSG"],
    .["recv", "unknown3", "MSG"], .["recvfrom", "unknown3", "MSG"], .["recvmsg", "unknown2", "MSG"],
];

// Bionic's names for the same parameters.
SOCKET_PARAMETERS_ANDROID :: [3] string.[
    .["socket", "__type", "SOCK"], .["socket", "__protocol", "IPPROTO"],
    .["socketpair", "__type", "SOCK"], .["socketpair", "__protocol", "IPPROTO"],
    .["accept4", "__flags", "SOCK"], .["shutdown", "__how", "SHUT"],
    .["send", "__flags", "MSG"], .["sendto", "__flags", "MSG"], .["sendmsg", "__flags", "MSG"], .["sendmmsg", "__flags", "MSG"],
    .["recv", "__flags", "MSG"], .["recvfrom", "__flags", "MSG"], .["recvmsg", "__flags", "MSG"], .["recvmmsg", "__flags", "MSG"],
];

// Winsock's headers name the parameters as the documentation does.
SOCKET_PARAMETERS_WINDOWS :: [3] string.[
    .["socket", "type", "SOCK"], .["socket", "protocol", "IPPROTO"],
    .["WSASocketA", "type", "SOCK"], .["WSASocketA", "protocol", "IPPROTO"],
    .["WSASocketW", "type", "SOCK"], .["WSASocketW", "protocol", "IPPROTO"],
    .["send", "flags", "MSG"], .["sendto", "flags", "MSG"], .["recv", "flags", "MSG"], .["recvfrom", "flags", "MSG"],
];

// The headers of the macOS declarations. The iPhoneOS SDK lacks some of the kernel and process headers (`POSIX_IOS_HEADERS`).
POSIX_MACOS_HEADERS :: string.["@sdk/usr/include/stdlib.h", "@sdk/usr/include/stdio.h", "@sdk/usr/include/string.h", "@sdk/usr/include/strings.h", "@sdk/usr/include/unistd.h", "@sdk/usr/include/fcntl.h", "@sdk/usr/include/sys/stat.h", "@sdk/usr/include/sys/types.h", "@sdk/usr/include/sys/mman.h", "@sdk/usr/include/dirent.h", "@sdk/usr/include/signal.h", "@sdk/usr/include/pthread.h", "@sdk/usr/include/dlfcn.h", "@sdk/usr/include/errno.h", "@sdk/usr/include/time.h", "@sdk/usr/include/sys/time.h", "@sdk/usr/include/sys/socket.h", "@sdk/usr/include/netinet/in.h", "@sdk/usr/include/netinet/tcp.h", "@sdk/usr/include/arpa/inet.h", "@sdk/usr/include/netdb.h", "@sdk/usr/include/poll.h", "@sdk/usr/include/sys/select.h", "@sdk/usr/include/sys/wait.h", "@sdk/usr/include/sys/resource.h", "@sdk/usr/include/sys/ioctl.h", "@sdk/usr/include/termios.h", "@sdk/usr/include/sys/event.h", "@sdk/usr/include/sys/sysctl.h", "@sdk/usr/include/crt_externs.h", "@sdk/usr/include/mach-o/dyld.h", "@sdk/usr/include/mach/mach_init.h", "@sdk/usr/include/mach/semaphore.h", "@sdk/usr/include/sys/uio.h", "@sdk/usr/include/sys/un.h", "@sdk/usr/include/semaphore.h", "@sdk/usr/include/spawn.h", "@sdk/usr/include/sched.h", "@sdk/usr/include/locale.h", "@sdk/usr/include/wchar.h", "@sdk/usr/include/ctype.h", "@sdk/usr/include/setjmp.h", "@sdk/usr/include/sys/syscall.h", "@sdk/usr/include/sys/attr.h", "@sdk/usr/include/sys/utsname.h", "@sdk/usr/include/sys/param.h", "@sdk/usr/include/libgen.h", "@sdk/usr/include/glob.h", "@sdk/usr/include/fnmatch.h", "@sdk/usr/include/ifaddrs.h", "@sdk/usr/include/net/if.h", "@sdk/usr/include/sys/mount.h", "@sdk/usr/include/sys/statvfs.h", "@sdk/usr/include/utime.h", "@sdk/usr/include/wordexp.h", "@sdk/usr/include/regex.h", "@sdk/usr/include/fts.h", "@sdk/usr/include/sys/file.h", "@sdk/usr/include/sys/ttycom.h", "@sdk/usr/include/sys/fcntl.h", "@sdk/usr/include/sys/signal.h", "@sdk/usr/include/sys/clonefile.h", "@sdk/usr/include/copyfile.h", "@sdk/usr/include/sys/proc_info.h", "@sdk/usr/include/libproc.h", "@sdk/usr/include/mach/mach.h", "@sdk/usr/include/mach/mach_time.h", "@sdk/usr/include/sys/kdebug.h", "@sdk/usr/include/sys/random.h", "@sdk/usr/include/sys/sem.h", "@sdk/usr/include/sys/shm.h", "@sdk/usr/include/sys/msg.h", "@sdk/usr/include/sys/ipc.h", "@sdk/usr/include/sys/lock.h", "@sdk/usr/include/sys/sockio.h", "@sdk/usr/include/net/route.h", "@sdk/usr/include/netinet/ip.h", "@sdk/usr/include/netinet/udp.h", "@sdk/usr/include/netinet/ip_icmp.h", "@sdk/usr/include/netinet/in_systm.h", "@sdk/usr/include/netinet/ip6.h", "@sdk/usr/include/sys/cdefs.h", "@sdk/usr/include/sys/timeb.h", "@sdk/usr/include/sys/times.h", "@sdk/usr/include/pwd.h", "@sdk/usr/include/grp.h", "@sdk/usr/include/langinfo.h", "@sdk/usr/include/iconv.h", "@sdk/usr/include/inttypes.h", "@sdk/usr/include/stdint.h", "@sdk/usr/include/stddef.h", "@sdk/usr/include/limits.h", "@sdk/usr/include/float.h", "@sdk/usr/include/math.h", "@sdk/usr/include/complex.h", "@sdk/usr/include/fenv.h", "@sdk/usr/include/assert.h", "@sdk/usr/include/getopt.h", "@sdk/usr/include/monetary.h", "@sdk/usr/include/nl_types.h", "@sdk/usr/include/paths.h", "@sdk/usr/include/pthread/pthread_spis.h", "@sdk/usr/include/pthread/qos.h", "@sdk/usr/include/os/lock.h", "@sdk/usr/include/libkern/OSAtomic.h", "@sdk/usr/include/malloc/malloc.h", "@sdk/usr/include/sys/disk.h", "@sdk/usr/include/sys/vnode.h", "@sdk/usr/include/sys/acl.h", "@sdk/usr/include/sys/xattr.h", "@sdk/usr/include/sys/vm.h", "@sdk/usr/include/sys/queue.h", "@sdk/usr/include/sys/reboot.h", "@sdk/usr/include/sys/ptrace.h", "@sdk/usr/include/sys/utfconv.h", "@sdk/usr/include/sys/dtrace.h", "@sdk/usr/include/xlocale.h", "@sdk/usr/include/uuid/uuid.h", "@sdk/usr/include/utmpx.h", "@sdk/usr/include/syslog.h", "@sdk/usr/include/ulimit.h", "@sdk/usr/include/tzfile.h", "@sdk/usr/include/search.h", "@sdk/usr/include/stringlist.h", "@sdk/usr/include/err.h", "@sdk/usr/include/sysexits.h", "@sdk/usr/include/ar.h", "@sdk/usr/include/aio.h", "@sdk/usr/include/tar.h", "@sdk/usr/include/cpio.h", "@sdk/usr/include/fmtmsg.h", "@sdk/usr/include/ftw.h", "@sdk/usr/include/sys/ucred.h"];

// The headers of the iOS declarations: those of macOS the iPhoneOS and iPhoneSimulator SDKs ship.
POSIX_IOS_HEADERS :: string.["@sdk/usr/include/stdlib.h", "@sdk/usr/include/stdio.h", "@sdk/usr/include/string.h", "@sdk/usr/include/strings.h", "@sdk/usr/include/unistd.h", "@sdk/usr/include/fcntl.h", "@sdk/usr/include/sys/stat.h", "@sdk/usr/include/sys/types.h", "@sdk/usr/include/sys/mman.h", "@sdk/usr/include/dirent.h", "@sdk/usr/include/signal.h", "@sdk/usr/include/pthread.h", "@sdk/usr/include/dlfcn.h", "@sdk/usr/include/errno.h", "@sdk/usr/include/time.h", "@sdk/usr/include/sys/time.h", "@sdk/usr/include/sys/socket.h", "@sdk/usr/include/netinet/in.h", "@sdk/usr/include/netinet/tcp.h", "@sdk/usr/include/arpa/inet.h", "@sdk/usr/include/netdb.h", "@sdk/usr/include/poll.h", "@sdk/usr/include/sys/select.h", "@sdk/usr/include/sys/wait.h", "@sdk/usr/include/sys/resource.h", "@sdk/usr/include/sys/ioctl.h", "@sdk/usr/include/termios.h", "@sdk/usr/include/sys/event.h", "@sdk/usr/include/sys/sysctl.h", "@sdk/usr/include/crt_externs.h", "@sdk/usr/include/mach-o/dyld.h", "@sdk/usr/include/mach/mach_init.h", "@sdk/usr/include/mach/semaphore.h", "@sdk/usr/include/sys/uio.h", "@sdk/usr/include/sys/un.h", "@sdk/usr/include/semaphore.h", "@sdk/usr/include/spawn.h", "@sdk/usr/include/sched.h", "@sdk/usr/include/locale.h", "@sdk/usr/include/wchar.h", "@sdk/usr/include/ctype.h", "@sdk/usr/include/setjmp.h", "@sdk/usr/include/sys/syscall.h", "@sdk/usr/include/sys/attr.h", "@sdk/usr/include/sys/utsname.h", "@sdk/usr/include/sys/param.h", "@sdk/usr/include/libgen.h", "@sdk/usr/include/glob.h", "@sdk/usr/include/fnmatch.h", "@sdk/usr/include/ifaddrs.h", "@sdk/usr/include/net/if.h", "@sdk/usr/include/sys/mount.h", "@sdk/usr/include/sys/statvfs.h", "@sdk/usr/include/utime.h", "@sdk/usr/include/wordexp.h", "@sdk/usr/include/regex.h", "@sdk/usr/include/fts.h", "@sdk/usr/include/sys/file.h", "@sdk/usr/include/sys/ttycom.h", "@sdk/usr/include/sys/fcntl.h", "@sdk/usr/include/sys/signal.h", "@sdk/usr/include/sys/clonefile.h", "@sdk/usr/include/copyfile.h", "@sdk/usr/include/mach/mach.h", "@sdk/usr/include/mach/mach_time.h", "@sdk/usr/include/sys/sem.h", "@sdk/usr/include/sys/shm.h", "@sdk/usr/include/sys/msg.h", "@sdk/usr/include/sys/ipc.h", "@sdk/usr/include/sys/lock.h", "@sdk/usr/include/sys/sockio.h", "@sdk/usr/include/netinet/ip.h", "@sdk/usr/include/netinet/udp.h", "@sdk/usr/include/netinet/ip_icmp.h", "@sdk/usr/include/netinet/in_systm.h", "@sdk/usr/include/netinet/ip6.h", "@sdk/usr/include/sys/cdefs.h", "@sdk/usr/include/sys/timeb.h", "@sdk/usr/include/sys/times.h", "@sdk/usr/include/pwd.h", "@sdk/usr/include/grp.h", "@sdk/usr/include/langinfo.h", "@sdk/usr/include/iconv.h", "@sdk/usr/include/inttypes.h", "@sdk/usr/include/stdint.h", "@sdk/usr/include/stddef.h", "@sdk/usr/include/limits.h", "@sdk/usr/include/float.h", "@sdk/usr/include/math.h", "@sdk/usr/include/complex.h", "@sdk/usr/include/fenv.h", "@sdk/usr/include/assert.h", "@sdk/usr/include/getopt.h", "@sdk/usr/include/monetary.h", "@sdk/usr/include/nl_types.h", "@sdk/usr/include/paths.h", "@sdk/usr/include/pthread/pthread_spis.h", "@sdk/usr/include/pthread/qos.h", "@sdk/usr/include/os/lock.h", "@sdk/usr/include/libkern/OSAtomic.h", "@sdk/usr/include/malloc/malloc.h", "@sdk/usr/include/sys/acl.h", "@sdk/usr/include/sys/xattr.h", "@sdk/usr/include/sys/vm.h", "@sdk/usr/include/sys/queue.h", "@sdk/usr/include/xlocale.h", "@sdk/usr/include/uuid/uuid.h", "@sdk/usr/include/utmpx.h", "@sdk/usr/include/syslog.h", "@sdk/usr/include/ulimit.h", "@sdk/usr/include/search.h", "@sdk/usr/include/stringlist.h", "@sdk/usr/include/err.h", "@sdk/usr/include/sysexits.h", "@sdk/usr/include/aio.h", "@sdk/usr/include/tar.h", "@sdk/usr/include/cpio.h", "@sdk/usr/include/fmtmsg.h", "@sdk/usr/include/ftw.h", "@sdk/usr/include/sys/ucred.h"];

MODULES :: Module.[
    .{
        name = "rpmalloc",
        headers = .["rpmalloc/rpmalloc/rpmalloc.h"],
        // The SDK is built with its heap API and run-time configuration.
        defines = .["RPMALLOC_FIRST_CLASS_HEAPS=1", "RPMALLOC_CONFIGURABLE=1"],
        // The two `RPMALLOC_` macros are the flags of the reallocation functions, which the header takes as an integer.
        typedef_enums_from_macros = .[.["rpmalloc_realloc_flags", "RPMALLOC_", "/rpmalloc.h"]],
        parameter_types = .[
            .["rpaligned_realloc", "flags", "rpmalloc_realloc_flags"],
            .["rpmalloc_heap_realloc", "flags", "rpmalloc_realloc_flags"],
            .["rpmalloc_heap_aligned_realloc", "flags", "rpmalloc_realloc_flags"],
        ],
        library = "sdk",
    },
    .{
        name = "lz4",
        headers = .["lz4/lib/lz4.h", "lz4/lib/lz4hc.h"],
        library = "liblz4",
        preamble = "liblz4 :: #library,system \"lz4\";",
    },
    .{
        name = "mbedtls",
        folder = "mbedtls/include",
        // What Extensions/Tls and the keyed digests call, and the glue it links (`tools/native_libs/mbedtls/jai_mbedtls.h`).
        headers = .[
            "mbedtls/ssl.h", "mbedtls/x509.h", "mbedtls/x509_crt.h", "mbedtls/x509_crl.h", "mbedtls/pk.h", "mbedtls/md.h",
            "mbedtls/hkdf.h", "mbedtls/constant_time.h", "mbedtls/error.h", "mbedtls/net_sockets.h", "@repo/tools/native_libs/mbedtls/jai_mbedtls.h",
        ],
        // The other headers of the library are read for the types these name, which are bound where they are used.
        system_includes = .["mbedtls/include", "repo/tools/native_libs/mbedtls"],
        bound_paths = .[
            "/mbedtls/ssl.h", "/mbedtls/x509.h", "/mbedtls/x509_crt.h", "/mbedtls/x509_crl.h", "/mbedtls/pk.h", "/mbedtls/md.h",
            "/mbedtls/hkdf.h", "/mbedtls/constant_time.h", "/mbedtls/error.h", "/mbedtls/net_sockets.h", "/jai_mbedtls.h",
        ],
        // The library is built with these, so its layouts are the ones the declarations describe.
        defines = .["MBEDTLS_USER_CONFIG_FILE=\"jai_mbedtls_config.h\""],
        bind_referenced_types = true,
        // `mbedtls_pk_rsa`, an inline function with no symbol, returns the RSA context, which holds the platform's mutex:
        // the one layout that differs by system, and nothing bound uses it. The mutex's own types are left out with it.
        omit = .[
            "mbedtls_rsa_context", "mbedtls_threading_mutex_t", "HANDLE", "LIST_ENTRY", "_LIST_ENTRY",
            "_RTL_CRITICAL_SECTION_DEBUG", "PRTL_CRITICAL_SECTION_DEBUG", "_RTL_CRITICAL_SECTION", "RTL_CRITICAL_SECTION",
            "CRITICAL_SECTION",
        ],
        // The library is built without its sockets (`MBEDTLS_NET_C`): only the error codes of `net_sockets.h` are used, as the
        // codes the stream's own callbacks return.
        omit_prefixes = .["pthread_", "__pthread_", "_opaque_pthread_", "mbedtls_net_"],
        library = "libmbedtls",
        // mbedTLS's entropy source on Windows is BCryptGenRandom, and its X.509 name matching parses addresses with inet_pton.
        preamble = "libmbedtls :: #library,system \"mbedtls\";\n#if OS == .WINDOWS {\n    link_bcrypt :: #library,system,link_always \"bcrypt\"; @native(external)\n    link_ws2_32 :: #library,system,link_always \"ws2_32\"; @native(external)\n}",
    },
    .{
        name = "xxHash",
        headers = .["xxhash070/xxhash.h"],
        // The state records are only declared with it, and callers keep them on the stack.
        defines = .["XXH_STATIC_LINKING_ONLY"],
        library = "libxxhash",
        preamble = "libxxhash :: #library,system \"xxhash070\";",
    },
    .{
        name = "stb_image",
        headers = .["stb/stb_image.h"],
        library = "libstb_image",
        preamble = "libstb_image :: #library,system \"stb_image\";\n// C's stream type; only pointers to it cross the API.\nFILE :: struct {}",
    },
    .{
        name = "stb_image_resize",
        headers = .["stb/deprecated/stb_image_resize.h"],
        library = "libstb_image_resize",
        preamble = "libstb_image_resize :: #library,system \"stb_image_resize\";",
    },
    .{
        name = "stb_image_write",
        headers = .["stb/stb_image_write.h"],
        // The implementation section declares the extern `stbi_write_png_to_mem` and `stbi_zlib_compress`.
        defines = .["STB_IMAGE_WRITE_IMPLEMENTATION"],
        omit = .["STB_IMAGE_WRITE_IMPLEMENTATION", "stbiw__ZHASH", "stbi__write_context", "stb_image_write_test"],
        library = "libstb_image_write",
        pointer_difference = true,
        preamble = "libstb_image_write :: #library,system \"stb_image_write\";",
    },
    .{
        name = "stb_vorbis",
        headers = .["stb/stb_vorbis.c"],
        defines = .["STB_VORBIS_HEADER_ONLY"],
        library = "libstb_vorbis",
        preamble = "libstb_vorbis :: #library,system \"stb_vorbis\";\n// C's stream type; only pointers to it cross the API.\nFILE :: struct {}",
    },
    .{
        name = "pl_mpeg",
        headers = .["pl_mpeg/pl_mpeg.h"],
        // The header leaves its C library includes to the file that includes it.
        forced_includes = .["stddef.h", "stdint.h", "stdio.h"],
        library = "libpl_mpeg",
        preamble = "libpl_mpeg :: #library,system \"pl_mpeg\";\n// C's stream type; only pointers to it cross the API.\nFILE :: struct {}",
    },
    .{
        name = "meshoptimizer",
        headers = .["meshoptimizer/src/meshoptimizer.h"],
        library = "libmeshoptimizer",
        preamble = "#if OS == .MACOS {\n    link_cpp :: #library,system,link_always \"c++\"; @native(external)\n} else #if OS == .LINUX {\n    link_stdcxx :: #library,system,link_always \"stdc++\"; @native(external)\n}\nlibmeshoptimizer :: #library,system \"meshoptimizer\";",
    },
    .{
        name = "MojoShader",
        headers = .["mojoshader/mojoshader.h"],
        // As the library is built: the version comes from the pin, not a generated header.
        defines = .["MOJOSHADER_NO_VERSION_INCLUDE"],
        library = "libmojoshader",
        preamble = "libmojoshader :: #library,system \"mojoshader\";",
    },
    .{
        name = "freetype",
        headers = .["freetype/include/freetype/freetype.h", "freetype/include/freetype/tttables.h"],
        includes = .["freetype/include"],
        library = "libfreetype",
        // The face is the one parameter of the `FT_HAS_*` macros, which only read a member of it.
        function_macros = true,
        function_macro_types = .[
            .{ name = "FT_HAS_KERNING", parameters = .["FT_Face"], result = "bool" },
            .{ name = "FT_HAS_COLOR", parameters = .["FT_Face"], result = "bool" },
        ],
        // On Linux `ptrdiff_t` and the other system types the declarations name are the ones of the CPU's headers.
        linux_bind_referenced_types = true,
        linux_preamble = "#import \"Math\";\nlibfreetype :: #library,system \"freetype\";",
        pointer_difference = true,
        preamble = "#import \"Math\";\nlibfreetype :: #library,system \"freetype\";",
    },
    .{
        name = "harfbuzz",
        headers = .["harfbuzz/src/hb.h"],
        library = "libharfbuzz",
        // The allocator the library uses: `size_t` is as wide as a pointer, and nothing outside it needs these.
        omit = .["hb_malloc", "hb_calloc", "hb_realloc", "hb_free"],
        preamble = "libharfbuzz :: #library,system \"harfbuzz\";",
    },
    .{
        name = "DirectSound",
        folder = "mingw_w64/mingw-w64-headers/include",
        headers = .["mmsystem.h", "mmreg.h", "dsound.h", "ksmedia.h"],
        system_includes = .["mingw_w64/mingw-w64-headers/include", "mingw_w64/mingw-w64-headers/crt", "mingw"],
        forced_includes = .["windows.h"],
        cplusplus = true,
        com_interfaces = true,
        only = .["IDirectSound8", "IDirectSoundBuffer8", "DSBUFFERDESC", "DSBCAPS", "WAVEFORMATEXTENSIBLE", "DSBCAPS_PRIMARYBUFFER", "DSBCAPS_CTRLVOLUME", "DSBCAPS_GLOBALFOCUS", "DSBCAPS_GETCURRENTPOSITION2", "DSBPLAY_LOOPING", "DSSPEAKER_HEADPHONE", "DSSPEAKER_MONO", "DSSPEAKER_QUAD", "DSSPEAKER_STEREO", "DSSPEAKER_SURROUND", "DSSPEAKER_5POINT1", "DSSPEAKER_5POINT1_BACK", "DSSPEAKER_5POINT1_SURROUND", "DSSPEAKER_7POINT1", "DSSPEAKER_7POINT1_SURROUND", "DSSPEAKER_7POINT1_WIDE", "KSAUDIO_SPEAKER_STEREO", "KSAUDIO_SPEAKER_5POINT1_SURROUND", "KSAUDIO_SPEAKER_7POINT1_SURROUND", "WAVE_FORMAT_EXTENSIBLE", "SPEAKER_FRONT_LEFT", "SPEAKER_FRONT_RIGHT", "SPEAKER_FRONT_CENTER", "SPEAKER_LOW_FREQUENCY", "SPEAKER_BACK_LEFT", "SPEAKER_BACK_RIGHT", "SPEAKER_FRONT_LEFT_OF_CENTER", "SPEAKER_FRONT_RIGHT_OF_CENTER", "SPEAKER_BACK_CENTER", "SPEAKER_SIDE_LEFT", "SPEAKER_SIDE_RIGHT",
            // What the two interfaces and the three records name.
            "_DSBCAPS", "_DSBUFFERDESC", "_DSCAPS", "DSCAPS", "_DSEFFECTDESC", "DSEFFECTDESC", "IDirectSound", "IDirectSoundBuffer",
            "LPCDSBUFFERDESC", "LPDSBCAPS", "LPDSCAPS", "LPDSEFFECTDESC", "LPDIRECTSOUND", "LPDIRECTSOUNDBUFFER", "LPLPDIRECTSOUNDBUFFER"],
        record_aliases = .[.["tWAVEFORMATEX", "WAVEFORMATEX"]],
        omit_bitfield_helpers = true,
        library = "dsound",
        // The wave format is `Wav_File`'s record, which callers already hold.
        preamble = "#import \"internal/bindings/windows-api/com\";\nWav :: #import \"Wav_File\";\nWAVEFORMATEX :: Wav.Waveformatex;\nLPWAVEFORMATEX :: *WAVEFORMATEX;\nLPCWAVEFORMATEX :: *WAVEFORMATEX;\nLPDWORD :: *s32;\nLPLONG :: *s32;\nLPVOID :: *void;\nLPCGUID :: *GUID;",
    },
    .{
        name = "dxgi",
        folder = "mingw_w64/mingw-w64-headers/include",
        headers = .["dxgicommon.h", "dxgiformat.h", "dxgitype.h", "dxgi.h", "dxgi1_2.h", "dxgi1_3.h", "dxgi1_4.h", "dxgi1_5.h", "dxgi1_6.h"],
        system_includes = .["mingw_w64/mingw-w64-headers/include"],
        // The colour record `DXGI_RGBA` names, from a Direct3D 9 header.
        system_types = .["D3DCOLORVALUE"],
        cplusplus = true,
        com_interfaces = true,
        // The identifiers are constants named for the interface; the objects are in a static library.
        omit_prefixes = .["IID_"],
        library = "dxgi",
        preamble = "#import \"internal/bindings/windows-api\";\ndxgi :: #library,system \"dxgi\"; @native(external)",
    },
    .{
        // The types of `d3dcommon.h`, which `d3d_compiler`, `d3d11` and `d3d12` all take: one module holds them, so a
        // `D3D_FEATURE_LEVEL` from one passes to a procedure of another.
        name = "d3d_common",
        folder = "mingw_w64/mingw-w64-headers/include",
        headers = .["d3dcommon.h"],
        system_includes = .["mingw_w64/mingw-w64-headers/include"],
        cplusplus = true,
        com_interfaces = true,
        omit_prefixes = .["IID_"],
        preamble = "#import \"internal/bindings/windows-api\";",
    },
    .{
        // The shader reflection types of `d3d11shader.h`, which `d3d11` and `d3d_compiler` both take.
        name = "d3d11_shader",
        folder = "mingw_w64/mingw-w64-headers/include",
        headers = .["d3d11shader.h"],
        system_includes = .["mingw_w64/mingw-w64-headers/include"],
        cplusplus = true,
        com_interfaces = true,
        shared_headers = .["/d3dcommon.h"],
        omit_prefixes = .["IID_"],
        preamble = "#import \"internal/bindings/windows-api\";\n#import \"d3d_common\";",
    },
    .{
        // The shader reflection types of `d3d12shader.h`, which `d3d12` and `d3d_compiler` both take.
        name = "d3d12_shader",
        folder = "mingw_w64/mingw-w64-headers/include",
        headers = .["d3d12shader.h"],
        system_includes = .["mingw_w64/mingw-w64-headers/include"],
        cplusplus = true,
        com_interfaces = true,
        shared_headers = .["/d3dcommon.h"],
        omit_prefixes = .["IID_"],
        preamble = "#import \"internal/bindings/windows-api\";\n#import \"d3d_common\";",
    },
    .{
        name = "d3d_compiler",
        folder = "mingw_w64/mingw-w64-headers/include",
        headers = .["d3dcompiler.h"],
        system_includes = .["mingw_w64/mingw-w64-headers/include"],
        cplusplus = true,
        com_interfaces = true,
        // Declared by `d3d_common`, `d3d11_shader` and `d3d12_shader`, which the headers include.
        shared_headers = .["/d3dcommon.h", "/d3d11shader.h", "/d3d12shader.h"],
        omit_prefixes = .["IID_"],
        // The `D3DCOMPILE_*` macros are the bits of one flags value, as `D3DCOMPILE`.
        infer_macro_enums = .["d3dcompiler.h"],
        library = "d3dcompiler",
        preamble = "#import \"internal/bindings/windows-api\";\n#import \"d3d_common\";\n#import \"d3d11_shader\";\n#import \"d3d12_shader\";\nd3dcompiler :: #library,system \"d3dcompiler\"; @native(external)",
    },
    .{
        name = "d3d11",
        // Leaves out the header's C++ helper classes, which add constructors to the records.
        defines = .["D3D11_NO_HELPERS"],
        folder = "mingw_w64/mingw-w64-headers/include",
        headers = .["d3d11.h", "d3d11_1.h", "d3d11_2.h", "d3d11_3.h", "d3d11_4.h", "d3d11sdklayers.h"],
        system_includes = .["mingw_w64/mingw-w64-headers/include"],
        cplusplus = true,
        com_interfaces = true,
        // The identifiers are constants named for the interface; the objects are in a static library.
        omit_prefixes = .["IID_", "ID3D10Effect"],
        // `d3d11(INCLUDE_DEBUG_BINDINGS)` adds the debug layer's interfaces.
        groups = .[.{ name = "debug", paths = .["d3d11sdklayers.h"] }],
        // The descriptions take these flags as plain integers; each holds the values of the enum of its name.
        member_types = .[
            .["D3D11_*", "BindFlags", "D3D11_BIND_FLAG"],
            .["D3D11_*", "CPUAccessFlags", "D3D11_CPU_ACCESS_FLAG"],
            .["D3D11_BUFFER_DESC", "MiscFlags", "D3D11_RESOURCE_MISC_FLAG"],
            .["D3D11_TEXTURE1D_DESC", "MiscFlags", "D3D11_RESOURCE_MISC_FLAG"],
            .["D3D11_TEXTURE2D_DESC", "MiscFlags", "D3D11_RESOURCE_MISC_FLAG"],
            .["D3D11_TEXTURE3D_DESC", "MiscFlags", "D3D11_RESOURCE_MISC_FLAG"],
        ],
        library = "d3d11",
        preamble = "#import \"internal/bindings/windows-api\";\n#import \"dxgi\";\n#import \"d3d_common\";\n#import \"d3d11_shader\";\n#import \"d3d_compiler\";\nd3d11 :: #library,system \"d3d11\"; @native(external)",
    },
    .{
        name = "d3d12",
        folder = "mingw_w64/mingw-w64-headers/include",
        headers = .["d3d12.h", "d3d12sdklayers.h"],
        system_includes = .["mingw_w64/mingw-w64-headers/include"],
        // The shader component mapping and filter helpers of `d3d12.h`: their bodies mask and shift untyped integers, so the
        // parameters are written here. The mapping is the `UINT` a view description holds.
        function_macros = true,
        function_macro_types = .[
            .{ name = "D3D12_ENCODE_SHADER_4_COMPONENT_MAPPING", parameters = .["s32", "s32", "s32", "s32"], result = "u32" },
            .{ name = "D3D12_DECODE_SHADER_4_COMPONENT_MAPPING", parameters = .["s32", "u32"] },
            .{ name = "D3D12_ENCODE_BASIC_FILTER", parameters = .["s32", "s32", "s32", "s32"] },
            .{ name = "D3D12_ENCODE_ANISOTROPIC_FILTER", parameters = .["s32"] },
            .{ name = "D3D12_DECODE_MAG_FILTER", parameters = .["s32"] },
            .{ name = "D3D12_DECODE_MIN_FILTER", parameters = .["s32"] },
            .{ name = "D3D12_DECODE_MIP_FILTER", parameters = .["s32"] },
            .{ name = "D3D12_DECODE_IS_ANISOTROPIC_FILTER", parameters = .["s32"] },
            .{ name = "D3D12_DECODE_FILTER_REDUCTION", parameters = .["s32"] },
            .{ name = "D3D12_DECODE_IS_COMPARISON_FILTER", parameters = .["s32"] },
        ],
        cplusplus = true,
        com_interfaces = true,
        // The identifiers are constants named for the interface; the objects are in a static library.
        omit_prefixes = .["IID_", "ID3D10Effect"],
        // `d3d12(INCLUDE_DEBUG_BINDINGS)` adds the debug layer's interfaces.
        groups = .[.{ name = "debug", paths = .["d3d12sdklayers.h"] }],
        library = "d3d12",
        preamble = "#import \"internal/bindings/windows-api\";\n#import \"dxgi\";\n#import \"d3d_common\";\n#import \"d3d12_shader\";\n#import \"d3d_compiler\";\nd3d12 :: #library,system \"d3d12\"; @native(external)",
    },
    .{
        name = "SDL",
        enum_constants = true,
        bit_enums_are_flags = true,
        // The `SDL_INIT_*` macros are the flags of `SDL_Init`, which the headers take as an integer.
        typedef_enums_from_macros = .[.["SDL_InitFlags", "SDL_INIT_", "/sdl.h"]],
        // The last value of each (`SDL_NUM_SCANCODES`) hides the prefix the others share.
        enum_prefixes = .[.["SDL_Scancode", "SDL_SCANCODE_"], .["SDL_SystemCursor", "SDL_SYSTEM_CURSOR_"], .["SDL_LogPriority", "SDL_LOG_PRIORITY_"]],
        parameter_types = .[
            .["SDL_Init", "flags", "SDL_InitFlags"],
            .["SDL_InitSubSystem", "flags", "SDL_InitFlags"],
            .["SDL_QuitSubSystem", "flags", "SDL_InitFlags"],
            .["SDL_WasInit", "flags", "SDL_InitFlags"],
            .["SDL_CreateWindow", "flags", "SDL_WindowFlags"],
            .["SDL_CreateWindowAndRenderer", "window_flags", "SDL_WindowFlags"],
            .["SDL_CreateRenderer", "flags", "SDL_RendererFlags"],
        ],
        // The flags of a window or renderer read as the enum they belong to, so `SDL_WINDOW_OPENGL | SDL_WINDOW_RESIZABLE` is an
        // `SDL_WindowFlags`, which `SDL_CreateWindow` takes, and so does what `SDL_GetWindowFlags` returns.
        typed_enum_constants = .["SDL_WindowFlags", "SDL_RendererFlags"],
        result_types = .[.["SDL_GetWindowFlags", "SDL_WindowFlags"]],
        // The `type` of an event is one of `SDL_EventType`, and `SDL_Keycode` is the keys' enum.
        member_types = .[.["SDL_*Event", "type", "SDL_EventType"]],
        typedef_types = .[.["SDL_Keycode", "SDL_KeyCode"]],
        folder = "sdl2-runtime-headers/include/SDL2",
        headers = .["SDL.h"],
        // Their members depend on the windowing system: `SDL_syswm` declares them for each.
        omit = .["SDL_SysWMinfo", "SDL_SysWMmsg"],
        // A button number shifted into its mask, and the record that `SDL_VERSION` fills.
        function_macros = true,
        function_macro_types = .[
            .{ name = "SDL_BUTTON", parameters = .["s32"], result = "u32" },
            .{ name = "SDL_VERSION", parameters = .["*SDL_version"] },
        ],
        library = "SDL2",
        preamble = "#if OS == .WINDOWS {\n    FILE :: struct {}\n} else {\n    #import \"POSIX\";\n}",
        exported = "SDL2 :: #library,system \"SDL2\";",
    },
    .{
        // The window handles of `SDL_GetWindowWMInfo`, read once per windowing system (`declarations/syswm-<os>.jai`).
        name = "SDL_syswm",
        enum_constants = true,
        folder = "sdl2-runtime-headers/include/SDL2",
        // The header alone is staged in a folder of its own (`generate.py`), so that the SDL headers it includes are system headers and stay unbound.
        headers = .["@sdl_syswm/SDL_syswm.h"],
        system_includes = .["sdl2-runtime-headers/include/SDL2", "x11/include", "xorgproto/include", "mingw_w64/mingw-w64-headers/include"],
        // `SDL2`, the `#library` constant, is the one `SDL/declarations.jai` exports: both files are one module.
        library = "SDL2",
        preamble = "#if OS == .WINDOWS {\n    #import \"Windows\";\n} else #if OS == .LINUX {\n    #import \"X11\";\n}",
    },
    .{
        name = "X11",
        c_enums = true,
        folder = "x11/include/X11",
        headers = .["Xlib.h", "Xutil.h", "@xorgproto/include/X11/X.h", "@xorgproto/include/X11/Xdefs.h", "@xorgproto/include/X11/Xatom.h", "@xorgproto/include/X11/keysymdef.h", "@xorgproto/include/X11/extensions/XKB.h", "@xorgproto/include/X11/extensions/XKBstr.h", "XKBlib.h", "Xresource.h", "@libglvnd/include/GL/glx.h", "@libglvnd/include/GL/glxext.h"],
        system_types = .["GLubyte"],
        // What glxext.h declares with the OpenGL types that the `GL` module declares.
        omit = .["glXAllocateMemoryNV", "glXFreeMemoryNV"],
        omit_prefixes = .["PFNGLX"],
        system_includes = .["x11/include", "xorgproto/include", "libglvnd/include", "opengl_registry/api", "egl_registry/api"],
        library = "libX11",
        prefix_libraries = .[.["glX", "glx"]],
        // The display macros take the `*Display` a program holds and cast it to `_XPrivDisplay`; a screen number is
        // only an index, and an image only calls through its own function pointer.
        function_macros = true,
        function_macro_parameter_types = .[.["_XPrivDisplay", "*Display"]],
        function_macro_types = .[
            .{ name = "ScreenOfDisplay", parameters = .["", "s32"] },
            .{ name = "XDestroyImage", parameters = .["*XImage"] },
        ],
        preamble = "#import \"POSIX\";\nwchar_t :: s32;\nlibX11 :: #library,system \"X11\";\nglx :: #library,system \"GLX\"; @native(external)",
    },
    .{
        name = "POSIX_macos",
        groups = POSIX_PARTS,
        remainder = "types",
        host_sdk = true,
        // The flags, type and protocol of `addrinfo` hold the values of the macros that the headers name them with.
        member_types = .[.["addrinfo", "ai_flags", "AI"], .["addrinfo", "ai_socktype", "SOCK"], .["addrinfo", "ai_protocol", "IPPROTO"]],
        bit_enums_are_flags = true,
        omit_bitfield_helpers = true,
        // The flags, type, protocol and direction parameters of the socket calls take the enums the macros of their headers
        // give, as the `Socket` module's callers pass them (`socket(AF_INET, .SOCK_STREAM, .TCP)`).
        parameter_types = SOCKET_PARAMETERS_MACOS,
        infer_macro_enums = .["/sys/socket.h", "/netinet/", "/netinet6/", "/arpa/", "/netdb.h", "/net/", "/ifaddrs.h", "/sys/un.h"],
        renames = .[.["stat", "stat_t"], .["sigaction", "sigaction_t"], .["wait", "wait_t"], .["__stdinp", "stdin"], .["__stdoutp", "stdout"], .["__stderrp", "stderr"]],
        // The descriptors `socketpair` fills in are the array a program holds, as in glibc's header.
        pointer_parameter_types = .[.["socketpair", "unknown3", "[2] s32"]],
        // `kevent64` is written as `c_kevent64`: `poll/extras.jai` wraps it for the enums of its events.
        rename_functions = .[.["kevent64", "c_kevent64"]],
        omit_functions = .["pause"],
        omit = .["free", "malloc", "calloc", "realloc", "memcmp", "memcpy", "memmove", "memset", "exit", "abort", "abs", "log", "basename", "isdigit", "acos", "asin", "atan", "atan2", "ceil", "cos", "exp", "floor", "isinf", "isnan", "ldexp", "pow", "sin", "sqrt", "tan"],
        bound_paths = .["/usr/include/"],
        headers = POSIX_MACOS_HEADERS,
        library = "libc",
        preamble = "#import \"Math\";\n// The 128-bit vector registers of the ARM saved contexts.\nU128 :: [2] u64;\n// The compiler's variadic argument list: a pointer on ARM64 and a one-element array of this record on x86-64.\n#if CPU == .ARM64 {\n    __builtin_va_list :: *u8;\n} else {\n    __va_list_tag :: struct {\n        gp_offset: u32;\n        fp_offset: u32;\n        overflow_arg_area: *void;\n        reg_save_area: *void;\n    }\n    __builtin_va_list :: [1] __va_list_tag;\n}\n// A C block, which these declarations only pass around as a pointer.\nBlock :: *void;\nlibc :: #library,system \"c\"; @native(external)",
    },
    .{
        name = "POSIX_ios",
        groups = POSIX_PARTS,
        remainder = "types",
        host_sdk = true,
        // The flags, type and protocol of `addrinfo` hold the values of the macros that the headers name them with.
        member_types = .[.["addrinfo", "ai_flags", "AI"], .["addrinfo", "ai_socktype", "SOCK"], .["addrinfo", "ai_protocol", "IPPROTO"]],
        bit_enums_are_flags = true,
        omit_bitfield_helpers = true,
        // The flags, type, protocol and direction parameters of the socket calls take the enums the macros of their headers
        // give, as the `Socket` module's callers pass them (`socket(AF_INET, .SOCK_STREAM, .TCP)`).
        parameter_types = SOCKET_PARAMETERS_MACOS,
        infer_macro_enums = .["/sys/socket.h", "/netinet/", "/netinet6/", "/arpa/", "/netdb.h", "/net/", "/ifaddrs.h", "/sys/un.h"],
        renames = .[.["stat", "stat_t"], .["sigaction", "sigaction_t"], .["wait", "wait_t"], .["__stdinp", "stdin"], .["__stdoutp", "stdout"], .["__stderrp", "stderr"]],
        // The descriptors `socketpair` fills in are the array a program holds, as in glibc's header.
        pointer_parameter_types = .[.["socketpair", "unknown3", "[2] s32"]],
        // `kevent64` is written as `c_kevent64`: `poll/extras.jai` wraps it for the enums of its events.
        rename_functions = .[.["kevent64", "c_kevent64"]],
        omit_functions = .["pause"],
        omit = .["free", "malloc", "calloc", "realloc", "memcmp", "memcpy", "memmove", "memset", "exit", "abort", "abs", "log", "basename", "isdigit", "acos", "asin", "atan", "atan2", "ceil", "cos", "exp", "floor", "isinf", "isnan", "ldexp", "pow", "sin", "sqrt", "tan"],
        bound_paths = .["/usr/include/"],
        headers = POSIX_IOS_HEADERS,
        library = "libc",
        preamble = "#import \"Math\";\n// The 128-bit vector registers of the ARM saved contexts.\nU128 :: [2] u64;\n// The compiler's variadic argument list: a pointer on ARM64 and a one-element array of this record on x86-64.\n#if CPU == .ARM64 {\n    __builtin_va_list :: *u8;\n} else {\n    __va_list_tag :: struct {\n        gp_offset: u32;\n        fp_offset: u32;\n        overflow_arg_area: *void;\n        reg_save_area: *void;\n    }\n    __builtin_va_list :: [1] __va_list_tag;\n}\n// A C block, which these declarations only pass around as a pointer.\nBlock :: *void;\nlibc :: #library,system \"c\"; @native(external)",
    },
    .{
        name = "POSIX_linux",
        groups = POSIX_PARTS,
        remainder = "types",
        host_sdk = true,
        // The flags, type and protocol of `addrinfo` hold the values of the macros that the headers name them with.
        member_types = .[.["addrinfo", "ai_flags", "AI"], .["addrinfo", "ai_socktype", "__socket_type"], .["addrinfo", "ai_protocol", "IPPROTO"]],
        bit_enums_are_flags = true,
        omit_bitfield_helpers = true,
        // The flags, type, protocol and direction parameters of the socket calls take the enums the macros of their headers
        // give, as the `Socket` module's callers pass them (`socket(AF_INET, .SOCK_STREAM, .TCP)`).
        parameter_types = SOCKET_PARAMETERS_LINUX,
        infer_macro_enums = .["/sys/socket.h", "/netinet/", "/netinet6/", "/arpa/", "/netdb.h", "/net/", "/ifaddrs.h", "/sys/un.h", "/bits/socket", "/bits/sockaddr.h", "/bits/in.h", "/bits/netdb.h", "/asm/socket.h", "/asm-generic/socket.h", "/linux/in.h", "/linux/if.h"],
        renames = .[.["stat", "stat_t"], .["stat64", "stat64_t"], .["sigaction", "sigaction_t"], .["statx", "statx_t"]],
        // `stat.jai` wraps these: the 64-bit ARM kernel fills its own record there.
        rename_functions = .[.["stat", "c_stat"], .["lstat", "c_lstat"], .["fstat", "c_fstat"]],
        omit_functions = .["pause", "free", "malloc", "calloc", "realloc", "memcmp", "memcpy", "memmove", "memset", "exit", "abort", "abs", "log", "basename", "isdigit", "acos", "asin", "atan", "atan2", "ceil", "cos", "exp", "floor", "isinf", "isnan", "ldexp", "pow", "sin", "sqrt", "tan"],
        defines = .["_GNU_SOURCE"],
        bound_paths = .["/usr/include/"],
        prefix_libraries = .[.["dl", "libdl"], .["pthread_", "libpthread"], .["__sched_", "libpthread"], .["clone", "libpthread"], .["aio_", "librt"], .["lio_", "librt"], .["timer_", "librt"], .["shm_", "librt"], .["mq_", "librt"]],
        headers = .["@sdk/usr/include/stdlib.h", "@sdk/usr/include/stdio.h", "@sdk/usr/include/string.h", "@sdk/usr/include/strings.h", "@sdk/usr/include/unistd.h", "@sdk/usr/include/fcntl.h", "@sdk/usr/include/sys/stat.h", "@sdk/usr/include/sys/types.h", "@sdk/usr/include/sys/mman.h", "@sdk/usr/include/dirent.h", "@sdk/usr/include/signal.h", "@sdk/usr/include/pthread.h", "@sdk/usr/include/dlfcn.h", "@sdk/usr/include/errno.h", "@sdk/usr/include/time.h", "@sdk/usr/include/sys/time.h", "@sdk/usr/include/sys/socket.h", "@sdk/usr/include/netinet/in.h", "@sdk/usr/include/netinet/tcp.h", "@sdk/usr/include/arpa/inet.h", "@sdk/usr/include/netdb.h", "@sdk/usr/include/poll.h", "@sdk/usr/include/sys/select.h", "@sdk/usr/include/sys/wait.h", "@sdk/usr/include/sys/resource.h", "@sdk/usr/include/sys/ioctl.h", "@sdk/usr/include/termios.h", "@sdk/usr/include/sys/uio.h", "@sdk/usr/include/sys/un.h", "@sdk/usr/include/semaphore.h", "@sdk/usr/include/spawn.h", "@sdk/usr/include/sched.h", "@sdk/usr/include/locale.h", "@sdk/usr/include/wchar.h", "@sdk/usr/include/ctype.h", "@sdk/usr/include/setjmp.h", "@sdk/usr/include/sys/syscall.h", "@sdk/usr/include/sys/utsname.h", "@sdk/usr/include/sys/param.h", "@sdk/usr/include/libgen.h", "@sdk/usr/include/glob.h", "@sdk/usr/include/fnmatch.h", "@sdk/usr/include/ifaddrs.h", "@sdk/usr/include/net/if.h", "@sdk/usr/include/sys/mount.h", "@sdk/usr/include/sys/statvfs.h", "@sdk/usr/include/utime.h", "@sdk/usr/include/wordexp.h", "@sdk/usr/include/regex.h", "@sdk/usr/include/fts.h", "@sdk/usr/include/sys/file.h", "@sdk/usr/include/sys/random.h", "@sdk/usr/include/sys/sem.h", "@sdk/usr/include/sys/shm.h", "@sdk/usr/include/sys/msg.h", "@sdk/usr/include/sys/ipc.h", "@sdk/usr/include/net/route.h", "@sdk/usr/include/netinet/ip.h", "@sdk/usr/include/netinet/udp.h", "@sdk/usr/include/netinet/ip_icmp.h", "@sdk/usr/include/netinet/in_systm.h", "@sdk/usr/include/netinet/ip6.h", "@sdk/usr/include/sys/cdefs.h", "@sdk/usr/include/sys/timeb.h", "@sdk/usr/include/sys/times.h", "@sdk/usr/include/pwd.h", "@sdk/usr/include/grp.h", "@sdk/usr/include/langinfo.h", "@sdk/usr/include/iconv.h", "@sdk/usr/include/inttypes.h", "@sdk/usr/include/stdint.h", "@sdk/usr/include/limits.h", "@sdk/usr/include/math.h", "@sdk/usr/include/complex.h", "@sdk/usr/include/fenv.h", "@sdk/usr/include/assert.h", "@sdk/usr/include/getopt.h", "@sdk/usr/include/monetary.h", "@sdk/usr/include/nl_types.h", "@sdk/usr/include/paths.h", "@sdk/usr/include/malloc.h", "@sdk/usr/include/sys/xattr.h", "@sdk/usr/include/sys/queue.h", "@sdk/usr/include/sys/reboot.h", "@sdk/usr/include/sys/ptrace.h", "@sdk/usr/include/utmpx.h", "@sdk/usr/include/syslog.h", "@sdk/usr/include/ulimit.h", "@sdk/usr/include/search.h", "@sdk/usr/include/err.h", "@sdk/usr/include/sysexits.h", "@sdk/usr/include/ar.h", "@sdk/usr/include/aio.h", "@sdk/usr/include/tar.h", "@sdk/usr/include/cpio.h", "@sdk/usr/include/fmtmsg.h", "@sdk/usr/include/ftw.h", "@sdk/usr/include/sys/epoll.h", "@sdk/usr/include/sys/inotify.h", "@sdk/usr/include/sys/eventfd.h", "@sdk/usr/include/sys/signalfd.h", "@sdk/usr/include/sys/timerfd.h", "@sdk/usr/include/sys/prctl.h", "@sdk/usr/include/sys/sendfile.h", "@sdk/usr/include/sys/auxv.h", "@sdk/usr/include/sys/sysinfo.h", "@sdk/usr/include/sys/statfs.h", "@sdk/usr/include/sys/vfs.h", "@sdk/usr/include/sys/fsuid.h", "@sdk/usr/include/sys/personality.h", "@sdk/usr/include/mntent.h", "@sdk/usr/include/pty.h", "@sdk/usr/include/execinfo.h", "@sdk/usr/include/ucontext.h", "@sdk/usr/include/sys/ucontext.h", "@sdk/usr/include/sys/user.h", "@sdk/usr/include/gnu/libc-version.h", "@sdk/usr/include/sys/mtio.h", "@sdk/usr/include/sys/klog.h", "@sdk/usr/include/sys/timex.h", "@sdk/usr/include/sys/quota.h", "@sdk/usr/include/sys/swap.h", "@sdk/usr/include/sys/vt.h", "@sdk/usr/include/sys/kd.h", "@sdk/usr/include/sys/fanotify.h", "@sdk/usr/include/sys/pidfd.h", "@sdk/usr/include/sys/gmon.h", "@sdk/usr/include/sys/acct.h", "@sdk/usr/include/sys/sysmacros.h", "@sdk/usr/include/sys/socketvar.h", "@sdk/usr/include/sys/signal.h", "@sdk/usr/include/sys/ttydefaults.h", "@sdk/usr/include/net/ethernet.h", "@sdk/usr/include/net/if_arp.h", "@sdk/usr/include/netinet/if_ether.h", "@sdk/usr/include/netinet/icmp6.h", "@sdk/usr/include/netinet/ether.h", "@sdk/usr/include/netinet/igmp.h", "@sdk/usr/include/netpacket/packet.h", "@sdk/usr/include/elf.h", "@sdk/usr/include/endian.h", "@sdk/usr/include/byteswap.h", "@sdk/usr/include/envz.h", "@sdk/usr/include/argz.h", "@sdk/usr/include/obstack.h", "@sdk/usr/include/printf.h", "@sdk/usr/include/libintl.h", "@sdk/usr/include/lastlog.h", "@sdk/usr/include/utmp.h", "@sdk/usr/include/resolv.h", "@sdk/usr/include/sgtty.h", "@sdk/usr/include/shadow.h", "@sdk/usr/include/threads.h", "@sdk/usr/include/uchar.h", "@sdk/usr/include/wctype.h"],
        library = "libc",
        preamble = "#import \"Math\";\n// The 128-bit vector registers of the ARM saved contexts.\nU128 :: [2] u64;\n// The compiler's variadic argument list, which the C library's `va_list` names: its layout depends on the CPU.\n#if CPU == .X64 {\n    __va_list_tag :: struct {\n        gp_offset: u32;\n        fp_offset: u32;\n        overflow_arg_area: *void;\n        reg_save_area: *void;\n    }\n\n    __gnuc_va_list :: [1] __va_list_tag;\n} else #if CPU == .ARM64 {\n    __gnuc_va_list :: struct {\n        stack: *void;\n        gr_top: *void;\n        vr_top: *void;\n        gr_offs: s32;\n        vr_offs: s32;\n    }\n} else #if ARCHITECTURE == .ARM {\n    __gnuc_va_list :: struct {\n        ap: *void;\n    }\n} else #if ARCHITECTURE == .S390X {\n    __va_list_tag :: struct {\n        gpr: s64;\n        fpr: s64;\n        overflow_arg_area: *void;\n        reg_save_area: *void;\n    }\n\n    __gnuc_va_list :: [1] __va_list_tag;\n} else {\n    __gnuc_va_list :: *void;\n}\nlibc :: #library,system \"c\"; @native(external)\nlibdl :: #library,system \"dl\"; @native(external)\nlibpthread :: #library,system \"pthread\"; @native(external)\nlibrt :: #library,system \"rt\"; @native(external)",
    },
    .{
        name = "Io_Uring",
        headers = .["linux_io_uring/include/uapi/linux/io_uring.h"],
        bound_paths = .["/include/uapi/linux/io_uring.h", "/linux/time_types.h"],
        omit_prefixes = .["__kernel_old_", "__kernel_itimerspec", "__kernel_sock_"],
        bit_enums_are_flags = false,
        omit_bitfield_helpers = true,
        // Each drops a prefix the generator cannot find from one value, or that is not the one all values share.
        enum_prefixes = .[.["io_uring_zcrx_area_flags", "IORING_ZCRX_AREA_"], .["zcrx_reg_flags", "ZCRX_REG_"], .["zcrx_features", "ZCRX_FEATURE_"], .["zcrx_ctrl_op", "ZCRX_CTRL_"], .["zcrx_ctrl_op", "__ZCRX_CTRL_"]],
        library = "libc",
        preamble = "",
    },
    .{
        name = "Linux",
        host_sdk = true,
        bit_enums_are_flags = true,
        omit_bitfield_helpers = true,
        enum_constants = true,
        bound_paths = .["/linux/input", "/linux/io_uring.h", "/linux/time_types.h", "/linux/eventpoll.h"],
        // `linux/eventpoll.h` is read for `EPOLLNVAL`, which glibc's `sys/epoll.h` lacks; POSIX declares the rest of it.
        omit = .["epoll_event", "EPOLL_CLOEXEC", "EPOLL_CTL_ADD", "EPOLL_CTL_DEL", "EPOLL_CTL_MOD", "EPOLLIN", "EPOLLPRI", "EPOLLOUT", "EPOLLERR", "EPOLLHUP", "EPOLLRDNORM", "EPOLLRDBAND", "EPOLLWRNORM", "EPOLLWRBAND", "EPOLLMSG", "EPOLLRDHUP", "EPOLLEXCLUSIVE", "EPOLLWAKEUP", "EPOLLONESHOT", "EPOLLET"],
        defines = .["_GNU_SOURCE"],
        headers = .["@sdk/usr/include/linux/input.h", "@sdk/usr/include/linux/io_uring.h", "@sdk/usr/include/linux/eventpoll.h"],
        library = "libc",
        preamble = "#import \"POSIX\";\nlibc :: #library,system \"c\"; @native(external)",
    },
    .{
        name = "evdev",
        headers = .["libevdev/libevdev/libevdev.h", "libevdev/libevdev/libevdev-uinput.h"],
        system_includes = .["libevdev"],
        bit_enums_are_flags = true,
        library = "evdev_library",
        // The records of `linux/input.h` are the `Linux` module's.
        preamble = "#import \"Linux\";\nevdev_library :: #library,system \"evdev\"; @native(external)",
    },
    .{
        name = "dxc_compiler",
        cplusplus = true,
        includes = .["dxc-sdk/include"],
        windows_forced_includes = .["windows.h", "unknwn.h"],
        system_includes = .["mingw_w64/mingw-w64-headers/include"],
        headers = .["dxc-sdk/include/dxc/dxcapi.h"],
        library = "dxcompiler",
        preamble = "#import \"internal/bindings/windows-api\";\ndxcompiler :: #library,system \"dxcompiler\"; @native(external)",
    },
    .{
        name = "POSIX_android",
        groups = POSIX_PARTS,
        remainder = "types",
        host_sdk = true,
        // The flags, type and protocol of `addrinfo` hold the values of the macros that the headers name them with.
        member_types = .[.["addrinfo", "ai_flags", "AI"], .["addrinfo", "ai_socktype", "SOCK"], .["addrinfo", "ai_protocol", "IPPROTO"]],
        bit_enums_are_flags = true,
        omit_bitfield_helpers = true,
        // The flags, type, protocol and direction parameters of the socket calls take the enums the macros of their headers
        // give, as the `Socket` module's callers pass them (`socket(AF_INET, .SOCK_STREAM, .TCP)`).
        parameter_types = SOCKET_PARAMETERS_ANDROID,
        infer_macro_enums = .["/sys/socket.h", "/netinet/", "/netinet6/", "/arpa/", "/netdb.h", "/net/", "/ifaddrs.h", "/sys/un.h", "/bits/socket", "/bits/sockaddr.h", "/bits/in.h", "/bits/netdb.h", "/asm/socket.h", "/asm-generic/socket.h", "/linux/in.h", "/linux/if.h"],
        renames = .[.["stat", "stat_t"], .["stat64", "stat64_t"], .["sigaction", "sigaction_t"], .["statx", "statx_t"]],
        // The descriptors `pipe` fills in are the array a program holds, as in glibc's header.
        pointer_parameter_types = .[.["pipe", "__fds", "[2] s32"]],
        // `linux/hdlc/ioctl.h` also defines `CLOCK_*` (modes of a serial line), so the headers alone do not place them.
        typedef_enums_from_macros = .[.["clockid_t", "CLOCK_", "/time.h"]],
        omit_functions = .["pause", "free", "malloc", "calloc", "realloc", "memcmp", "memcpy", "memmove", "memset", "exit", "abort", "abs", "log", "basename", "isdigit", "acos", "asin", "atan", "atan2", "ceil", "cos", "exp", "floor", "isinf", "isnan", "ldexp", "pow", "sin", "sqrt", "tan"],
        bound_paths = .["/usr/include/"],
        headers = .["@sdk/usr/include/stdlib.h", "@sdk/usr/include/stdio.h", "@sdk/usr/include/string.h", "@sdk/usr/include/strings.h", "@sdk/usr/include/unistd.h", "@sdk/usr/include/fcntl.h", "@sdk/usr/include/sys/stat.h", "@sdk/usr/include/sys/types.h", "@sdk/usr/include/sys/mman.h", "@sdk/usr/include/dirent.h", "@sdk/usr/include/signal.h", "@sdk/usr/include/pthread.h", "@sdk/usr/include/dlfcn.h", "@sdk/usr/include/errno.h", "@sdk/usr/include/time.h", "@sdk/usr/include/sys/time.h", "@sdk/usr/include/sys/socket.h", "@sdk/usr/include/netinet/in.h", "@sdk/usr/include/netinet/tcp.h", "@sdk/usr/include/arpa/inet.h", "@sdk/usr/include/netdb.h", "@sdk/usr/include/poll.h", "@sdk/usr/include/sys/select.h", "@sdk/usr/include/sys/wait.h", "@sdk/usr/include/sys/resource.h", "@sdk/usr/include/sys/ioctl.h", "@sdk/usr/include/termios.h", "@sdk/usr/include/sys/uio.h", "@sdk/usr/include/sys/un.h", "@sdk/usr/include/semaphore.h", "@sdk/usr/include/spawn.h", "@sdk/usr/include/sched.h", "@sdk/usr/include/locale.h", "@sdk/usr/include/wchar.h", "@sdk/usr/include/ctype.h", "@sdk/usr/include/setjmp.h", "@sdk/usr/include/sys/syscall.h", "@sdk/usr/include/sys/utsname.h", "@sdk/usr/include/sys/param.h", "@sdk/usr/include/libgen.h", "@sdk/usr/include/glob.h", "@sdk/usr/include/fnmatch.h", "@sdk/usr/include/ifaddrs.h", "@sdk/usr/include/net/if.h", "@sdk/usr/include/sys/mount.h", "@sdk/usr/include/sys/statvfs.h", "@sdk/usr/include/utime.h", "@sdk/usr/include/regex.h", "@sdk/usr/include/fts.h", "@sdk/usr/include/sys/file.h", "@sdk/usr/include/sys/random.h", "@sdk/usr/include/sys/sem.h", "@sdk/usr/include/sys/shm.h", "@sdk/usr/include/sys/msg.h", "@sdk/usr/include/sys/ipc.h", "@sdk/usr/include/net/route.h", "@sdk/usr/include/netinet/ip.h", "@sdk/usr/include/netinet/udp.h", "@sdk/usr/include/netinet/ip_icmp.h", "@sdk/usr/include/netinet/in_systm.h", "@sdk/usr/include/netinet/ip6.h", "@sdk/usr/include/sys/cdefs.h", "@sdk/usr/include/sys/times.h", "@sdk/usr/include/pwd.h", "@sdk/usr/include/grp.h", "@sdk/usr/include/langinfo.h", "@sdk/usr/include/iconv.h", "@sdk/usr/include/inttypes.h", "@sdk/usr/include/stdint.h", "@sdk/usr/include/limits.h", "@sdk/usr/include/math.h", "@sdk/usr/include/complex.h", "@sdk/usr/include/fenv.h", "@sdk/usr/include/assert.h", "@sdk/usr/include/getopt.h", "@sdk/usr/include/nl_types.h", "@sdk/usr/include/paths.h", "@sdk/usr/include/malloc.h", "@sdk/usr/include/sys/xattr.h", "@sdk/usr/include/sys/queue.h", "@sdk/usr/include/sys/reboot.h", "@sdk/usr/include/sys/ptrace.h", "@sdk/usr/include/utmpx.h", "@sdk/usr/include/syslog.h", "@sdk/usr/include/search.h", "@sdk/usr/include/err.h", "@sdk/usr/include/sysexits.h", "@sdk/usr/include/ar.h", "@sdk/usr/include/tar.h", "@sdk/usr/include/cpio.h", "@sdk/usr/include/ftw.h", "@sdk/usr/include/sys/epoll.h", "@sdk/usr/include/sys/inotify.h", "@sdk/usr/include/sys/eventfd.h", "@sdk/usr/include/sys/signalfd.h", "@sdk/usr/include/sys/timerfd.h", "@sdk/usr/include/sys/prctl.h", "@sdk/usr/include/sys/sendfile.h", "@sdk/usr/include/sys/auxv.h", "@sdk/usr/include/sys/sysinfo.h", "@sdk/usr/include/sys/statfs.h", "@sdk/usr/include/sys/vfs.h", "@sdk/usr/include/sys/fsuid.h", "@sdk/usr/include/sys/personality.h", "@sdk/usr/include/mntent.h", "@sdk/usr/include/pty.h", "@sdk/usr/include/execinfo.h", "@sdk/usr/include/ucontext.h", "@sdk/usr/include/sys/ucontext.h", "@sdk/usr/include/sys/user.h", "@sdk/usr/include/sys/mtio.h", "@sdk/usr/include/sys/klog.h", "@sdk/usr/include/sys/timex.h", "@sdk/usr/include/sys/quota.h", "@sdk/usr/include/sys/swap.h", "@sdk/usr/include/sys/vt.h", "@sdk/usr/include/sys/pidfd.h", "@sdk/usr/include/sys/sysmacros.h", "@sdk/usr/include/sys/signal.h", "@sdk/usr/include/sys/ttydefaults.h", "@sdk/usr/include/net/ethernet.h", "@sdk/usr/include/net/if_arp.h", "@sdk/usr/include/netinet/if_ether.h", "@sdk/usr/include/netinet/icmp6.h", "@sdk/usr/include/netinet/ether.h", "@sdk/usr/include/netpacket/packet.h", "@sdk/usr/include/elf.h", "@sdk/usr/include/endian.h", "@sdk/usr/include/byteswap.h", "@sdk/usr/include/lastlog.h", "@sdk/usr/include/utmp.h", "@sdk/usr/include/resolv.h", "@sdk/usr/include/threads.h", "@sdk/usr/include/uchar.h", "@sdk/usr/include/wctype.h", "@sdk/usr/include/sys/system_properties.h", "@sdk/usr/include/sys/capability.h", "@sdk/usr/include/sys/cachectl.h", "@sdk/usr/include/sys/hwprobe.h", "@sdk/usr/include/sys/thread_properties.h", "@sdk/usr/include/sys/procfs.h", "@sdk/usr/include/sys/errno.h", "@sdk/usr/include/sys/fcntl.h", "@sdk/usr/include/sys/poll.h", "@sdk/usr/include/sys/unistd.h", "@sdk/usr/include/sys/endian.h", "@sdk/usr/include/sys/sysconf.h", "@sdk/usr/include/sys/limits.h", "@sdk/usr/include/sys/ifunc.h", "@sdk/usr/include/net/if_packet.h", "@sdk/usr/include/netinet/in6.h", "@sdk/usr/include/stdio_ext.h", "@sdk/usr/include/error.h", "@sdk/usr/include/link.h", "@sdk/usr/include/termio.h", "@sdk/usr/include/wait.h", "@sdk/usr/include/syscall.h", "@sdk/usr/include/xlocale.h", "@sdk/usr/include/memory.h", "@sdk/usr/include/alloca.h", "@sdk/usr/include/features.h", "@sdk/usr/include/android/api-level.h", "@sdk/usr/include/android/versioning.h", "@sdk/usr/include/sys/reg.h"],
        library = "libc",
        pointer_difference = true,
        preamble = "#import \"Math\";\n// The 128-bit vector registers of the ARM saved contexts.\nU128 :: [2] u64;\n// The compiler's variadic argument list, which the C library's `va_list` names: its layout depends on the CPU.\n#if CPU == .X64 {\n    __va_list_tag :: struct {\n        gp_offset: u32;\n        fp_offset: u32;\n        overflow_arg_area: *void;\n        reg_save_area: *void;\n    }\n\n    __builtin_va_list :: [1] __va_list_tag;\n} else {\n    __builtin_va_list :: struct {\n        stack: *void;\n        gr_top: *void;\n        vr_top: *void;\n        gr_offs: s32;\n        vr_offs: s32;\n    }\n}\nlibc :: #library,system \"c\"; @native(external)\nlibdl :: #library,system \"dl\"; @native(external)",
    },
    .{
        name = "Android",
        host_sdk = true,
        bit_enums_are_flags = true,
        // The module's own port of the activity glue defines these, unless the program links the C glue.
        // The record names a program's own `android_app` variable would otherwise hide.
        renames = .[.["android_app", "Android_App"], .["android_poll_source", "Android_Poll_Source"]],
        omit = .["android_app_pre_exec_cmd", "android_app_post_exec_cmd", "android_app_read_cmd"],
        bound_paths = .["/usr/include/android/", "/usr/include/camera/", "/usr/include/media/", "/usr/include/jni.h", "native_app_glue"],
        prefix_libraries = .[.["ACamera", "libcamera2ndk"], .["ACaptureRequest", "libcamera2ndk"], .["ACaptureSession", "libcamera2ndk"], .["ACaptureSessionOutput", "libcamera2ndk"], .["AMedia", "libmediandk"], .["AImage", "libmediandk"], .["__android_log", "liblog"], .["android_app_", "lib_glue"], .["app_dummy", "lib_glue"]],
        headers = .["@sdk/native_app_glue/android_native_app_glue.h", "@sdk/usr/include/android/asset_manager.h", "@sdk/usr/include/android/bitmap.h", "@sdk/usr/include/android/choreographer.h", "@sdk/usr/include/android/configuration.h", "@sdk/usr/include/android/data_space.h", "@sdk/usr/include/android/hardware_buffer.h", "@sdk/usr/include/android/input.h", "@sdk/usr/include/android/keycodes.h", "@sdk/usr/include/android/log.h", "@sdk/usr/include/android/looper.h", "@sdk/usr/include/android/native_activity.h", "@sdk/usr/include/android/native_window.h", "@sdk/usr/include/android/obb.h", "@sdk/usr/include/android/rect.h", "@sdk/usr/include/android/sensor.h", "@sdk/usr/include/android/storage_manager.h", "@sdk/usr/include/android/surface_texture.h", "@sdk/usr/include/android/trace.h", "@sdk/usr/include/android/window.h", "@sdk/usr/include/android/native_window_jni.h", "@sdk/usr/include/android/asset_manager_jni.h", "@sdk/usr/include/android/hardware_buffer_jni.h", "@sdk/usr/include/android/surface_texture_jni.h", "@sdk/usr/include/camera/NdkCameraCaptureSession.h", "@sdk/usr/include/camera/NdkCameraDevice.h", "@sdk/usr/include/camera/NdkCameraError.h", "@sdk/usr/include/camera/NdkCameraManager.h", "@sdk/usr/include/camera/NdkCameraMetadata.h", "@sdk/usr/include/camera/NdkCameraMetadataTags.h", "@sdk/usr/include/camera/NdkCameraWindowType.h", "@sdk/usr/include/camera/NdkCaptureRequest.h", "@sdk/usr/include/media/NdkImage.h", "@sdk/usr/include/media/NdkImageReader.h", "@sdk/usr/include/media/NdkMediaCodec.h", "@sdk/usr/include/media/NdkMediaCrypto.h", "@sdk/usr/include/media/NdkMediaDataSource.h", "@sdk/usr/include/media/NdkMediaDrm.h", "@sdk/usr/include/media/NdkMediaError.h", "@sdk/usr/include/media/NdkMediaExtractor.h", "@sdk/usr/include/media/NdkMediaFormat.h", "@sdk/usr/include/media/NdkMediaMuxer.h"],
        library = "libandroid",
        preamble = "#import \"POSIX\";\n#import \"Math\";\nlib_glue :: #library,system \"android_native_app_glue\"; @native(external)\nlibandroid :: #library,system \"android\"; @native(external)\nlibcamera2ndk :: #library,system \"camera2ndk\"; @native(external)\nliblog :: #library,system \"log\"; @native(external)\nlibmediandk :: #library,system \"mediandk\"; @native(external)",
    },
    // The calls of `Socket` on Android that Bionic added after the lowest API level the other declarations are read for.
    .{
        name = "WASI_Libc",
        // `unistd.h` names `intptr_t`, which only the raw interface header includes (`WASI_DEFINES`).
        forced_includes = .["stdint.h"],
        headers = .["wasi_sysroot/include/wasm32-wasip1/stdio.h", "wasi_sysroot/include/wasm32-wasip1/unistd.h", "wasi_sysroot/include/wasm32-wasip1/stdlib.h", "wasi_sysroot/include/wasm32-wasip1/dirent.h", "wasi_sysroot/include/wasm32-wasip1/sys/stat.h", "wasi_sysroot/include/wasm32-wasip1/time.h"],
        bound_paths = .["/include/wasm32-wasip1/"],
        // The functions `Wasi_Runtime` and the interpreter's sandbox supply, and `struct stat`, whose layout they fill
        // in. The other records are the module's: those hosts give them Linux's layouts, not wasi-libc's.
        only = .["fopen", "close", "fclose", "fread", "fwrite", "fflush", "fileno", "fsync", "ftruncate", "ferror", "fseeko", "ftello", "stat", "lstat", "readdir", "getcwd", "chdir", "rename", "unlink", "link", "mkdir", "rmdir", "opendir", "closedir", "realpath", "clock_gettime", "nanosleep", "gmtime_r", "localtime_r", "exit", "getentropy", "dev_t", "ino_t", "nlink_t", "mode_t", "uid_t", "gid_t", "blksize_t", "blkcnt_t", "time_t"],
        renames = .[.["stat", "stat_t"]],
        library = "libc",
        preamble = "libc :: #system_library \"libc\"; @native(external)",
    },
    .{
        name = "WASI_Socket_Libc",
        headers = .["wasi_sysroot/include/wasm32-wasip1/sys/socket.h"],
        bound_paths = .["/include/wasm32-wasip1/"],
        // The calls WASI has for a socket the host pre-opened; `socket-abi-wasm.jai` declares their types.
        only = .["accept", "recv", "send", "shutdown"],
        parameter_types = .[.["send", "unknown3", "MSG"], .["recv", "unknown3", "MSG"], .["shutdown", "unknown1", "SHUT"]],
        library = "libc",
        preamble = "libc :: #system_library \"libc\"; @native(external)",
    },
    // The C library calls of `internal/libc`, which the runtime makes before any context exists: one small module for each
    // system, so that nothing more is loaded with them.
    .{
        name = "Libc_linux",
        host_sdk = true,
        bound_paths = .["/usr/include/"],
        headers = .["@sdk/usr/include/stdlib.h", "@sdk/usr/include/string.h", "@sdk/usr/include/unistd.h", "@sdk/usr/include/errno.h"],
        only = .["malloc", "realloc", "free", "memmove", "abort", "exit", "strerror", "getenv", "read", "write", "close", "__errno_location"],
        library = "libc",
        preamble = "libc :: #system_library \"libc\"; @native(external)",
    },
    .{
        name = "Libc_android",
        host_sdk = true,
        bound_paths = .["/usr/include/"],
        headers = .["@sdk/usr/include/stdlib.h", "@sdk/usr/include/string.h", "@sdk/usr/include/unistd.h", "@sdk/usr/include/errno.h"],
        only = .["malloc", "realloc", "free", "memmove", "abort", "exit", "strerror", "getenv", "read", "write", "close", "__errno"],
        library = "libc",
        preamble = "libc :: #system_library \"libc\"; @native(external)",
    },
    .{
        name = "Libc_android_log",
        host_sdk = true,
        headers = .["@sdk/usr/include/android/log.h"],
        only = .["__android_log_write"],
        library = "liblog",
        preamble = "liblog :: #system_library \"liblog\"; @native(external)",
    },
    .{
        name = "Libc_macos",
        host_sdk = true,
        bound_paths = .["/usr/include/"],
        headers = .["@sdk/usr/include/stdlib.h", "@sdk/usr/include/string.h", "@sdk/usr/include/unistd.h", "@sdk/usr/include/errno.h", "@sdk/usr/include/malloc/malloc.h"],
        only = .["malloc", "realloc", "free", "memmove", "abort", "exit", "strerror", "getenv", "read", "write", "close", "__error", "malloc_zone_from_ptr", "malloc_size"],
        library = "libc",
        // The zone is opaque here: `internal/libc` returns it as an address.
        preamble = "malloc_zone_t :: void;\nlibc :: #system_library \"libc\"; @native(external)",
    },
    .{
        name = "Libc_ios",
        host_sdk = true,
        bound_paths = .["/usr/include/"],
        headers = .["@sdk/usr/include/stdlib.h", "@sdk/usr/include/string.h", "@sdk/usr/include/unistd.h", "@sdk/usr/include/errno.h", "@sdk/usr/include/malloc/malloc.h"],
        only = .["malloc", "realloc", "free", "memmove", "abort", "exit", "strerror", "getenv", "read", "write", "close", "__error", "malloc_zone_from_ptr", "malloc_size"],
        library = "libc",
        // The zone is opaque here: `internal/libc` returns it as an address.
        preamble = "malloc_zone_t :: void;\nlibc :: #system_library \"libc\"; @native(external)",
    },
    .{
        name = "Libc_windows",
        system_includes = .["mingw", "mingw_w64/mingw-w64-headers/crt", "mingw_w64/mingw-w64-headers/include"],
        bound_paths = .["/mingw-w64-headers/crt/"],
        headers = .["mingw_w64/mingw-w64-headers/crt/stdlib.h", "mingw_w64/mingw-w64-headers/crt/string.h", "mingw_w64/mingw-w64-headers/crt/errno.h"],
        only = .["malloc", "realloc", "free", "memmove", "abort", "exit", "strerror", "getenv", "_errno"],
        library = "libc",
        preamble = "libc :: #system_library \"libc\"; @native(external)",
    },
    .{
        name = "Libc_wasm",
        // `unistd.h` names `intptr_t`, which only the raw interface header includes (`WASI_DEFINES`).
        forced_includes = .["stdint.h"],
        bound_paths = .["/include/wasm32-wasip1/"],
        headers = .["wasi_sysroot/include/wasm32-wasip1/stdlib.h", "wasi_sysroot/include/wasm32-wasip1/string.h", "wasi_sysroot/include/wasm32-wasip1/unistd.h"],
        only = .["malloc", "realloc", "free", "memmove", "abort", "exit", "strerror", "getenv", "read", "write", "close"],
        library = "libc",
        preamble = "libc :: #system_library \"libc\"; @native(external)",
    },
    // The C library calls `GL` makes for its messages and version strings.
    .{
        name = "GL_Stdio_linux",
        host_sdk = true,
        bound_paths = .["/usr/include/"],
        headers = .["@sdk/usr/include/stdio.h", "@sdk/usr/include/string.h"],
        only = .["printf", "sscanf", "fflush", "strlen"],
        library = "libc",
        // The stream is opaque here: the callers pass `fflush` a null one.
        preamble = "FILE :: void;\nlibc :: #library,system \"c\"; @native(external)",
    },
    .{
        name = "GL_Stdio_macos",
        host_sdk = true,
        bound_paths = .["/usr/include/"],
        headers = .["@sdk/usr/include/stdio.h", "@sdk/usr/include/string.h"],
        only = .["printf", "sscanf", "fflush", "strlen"],
        library = "libc",
        // The stream is opaque here: the callers pass `fflush` a null one.
        preamble = "FILE :: void;\nlibc :: #library,system \"c\"; @native(external)",
    },
    .{
        name = "GL_Stdio_windows",
        system_includes = .["mingw", "mingw_w64/mingw-w64-headers/crt", "mingw_w64/mingw-w64-headers/include"],
        bound_paths = .["/mingw-w64-headers/crt/"],
        headers = .["mingw_w64/mingw-w64-headers/crt/stdio.h", "mingw_w64/mingw-w64-headers/crt/string.h"],
        only = .["printf", "sscanf", "fflush", "strlen"],
        library = "libc",
        // The stream is opaque here: the callers pass `fflush` a null one.
        preamble = "FILE :: void;\nlibc :: #library,system \"c\"; @native(external)",
    },
    .{
        name = "Wasm_Host",
        folder = "repo/stdlib/internal/bindings/wasm-host",
        headers = .["jai_host.h"],
        library = "",
        preamble = "",
    },
    .{
        name = "Android_Random",
        host_sdk = true,
        headers = .["@sdk/usr/include/sys/random.h"],
        // `POSIX` leaves it out: the header declares it from API level 28.
        bound_paths = .["/bits/getentropy.h"],
        only = .["getentropy"],
        library = "libc",
        preamble = "libc :: #library,system \"c\"; @native(external)",
    },
    .{
        name = "Android_Netdb",
        host_sdk = true,
        defines = .["_GNU_SOURCE"],
        headers = .["@sdk/usr/include/netdb.h", "@sdk/usr/include/ifaddrs.h", "@sdk/usr/include/net/if.h", "@sdk/usr/include/sys/select.h", "@sdk/usr/include/netinet/in.h"],
        only = .["endhostent", "endnetent", "endprotoent", "freeifaddrs", "gethostbyaddr_r", "gethostbyname2_r", "getifaddrs", "getnetent", "getprotoent", "if_freenameindex", "if_nameindex", "pselect64", "sethostent", "setnetent", "setprotoent", "in6addr_any", "in6addr_loopback"],
        // The record of `if_nameindex` is POSIX's; only the function of that name is written.
        record_aliases = .[.["if_nameindex", "if_nameindex"]],
        rename_functions = .[.["if_nameindex", "if_nameindex_"]],
        library = "libc",
        preamble = "#import \"internal/bindings/posix/types\";\n#import \"internal/bindings/posix/signals\";\n#import \"internal/bindings/posix/sockets\";\n#import \"internal/bindings/posix/poll\";\n#import \"internal/bindings/posix/time\";\nlibc :: #library,system \"c\"; @native(external)",
    },
    .{
        name = "Android_AAudio",
        host_sdk = true,
        bound_paths = .["/usr/include/aaudio/"],
        headers = .["@sdk/usr/include/aaudio/AAudio.h"],
        library = "libaaudio",
        preamble = "#import \"POSIX\";\nlibaaudio :: #library,system \"aaudio\"; @native(external)",
    },
    .{
        name = "Android_EGL",
        host_sdk = true,
        bound_paths = .["/usr/include/EGL/", "/usr/include/KHR/"],
        headers = .["@sdk/usr/include/EGL/egl.h", "@sdk/usr/include/EGL/eglext.h"],
        library = "libegl",
        // The window and buffer types are `Android`'s: the window the app is given must be the one EGL takes.
        omit = .["ANativeWindow", "AHardwareBuffer"],
        preamble = "#import \"Android\";\nlibegl :: #library,system \"EGL\"; @native(external)",
    },
    .{
        name = "Android_GLES",
        host_sdk = true,
        bound_paths = .["/usr/include/GLES2/", "/usr/include/KHR/"],
        headers = .["@sdk/usr/include/GLES2/gl2.h", "@sdk/usr/include/GLES2/gl2ext.h"],
        library = "libgles2",
        preamble = "libgles2 :: #library,system \"GLESv2\"; @native(external)",
    },
    .{
        name = "macOS",
        host_sdk = true,
        // Types of the kernel and security headers that the CoreFoundation functions take.
        system_types = .["_malloc_zone_t", "cpu_type_t", "acl_t", "_acl"],
        c_enums = true,
        // CoreFoundation and FSEvents, Security's trust evaluation (`Extensions/Tls`), the Pasteboard Manager (the
        // clipboard) and the OpenGL context calls of CGL.
        bound_paths = .["CoreFoundation.framework", "MacTypes.h", "Security.framework/Headers", "HIServices.framework/Headers/Pasteboard.h", "OpenGL.framework/Headers/CGL"],
        headers = .["@sdk/System/Library/Frameworks/CoreFoundation.framework/Headers/CoreFoundation.h", "@sdk/System/Library/Frameworks/CoreServices.framework/Frameworks/FSEvents.framework/Headers/FSEvents.h", "@sdk/System/Library/Frameworks/Security.framework/Headers/SecCertificate.h", "@sdk/System/Library/Frameworks/Security.framework/Headers/SecPolicy.h", "@sdk/System/Library/Frameworks/Security.framework/Headers/SecTrust.h", "@sdk/System/Library/Frameworks/ApplicationServices.framework/Frameworks/HIServices.framework/Headers/Pasteboard.h", "@sdk/System/Library/Frameworks/OpenGL.framework/Headers/CGLCurrent.h"],
        library = "CoreServices",
        prefix_libraries = .[.["Sec", "security"], .["Pasteboard", "application_services"], .["CGL", "opengl"]],
        preamble = "#import \"POSIX\";\n#import \"Math\";\n#import \"Objective_C\";\nBlock :: *Objective_C_Block_Basic;\nCoreServices :: #library,system \"CoreServices\"; @native(external)\ncorefoundation :: #library,system \"corefoundation\"; @native(external)\nsecurity :: #library,system \"Security\"; @native(external)\napplication_services :: #library,system \"ApplicationServices\"; @native(external)\nopengl :: #library,system \"OpenGL\"; @native(external)",
    },
    .{
        name = "Metal",
        host_sdk = true,
        objective_c = true,
        typed_enums = true,
        bound_paths = .["Metal.framework", "QuartzCore.framework/Headers/CAMetalLayer.h"],
        headers = .["@sdk/System/Library/Frameworks/Metal.framework/Headers/Metal.h", "@sdk/System/Library/Frameworks/QuartzCore.framework/Headers/CAMetalLayer.h"],
        library = "Metal",
        preamble = "#import \"Objective_C\";\nBlock :: *Objective_C_Block_Basic;\nCFTimeInterval :: float64;\nCGColorSpace :: struct {};\nCGColorSpaceRef :: *CGColorSpace;\nIOSurface :: struct {};\nIOSurfaceRef :: *IOSurface;\nkern_return_t :: s32;\ntask_id_token_t :: u32;\nCAEDRMetadata :: struct { using #as super: NSObject; }\nMetal :: #library,system \"Metal\"; @native(external)",
    },
    // The Objective-C runtime (`objc_msgSend` and the calls that look up and register classes and selectors), read for
    // each CPU: `objc_msgSend_stret` exists only on x64.
    .{
        name = "ObjC_Runtime",
        host_sdk = true,
        pointer_difference = true,
        defines = .["__OBJC2__=1"],
        // `BOOL` is a byte on both CPUs, as the Objective_C module has always spelled it. Blocks and malloc zones are
        // not part of what the standard library calls.
        typedef_overrides = .[.["BOOL", "s8"]],
        omit = .["objc_zone_t", "objc_enumerateClasses"],
        bound_paths = .["/usr/include/objc/"],
        headers = .["@sdk/usr/include/objc/objc.h", "@sdk/usr/include/objc/runtime.h", "@sdk/usr/include/objc/message.h"],
        library = "objc",
        preamble = "objc :: #library,system \"objc\"; @native(external)",
    },
    // The C symbols of AppKit and Foundation that `Objective_C/AppKit` names: it loads the file into its own scope, where
    // the classes the symbols are typed with are the ones it defines. It imports the declarations the library's own code
    // shares (`internal/bindings/objc-api`), not `Objective_C`, which a project's module of that name replaces.
    .{
        name = "Cocoa",
        host_sdk = true,
        objective_c = true,
        only = .["NSApp", "NSApplicationLoad", "NSApplicationMain", "NSPasteboardType", "NSPasteboardTypeFileURL", "NSDefaultRunLoopMode", "CGWindowLevelForKey"],
        bound_paths = .["AppKit.framework/Headers/NSApplication.h", "AppKit.framework/Headers/NSPasteboard.h", "Foundation.framework/Headers/NSRunLoop.h", "CoreGraphics.framework/Headers/CGWindowLevel.h"],
        headers = .["@sdk/System/Library/Frameworks/AppKit.framework/Headers/NSApplication.h", "@sdk/System/Library/Frameworks/AppKit.framework/Headers/NSPasteboard.h", "@sdk/System/Library/Frameworks/Foundation.framework/Headers/NSRunLoop.h", "@sdk/System/Library/Frameworks/CoreGraphics.framework/Headers/CGWindowLevel.h"],
        library = "AppKit",
        prefix_libraries = .[.["CG", "CoreGraphics"]],
        preamble = "#import \"internal/bindings/objc-api\";\nAppKit :: #library,system \"AppKit\"; @native(external)\nCoreGraphics :: #library,system \"CoreGraphics\"; @native(external)\nFoundation :: #library,system \"Foundation\"; @native(external)",
    },
    // The Foundation functions `Objective_C` names, loaded into its own scope.
    .{
        name = "Foundation_Symbols",
        host_sdk = true,
        objective_c = true,
        only = .["NSFullUserName", "NSHomeDirectory", "NSHomeDirectoryForUser", "NSUserName"],
        bound_paths = .["Foundation.framework/Headers/NSPathUtilities.h"],
        headers = .["@sdk/System/Library/Frameworks/Foundation.framework/Headers/NSPathUtilities.h"],
        library = "Foundation",
        preamble = "Foundation :: #library,system \"Foundation\"; @native(external)",
    },
    // `UIApplicationMain`, which `Extensions/iOS_App` hands the main thread to, read from the iPhoneOS SDK and loaded into
    // that module's scope.
    .{
        name = "IOS_Symbols",
        host_sdk = true,
        objective_c = true,
        only = .["UIApplicationMain"],
        bound_paths = .["UIKit.framework/Headers/UIApplication.h"],
        headers = .["@sdk/System/Library/Frameworks/UIKit.framework/Headers/UIApplication.h"],
        library = "UIKit",
        preamble = "#import \"Objective_C\";\nUIKit :: #library,system \"UIKit\"; @native(external)",
    },
    // The unified log's `os_log_create` and `_os_log_impl`, which `internal/runtime/os-log` writes through, read from the
    // iPhoneOS SDK.
    .{
        name = "Os_Log",
        host_sdk = true,
        only = .["os_log_create", "_os_log_impl", "os_log_t", "os_log_s", "os_log_type_t"],
        bound_paths = .["/usr/include/os/log.h"],
        headers = .["@sdk/usr/include/os/log.h"],
        library = "libsystem",
        preamble = "libsystem :: #library,system \"System\"; @native(external)",
    },
    .{
        name = "nvidia_aftermath",
        folder = "nsight_aftermath/include",
        headers = .["GFSDK_Aftermath_Defines.h", "GFSDK_Aftermath.h", "GFSDK_Aftermath_GpuCrashDump.h", "GFSDK_Aftermath_GpuCrashDumpDecoding.h", "GFSDK_Aftermath_GpuCrashDumpEditing.h"],
        // The header declares the Direct3D and Vulkan entry points only when those headers were read first.
        system_includes = .["mingw_w64/mingw-w64-headers/include", "vulkan_headers/include"],
        forced_includes = .["vulkan/vulkan.h"],
        windows_forced_includes = .["d3d11.h", "d3d12.h"],
        library = "nvidia_aftermath",
        preamble = "#import \"Vulkan\";\n#if OS == .WINDOWS {\n    #import \"Windows\";\n    #import \"d3d11\";\n    #import \"d3d12\";\n}\n#if CPU == .ARM64 {\n    nvidia_aftermath :: #library,system \"GFSDK_Aftermath_Lib.arm64\"; @native(external)\n} else {\n    nvidia_aftermath :: #library,system \"GFSDK_Aftermath_Lib.x64\"; @native(external)\n}",
    },
    .{
        name = "GL",
        headers = .["@libglvnd/include/GL/gl.h"],
        bound_paths = .["glext.h", "khrplatform.h"],
        defines = .["GL_GLEXT_PROTOTYPES"],
        system_includes = .["libglvnd/include", "opengl_registry/api", "egl_registry/api"],
        typedef_overrides = .[.["GLboolean", "bool"]],
        // GLsizei is `int` in C, and programs written when it was `u32` pass `u32` counts and pointers.
        typedef_from = .[.{ "GLsizei", .["s32", "u32"] }],
        library = "gl_lib",
        preamble = "#if OS == .WINDOWS {\n    #import \"Windows\";\n}\n#if OS == .LINUX {\n    #import \"X11\";\n}\n#if OS == .MACOS {\n    #import \"Objective_C\";\n    #import \"macOS\";\n}\n#if OS == .WINDOWS {\n    gl_lib :: #library,system \"opengl32\"; @native(external)\n} else #if OS == .MACOS {\n    gl_lib :: #library,system \"OpenGL\"; @native(external)\n} else {\n    gl_lib :: #library,system \"GL\"; @native(external)\n}",
    },
    // The WGL extension procedures of wglext.h, which `GL` moves into its procedure struct.
    .{
        name = "GL_WGL",
        headers = .["@opengl_registry/api/GL/wglext.h"],
        windows_forced_includes = .["windows.h", "GL/gl.h"],
        defines = .["WGL_WGLEXT_PROTOTYPES"],
        system_includes = .["mingw_w64/mingw-w64-headers/include", "opengl_registry/api", "egl_registry/api"],
        library = "gl_lib",
    },
    // The GLX extension procedures of glxext.h, which `GL` moves into its procedure struct.
    .{
        name = "GL_GLX",
        headers = .["@libglvnd/include/GL/glx.h"],
        bound_paths = .["glxext.h"],
        defines = .["GLX_GLXEXT_PROTOTYPES"],
        system_includes = .["opengl_registry/api", "libglvnd/include", "x11/include", "xorgproto/include", "egl_registry/api"],
        library = "gl_lib",
    },
    .{
        name = "Windows",
        groups = WINDOWS_PARTS,
        remainder = "types",
        typed_enums = true,
        // The counter functions take a pointer to the 64-bit integer, which is what public code passes.
        pointer_parameter_types = .[.["QueryPerformanceFrequency", "lpFrequency", "s64"], .["QueryPerformanceCounter", "lpPerformanceCount", "s64"]],
        enum_prefixes = .[.["_JOBOBJECTINFOCLASS", "JobObject"]],
        omit = .["IUnknown", "IUnknownVtbl"],
        omit_bitfield_helpers = true,
        folder = "mingw_w64/mingw-w64-headers/include",
        headers = .["windows.h", "dbghelp.h", "shlwapi.h", "dwmapi.h", "setupapi.h", "commdlg.h", "shellapi.h", "mmsystem.h", "winioctl.h", "hidsdi.h", "dbt.h", "xinput.h", "shlobj.h", "shellscalingapi.h", "psapi.h", "tlhelp32.h", "imm.h", "timeapi.h", "hidpi.h", "winsvc.h", "bcrypt.h", "wincrypt.h", "userenv.h", "sddl.h", "objbase.h", "oleauto.h"],
        system_includes = .["mingw_w64/mingw-w64-headers/include"],
        bind_referenced_types = true,
        bound_paths = .["/winuser.h", "/wingdi.h", "/winbase.h", "/winnt.h", "/minwinbase.h", "/minwindef.h", "/windef.h", "/basetsd.h", "/winerror.h", "/winnls.h", "/winreg.h", "/winsvc.h", "/wincon.h", "/wincontypes.h", "/consoleapi.h", "/consoleapi2.h", "/consoleapi3.h", "/winver.h", "/processthreadsapi.h", "/fileapi.h", "/synchapi.h", "/memoryapi.h", "/libloaderapi.h", "/handleapi.h", "/errhandlingapi.h", "/sysinfoapi.h", "/timezoneapi.h", "/profileapi.h", "/ioapiset.h", "/namedpipeapi.h", "/heapapi.h", "/consoleapi.h", "/processenv.h", "/jobapi.h", "/securitybaseapi.h", "/wow64apiset.h", "/threadpoolapiset.h", "/debugapi.h", "/realtimeapiset.h", "/stringapiset.h", "/shellapi.h", "/shlobj.h", "/shtypes.h", "/shellscalingapi.h", "/dwmapi.h", "/xinput.h", "/mmsystem.h", "/mmeapi.h", "/timeapi.h", "/playsoundapi.h", "/dbghelp.h", "/shlwapi.h", "/setupapi.h", "/commdlg.h", "/winioctl.h", "/_dbg_common.h", "/_dbg_LOAD_IMAGE.h", "/hidsdi.h", "/hidpi.h", "/hidusage.h", "/dbt.h", "/imm.h", "/psapi.h", "/tlhelp32.h", "/bcrypt.h", "/wincrypt.h", "/userenv.h", "/sddl.h", "/combaseapi.h", "/objbase.h", "/oleauto.h"],
        libraries_file = ".work/bindings/windows-libraries.txt",
        optional_arguments_file = ".work/bindings/windows-optional-arguments.txt",
        parameter_names_file = ".work/bindings/windows-parameter-names.txt",
        member_overlays_file = ".work/bindings/windows-members.txt",
        metadata_types_file = ".work/bindings/windows-metadata-types.txt",
        library = "kernel32",
        preamble = "#import \"Math\";\n// MinGW's variadic argument list.\nva_list :: *u8;\nCrt :: #library,system \"ucrt\"; @native(external)",
    },
    // The audio output of Sound_Player and Extensions/Audio, our own C library (stdlib/internal/audio/native).
    .{
        name = "Audio_Output",
        headers = .["jai_audio_output/output.h"],
        library = "native",
        preamble = "native :: #library \"jai_audio_output\";\n#if OS == .MACOS {\n    link_audiotoolbox :: #library,system,link_always \"AudioToolbox\"; @native(external)\n    link_coreaudio :: #library,system,link_always \"CoreAudio\"; @native(external)\n    link_corefoundation :: #library,system,link_always \"CoreFoundation\"; @native(external)\n    link_appkit :: #library,system,link_always \"AppKit\"; @native(external)\n    link_coregraphics :: #library,system,link_always \"CoreGraphics\"; @native(external)\n}\n#if OS == .WINDOWS {\n    link_ole32 :: #library,system,link_always \"ole32\"; @native(external)\n    link_winmm :: #library,system,link_always \"winmm\"; @native(external)\n    link_user32 :: #library,system,link_always \"user32\"; @native(external)\n}\n#if OS == .LINUX {\n    link_asound :: #library,system,link_always \"asound\"; @native(external)\n}",
    },
    // The FSEvents watcher of File_Watcher on macOS, our own C library (stdlib/internal/watching/native).
    .{
        name = "Portable_Watch",
        headers = .["portable_watch/watch.h"],
        library = "backend",
        preamble = "backend :: #library \"native/portable_watch\"; @native(embedded)",
    },
    // The context a native callback borrows from its caller, our own C library (stdlib/internal/bindings/callback-context).
    .{
        name = "Callback_Context",
        headers = .["binding_callback_context/bridge.h"],
        library = "bridge",
        preamble = "bridge :: #library,system \"binding_callback_context\";",
    },
    // The Debug helper library (stdlib/Debug/debug-native), which `Debug` calls.
    .{
        name = "Debug_Native",
        headers = .["developer_debug/debug.h"],
        record_aliases = .[.["developer_debug_string", "string"]],
        library = "native",
        preamble = "native :: #library \"../../../Debug/debug-native/developer_tools_debug\"; @native(developer)",
    },
    // The signature reader of `Check` (stdlib/Check/check-native).
    .{
        name = "Check_Native",
        headers = .["developer_check/check.h"],
        // The records have a 64-bit host's layout, which `Check` asserts where pointers are that wide.
        no_layout_checks = true,
        library = "binding_native",
        preamble = "binding_native :: #library \"../../../Check/check-native/developer_tools_check\"; @native(developer)",
    },
    // The X11 clipboard library of `Clipboard` (stdlib/internal/clipboard/native). `unsigned long` and `size_t` are as
    // wide as a pointer, which the preamble says for each CPU.
    .{
        name = "Clipboard_X11",
        headers = .["portable_clipboard/clipboard.h"],
        library = "backend",
        omit = .["portable_clipboard_window", "portable_clipboard_size"],
        preamble = "#import \"X11\";\nportable_clipboard_window :: Window;\n#if size_of(*void) == 4 {\n    portable_clipboard_size :: u32;\n} else {\n    portable_clipboard_size :: u64;\n}\nbackend :: #library,system \"portable_clipboard\";",
    },
    // The POSIX crash runtime (stdlib/internal/runtime/crash-native), which `jaic` carries.
    .{
        name = "Crash_Posix",
        headers = .["crash_native/crash.h"],
        library = "native_runtime",
        preamble = "native_runtime :: #library \"../../runtime/crash-native/portable_crash\"; @native(embedded)",
    },
    // The Windows crash provider (stdlib/internal/runtime/crash-native).
    .{
        name = "Crash_Windows",
        headers = .["crash_native/crash-windows.h"],
        library = "native_runtime",
        preamble = "native_runtime :: #library \"../../runtime/crash-native/platform_io_windows_crash\"; @native(runtime,windows)",
    },
    // The C runtime calls that code on Windows makes without loading the Windows declarations.
    .{
        name = "C_Runtime_Windows",
        folder = "mingw_w64/mingw-w64-headers/crt",
        headers = .["stdio.h", "stdlib.h", "string.h", "io.h", "process.h"],
        // `mingw` holds the `_mingw.h` of the pinned headers, which `generate.py` writes from their template.
        system_includes = .["mingw", "mingw_w64/mingw-w64-headers/crt", "mingw_w64/mingw-w64-headers/include"],
        only = .["FILE", "_iobuf", "size_t", "uintptr_t", "_beginthreadex_proc_type", "printf", "fflush", "_write", "memcpy", "strlen", "system", "getenv", "_wgetenv", "_beginthreadex", "_endthreadex"],
        library = "libc",
        prefix_libraries = .[.["getenv", "ucrt"], .["_wgetenv", "ucrt"], .["_beginthreadex", "ucrt"], .["_endthreadex", "ucrt"]],
        preamble = "libc :: #library,system \"c\"; @native(external)\nucrt :: #library,system \"ucrt\"; @native(external)",
    },
    .{
        name = "Winsock",
        folder = "mingw_w64/mingw-w64-headers/include",
        headers = .["winsock2.h", "ws2tcpip.h", "mswsock.h"],
        system_includes = .["mingw", "mingw_w64/mingw-w64-headers/crt", "mingw_w64/mingw-w64-headers/include"],
        defines = .["_WIN32_WINNT=0x0A00", "WIN32_LEAN_AND_MEAN"],
        // The flags, type and protocol of the address records and of the socket calls hold the values of the enums the
        // headers' macros give, as on the other systems.
        member_types = .[
            .["addrinfo*", "ai_flags", "AI"], .["addrinfo*", "ai_socktype", "SOCK"], .["addrinfo*", "ai_protocol", "IPPROTO"],
        ],
        parameter_types = SOCKET_PARAMETERS_WINDOWS,
        result_types = .[.["WSAGetLastError", "OS_Error_Code"]],
        infer_macro_enums = .["/winsock2.h", "/ws2def.h", "/ws2tcpip.h", "/psdk_inc/_socket_types.h", "/psdk_inc/_ip_types.h"],
        bit_enums_are_flags = true,
        // Written in the module's `types.jai`, with the members the headers lack.
        omit = .[
            "AI", "IPPROTO", "MSG", "SOCKET_PRIORITY_HINT", "INET_PORT_RESERVATION_INSTANCE", "SCOPE_ID", "_SCOPE_ID",
            "SCOPE_LEVEL", "_SCOPE_LEVEL", "WSAEcomparator", "_WSAEcomparator",
        ],
        bound_paths = .["/winsock2.h", "/ws2tcpip.h", "/mswsock.h", "/ws2def.h", "/ws2ipdef.h", "/inaddr.h", "/in6addr.h", "/psdk_inc/_socket_types.h", "/psdk_inc/_fd_types.h", "/psdk_inc/_ip_types.h", "/psdk_inc/_wsadata.h", "/psdk_inc/_ws1_undef.h", "/psdk_inc/_ip_mreq1.h", "/psdk_inc/_wsa_errnos.h", "/_timeval.h", "/psdk_inc/_xmitfile.h", "/nsemail.h", "/qos.h", "/mstcpip.h"],
        library = "ws2_32",
        preamble = "#import \"internal/bindings/windows-api/types\";\nws2_32 :: #library,system \"ws2_32\"; @native(external)",
    },
    // Bindings_Generator's own helper library (stdlib/internal/developer-tools).
    .{
        name = "Generator_Platform",
        headers = .["developer_tools/generator-platform.h"],
        library = "gp_native",
        preamble = "gp_native :: #library \"../../developer-tools/generator_platform\"; @native(packaged)",
    },
    .{
        name = "ImGui",
        cplusplus = true,
        paired_enums = true,
        flatten = .["ImGui"],
        strip_prefix = .["ImGui"],
        folder = "imgui",
        includes = .["imgui"],
        headers = .["imgui.h"],
        library = "imgui",
        // ImGui's vectors have Math's layout, and programs pass Math's vectors to it.
        record_aliases = .[.["ImVec2", "Vector2"], .["ImVec4", "Vector4"]],
        printf_wrappers = true,
        // `AddText(position, color, "text")`, where the header takes `text_begin` and `text_end`.
        string_pair_overloads = true,
        preamble = "#import \"Math\";\n#if OS == .MACOS {\n    link_cpp :: #library,system,link_always \"c++\"; @native(external)\n} else #if OS == .LINUX {\n    link_stdcxx :: #library,system,link_always \"stdc++\"; @native(external)\n}\nimgui :: #library,system \"imgui\";",
    },
    .{
        name = "Vulkan",
        folder = "vulkan_headers/include",
        includes = .["vulkan_headers/include"],
        headers = .["vulkan/vulkan.h"],
        windows_defines = .["VK_USE_PLATFORM_WIN32_KHR"],
        // `Vulkan(VK_NO_PROTOTYPES)` leaves the procedures out, as defining that macro does in C.
        groups = .[.{ name = "prototypes", functions = true }],
        library = "vulkan",
        preamble = "#if OS == .WINDOWS {\n    #import \"Windows\";\n}\nvulkan :: #library,system \"vulkan\"; @native(external)",
    },
    .{
        name = "SDL3",
        enum_constants = true,
        folder = "sdl3/include",
        // The macros are bound through the wrappers of `tools/native_libs/sdl3/macros.c`, which SDL's library is built with.
        headers = .["SDL3/SDL.h", "SDL3/SDL_main.h", "SDL3/SDL_vulkan.h", "@repo/tools/native_libs/sdl3/macros.c"],
        includes = .["sdl3/include"],
        defines = .["SDL_MAIN_HANDLED=1", "SDL_DISABLE_OLD_NAMES=1", "SDL_DISABLE_ALLOCA=1", "SDL_DISABLE_ANALYZE_MACROS=1"],
        // The library is built with MSVC on Windows, which has no `__builtin_*` helpers; the headers are read as MinGW's.
        windows_defines = .["SDL_HAS_BUILTIN(x)=0"],
        // The application's own entry point, which SDL calls; the library does not export it.
        omit_functions = .["SDL_main"],
        wrapper_prefix = "JAI_SDL3_",
        wrapper_specifiers = "SDL_DECLSPEC",
        wrapper_convention = "SDLCALL",
        library = "SDL3",
        preamble = "SDL3 :: #library,system \"SDL3\";",
    },
    .{
        name = "WebGPU",
        folder = "webgpu_headers",
        headers = .["webgpu.h"],
        member_defaults = true,
        // The host calls these two in the browser, where `wasm.jai` defines them: native programs load their own file.
        groups = .[.{ name = "native", names = .["wgpuInstanceProcessEvents", "wgpuInstanceWaitAny"] }],
        // `WGPUX_Force32` only makes the C enum 32 bits wide.
        strip_enum_values_with_suffix = "_Force32",
        typedef_enums_from_constants = true,
        library = "libwgpu",
    },
    .{
        name = "Raylib",
        c_enums = true,
        folder = "raylib/src",
        headers = .["raylib.h", "rlgl.h"],
        library = "libraylib",
        preamble = "libraylib :: #library,system \"raylib\";",
    },
    // The allocator `Extensions/Allocators` binds, read from the release it is built with.
    .{
        name = "mimalloc",
        folder = "mimalloc/include",
        headers = .["mimalloc.h"],
        library = "libmimalloc",
        preamble = "libmimalloc :: #library,system \"mimalloc\";",
    },
    // The allocator `Extensions/Allocators` binds beside mimalloc, renamed so that it links with `rpmalloc`'s 1.4.
    .{
        name = "rpmalloc2",
        folder = "rpmalloc2/rpmalloc",
        headers = .["rpmalloc.h"],
        system_includes = .["repo/stdlib/internal/bindings/rpmalloc2"],
        forced_includes = .["symbols.h"],
        defines = .["RPMALLOC_FIRST_CLASS_HEAPS=1"],
        // The configuration record differs by system, and nothing configures the library.
        omit = .["rp2_rpmalloc_initialize_config", "rp2_rpmalloc_config", "rpmalloc_config_t"],
        library = "librpmalloc2",
        preamble = "librpmalloc2 :: #library,system \"rpmalloc2\";\n#if OS == .WINDOWS {\n    link_advapi32 :: #library,system,link_always \"advapi32\"; @native(external)\n}",
    },
    .{
        name = "Curl",
        enum_prefixes = .[.["CURLcode", "CURLE_"]],
        folder = "curl/include",
        headers = .["curl/curl.h"],
        includes = .["curl/include"],
        library = "libcurl",
        // On Linux the system types the declarations name (`fd_set`, `socklen_t`, `sockaddr`, `time_t`) are the ones of the CPU's headers.
        linux_bind_referenced_types = true,
        linux_preamble = "#import \"Math\";\nlibcurl :: #library,system \"curl\";",
        preamble = "#import \"Math\";\n#if OS == .WINDOWS {\n    #import \"Windows\";\n    time_t :: s64;\n    socklen_t :: s32;\n    FILE :: struct {}\n    SOCKET :: u64;\n    fd_set :: struct {\n        fd_count: u32;\n        fd_array: [64] u64;\n    }\n} else {\n    #import \"POSIX\";\n    socklen_t :: u32;\n    fd_set :: struct {\n        #if OS == .MACOS || OS == .IOS { fds_bits: [32] s32; } else { fds_bits: [16] s64; }\n    }\n}\nsockaddr :: struct {\n    #if OS == .MACOS || OS == .IOS {\n        sa_len: u8;\n        sa_family: u8;\n    } else {\n        sa_family: u16;\n    }\n    sa_data: [14] u8;\n}\nlibcurl :: #library,system \"curl\";",
    },
];

// Takes `--group=NAME`, the first argument after the program's name, off `args` and returns the name; the group of
// declarations to write, or empty for the module's own file.
take_group :: (args: *[] string) -> string {
    if args.count < 2 || !begins_with(args.*[1], "--group=") return "";

    group := slice(args.*[1], "--group=".count, args.*[1].count - "--group=".count);
    rest: [..] string;

    array_add(*rest, args.*[0]);
    for 2..args.count - 1 array_add(*rest, args.*[it]);

    args.* = rest;

    return group;
}

// Takes `--wrappers=FILE`, the first argument after the program's name, off `args` and returns FILE: where the C
// source of the module's wrappers is written, or empty for none.
take_wrappers :: (args: *[] string) -> string {
    if args.count < 2 || !begins_with(args.*[1], "--wrappers=") return "";

    file := slice(args.*[1], "--wrappers=".count, args.*[1].count - "--wrappers=".count);
    rest: [..] string;

    array_add(*rest, args.*[0]);
    for 2..args.count - 1 array_add(*rest, args.*[it]);

    args.* = rest;

    return file;
}

// The C text that precedes a module's wrappers: its defines and the headers it includes.
wrapper_source_head :: (module: *Module) -> string {
    builder: String_Builder;

    for module.defines {
        _, name, value := split_from_left(it, #char "=");
        print_to_builder(*builder, "#define % %\n", name, ifx value.count then value else "1");
    }

    for module.headers if !begins_with(it, "@") print_to_builder(*builder, "#include <%>\n", it);

    return builder_to_string(*builder);
}

// Stops unless `module` has a group named `group`, which may be empty.
require_group :: (module: *Module, group: string) {
    if !group return;

    for module.groups if it.name == group return;
    if group == module.remainder return;

    print("% has no group %\n", module.name, group);
    exit(2);
}

// The generator options a module's settings ask for, and the clang arguments after `--`.
apply_module_options :: (options: *B.Generate_Bindings_Options, module: *Module, clang_arguments: [] string) {
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    // The libraries are not loaded: every function binds to the module's own library constant.
    options.strip_flags = .FUNCTIONS_WITH_VALIST;
    // A COM header's inline functions, among them the `__mingw_uuidof` specialization of each interface, have no symbol
    // in the library.
    if module.com_interfaces options.strip_flags |= .INLINED_FUNCTIONS;

    options.generate_bitfield_helpers = !module.omit_bitfield_helpers;
    options.generate_printf_wrappers = module.printf_wrappers;
    options.generate_library_declarations = false;
    if module.no_layout_checks options.generate_compile_time_struct_checks = false;

    // Constants such as `VK_API_VERSION_1_0` are written through function-like macros and are bound by value.
    options.bind_function_like_macro_uses = true;

    for module.headers array_add(*options.source_files, pinned_path(header_in_pin(module, it)));
    for module.system_types array_add(*options.system_types_to_include, it);

    if module.bind_referenced_types || (BINDINGS_OS == Operating_System_Tag.LINUX && module.linux_bind_referenced_types) options.bind_referenced_system_types = true;

    if module.function_macros {
        options.bind_function_like_macros = true;
        for module.function_macro_types array_add(*options.function_like_macro_types, .{ name = it.name, parameters = it.parameters, result = it.result });
        for module.function_macro_parameter_types array_add(*options.function_like_macro_parameter_types, it);
    }

    if module.c_enums {
        options.c_enum_emulation = true;
        options.c_enum_integers = true;
        options.strip_enum_prefixes = false;
        options.auto_detect_enum_prefixes = false;
    }

    if module.string_pair_overloads options.string_pair_overloads = true;
    if module.enum_constants options.enum_values_as_constants = true;
    for module.typed_enum_constants array_add(*options.typed_enum_constants, it);

    // Integer types that the headers give named values are written as enums, in every module.
    options.infer_integer_enums = true;

    if module.typed_enums {
        options.c_enum_emulation = true;
        options.strip_enum_prefixes = false;
        options.auto_detect_enum_prefixes = false;
    }

    for module.bound_paths array_add(*options.path_fragments_to_treat_as_non_system_paths, it);
    for module.infer_macro_enums array_add(*options.infer_macro_enums, it);
    for module.typedef_enums_from_macros array_add(*options.typedef_enums_from_macros, it);

    options.bit_enums_are_flags = module.bit_enums_are_flags;
    for module.enum_prefixes array_add(*options.strip_enum_value_prefixes, it);
    for module.unwrap array_add(*options.typedef_prefixes_to_unwrap, it);
    for module.includes array_add(*options.include_paths, pinned_path(it));
    for module.forced_includes array_add(*options.extra_clang_arguments, "-include", it);

    if BINDINGS_OS == Operating_System_Tag.WINDOWS {
        for module.windows_forced_includes array_add(*options.extra_clang_arguments, "-include", it);
    }

    options.member_defaults_from_initializer_macros = module.member_defaults;
    options.strip_enum_values_with_suffix = module.strip_enum_values_with_suffix;
    options.typedef_enums_from_constants = module.typedef_enums_from_constants;
    options.static_wrapper_prefix = module.wrapper_prefix;
    options.static_wrapper_specifiers = module.wrapper_specifiers;
    options.static_wrapper_convention = module.wrapper_convention;

    for module.system_includes array_add(*options.extra_clang_arguments, tprint("-isystem%", pinned_path(it)));
    for module.defines array_add(*options.extra_clang_arguments, tprint("-D%", it));

    if BINDINGS_OS == Operating_System_Tag.WINDOWS {
        for module.windows_headers array_add(*options.source_files, pinned_path(ifx module.folder then tprint("%/%", module.folder, it) else it));
        for module.windows_defines array_add(*options.extra_clang_arguments, tprint("-D%", it));
    }

    if module.host_sdk array_add(*options.extra_clang_arguments, "-isysroot", pinned_path("sdk/"));

    if module.cplusplus {
        array_add(*options.extra_clang_arguments, "-x", "c++");
    }

    if module.objective_c {
        array_add(*options.extra_clang_arguments, "-x", "objective-c", "-fobjc-arc");
    }

    for module.flatten array_add(*options.flatten_namespaces, it);
    for module.strip_prefix array_add(*options.strip_prefixes, it);

    array_add(*options.extra_clang_arguments, ..clang_arguments);
}

// The libraries file lists each function with its library and the library's system name.
read_libraries_file :: (state: *Visit_State, library_lines: *String_Builder, file: string) {
    text, found := read_entire_file(file);
    if !found {
        print("cannot read %\n", file);
        exit(1);
    }

    for line: split(text, "\n") {
        parts := split(line, " ");
        if parts.count != 3 continue;

        table_set(*state.function_libraries, copy_string(parts[0]), copy_string(parts[1]));

        known := false;
        for other: state.others if other.identifier == parts[1] known = true;
        if known continue;

        other: B.Library_Info;
        other.identifier = copy_string(parts[1]);
        other.is_system_library = true;
        array_add(*state.others, other);
        print_to_builder(library_lines, "% :: #library,system \"%\"; @native(external)\n", parts[1], parts[2]);
    }
}

// The optional-arguments file lists the parameters that may be left out of a call.
read_optional_arguments_file :: (state: *Visit_State, options: *B.Generate_Bindings_Options, file: string) {
    text, found := read_entire_file(file);
    if !found {
        print("cannot read %\n", file);
        exit(1);
    }

    for line: split(text, "\n") {
        parts := split(line, " ");
        if parts.count < 2 continue;

        table_set(*state.optional_arguments, copy_string(parts[0]), parts);
    }

    options.optional_argument = is_optional_argument;
    options.optional_argument_data = state;
}

main :: () {
    args := get_command_line_arguments();

    // `generate --groups MODULE` lists the names of the module's groups; `generate --group=NAME MODULE ...` writes the
    // declarations of one group, and without the option the module's own file.
    if args.count == 3 && args[1] == "--groups" {
        for *MODULES if it.name == args[2] {
            for group: it.groups print("%\n", group.name);
            if it.remainder && !array_find_group(it.groups, it.remainder) print("%\n", it.remainder);
        }

        return;
    }

    group := take_group(*args);
    wrappers := take_wrappers(*args);

    if args.count < 4 {
        print("usage: generate [--group=NAME] MODULE OUTPUT HEADER PIN=FOLDER... [-- CLANG_ARGUMENT...]\n");
        print("       generate --groups MODULE\n");
        exit(2);
    }

    module: *Module;
    for *MODULES if it.name == args[1] module = it;

    if !module {
        print("unknown module %\n", args[1]);
        exit(2);
    }

    clang_arguments: [] string;

    for index: 4..args.count - 1 {
        if args[index] == "--" {
            clang_arguments = array_view(args, index + 1);
            break;
        }

        found, pin, folder := split_from_left(args[index], #char "=");
        if !found {
            print("expected PIN=FOLDER, got %\n", args[index]);
            exit(2);
        }

        array_add(*pins, .[pin, folder]);
    }

    header, read_ok := read_entire_file(args[3]);
    if !read_ok exit(1);

    options: B.Generate_Bindings_Options;

    apply_module_options(*options, module, clang_arguments);

    library_lines: String_Builder;
    library: B.Library_Info;
    library.identifier = module.library;
    library.is_system_library = true;
    state := Visit_State.{ module = module, library = *library, group = group };

    require_group(module, group);

    if module.libraries_file read_libraries_file(*state, *library_lines, module.libraries_file);
    if module.optional_arguments_file read_optional_arguments_file(*state, *options, module.optional_arguments_file);

    if module.parameter_names_file read_parameter_names(*state, module.parameter_names_file);
    if module.member_overlays_file read_member_overlays(*options, module.member_overlays_file);

    if module.metadata_types_file read_metadata_types(*state, module.metadata_types_file);

    for module.prefix_libraries {
        other: B.Library_Info;
        other.identifier = it[1];
        other.is_system_library = true;
        array_add(*state.others, other);
    }

    if module.wrapper_prefix {
        for module.headers if begins_with(it, "@") && ends_with(it, ".c") state.wrapped = wrapped_names(module, pinned_path(slice(it, 1, it.count - 1)));
    }

    options.visitor_with_data = visit;
    options.visitor_data = *state;

    header_builder: String_Builder;

    append(*header_builder, header);
    append(*header_builder, "\n#scope_file\n\n");

    if BINDINGS_OS == Operating_System_Tag.LINUX && module.linux_preamble.count append(*header_builder, module.linux_preamble);
    else {
        if module.pointer_difference append(*header_builder, "#if size_of(*void) == 4 {\n    ptrdiff_t :: s32;\n} else {\n    ptrdiff_t :: s64;\n}\n");
        append(*header_builder, module.preamble);
    }

    append(*header_builder, "\n");
    append(*header_builder, builder_to_string(*library_lines));
    append(*header_builder, "\n\n#scope_export\n\n");
    if module.exported append(*header_builder, module.exported);
    if module.exported append(*header_builder, "\n\n");
    for module.record_aliases if it[0] != it[1] print_to_builder(*header_builder, "% :: %;\n", it[0], it[1]);
    if module.record_aliases.count append(*header_builder, "\n");

    options.header = builder_to_string(*header_builder);

    builder, ok := B.generate_bindings(options);
    if !ok || builder.failed exit(1);

    if wrappers {
        if !module.wrapper_prefix {
            print("% has no wrapper_prefix\n", module.name);
            exit(2);
        }

        options.header = wrapper_source_head(module);
        if !B.generate_static_wrappers(options, wrappers) exit(1);
    }

    // The declarations may end in a file-scope section.
    // The enums of the module's metadata that the declarations of this run use. A module in groups has them in the
    // file of each group that uses them, which `generate.py` moves to a part of their own when several do.
    if state.metadata_enums.count append(*builder, "\n#scope_export\n");
    for state.metadata_enums if it.used append_metadata_enum(*builder, it);

    if !write_entire_file(args[2], *builder) exit(1);
}

#scope_file

pins: [..][2] string;

// `path` with its pin's name replaced by the folder the pin was fetched into.
pinned_path :: (path: string) -> string {
    _, pin, rest := split_from_left(path, #char "/");
    for pins if it[0] == pin return tprint("%/%", it[1], rest);

    print("% names no pin given on the command line\n", path);
    exit(2);

    return "";
}

// The header `name` as a path that starts with its pin: relative to the module's folder, or a pin's own
// path when it starts with `@`.
header_in_pin :: (module: *Module, name: string) -> string {
    if begins_with(name, "@") return slice(name, 1, name.count - 1);

    return ifx module.folder then tprint("%/%", module.folder, name) else name;
}

Visit_State :: struct {
    module: *Module;
    // The group of declarations this run writes, or empty for the module's own file.
    group: string;
    library: *B.Library_Info;
    others: [..] B.Library_Info;
    function_libraries: Table(string, string);
    optional_arguments: Table(string, [] string);
    parameter_entries: [..] Parameter_Entry;
    paired_typedefs: [..] *B.Declaration;
    paired_enums: [..] *B.Declaration;
    metadata_enums: [..] Metadata_Enum;
    // {typedef, type}: the header's typedef stands for the metadata's type.
    metadata_aliases: [..][2] string;
    // The names the module's C file of wrappers declares, taken off the prefix.
    wrapped: [..] string;
    // {function, parameter, type}.
    metadata_parameters: [..][3] string;
    // {macro, value}: an enum member the header writes as a cast, written as its untyped value.
    metadata_untyped: [..][2] string;
    // The parameters and typedefs written as a metadata type, with the type the header gives them.
    renamed: [..] Renamed_Type;
}

Renamed_Type :: struct {
    declaration: *B.Declaration;
    original: *B.CType;
    name: string;
}

// An enum of the module's metadata, written after the declarations once a typedef or a parameter names it.
Metadata_Enum :: struct {
    name: string;
    integer: string;
    flags: bool;
    members: [..][2] string;
    used: bool;
    // The headers declare something else under the name, so the enum is not written.
    blocked: bool;
}

// Reads the module's `parameter_names_file` at `path` into `state`.
read_parameter_names :: (state: *Visit_State, path: string) {
    text, found := read_entire_file(path);
    if !found {
        print("cannot read %\n", path);
        exit(1);
    }

    for line: split(text, "\n") {
        parts := split(line, " ");
        if parts.count != 4 continue;

        entry: Parameter_Entry;
        entry.function = copy_string(parts[0]);
        entry.parameter = copy_string(parts[1]);
        entry.name = copy_string(parts[2]);
        entry.default_value = copy_string(parts[3]);
        array_add(*state.parameter_entries, entry);
    }
}

// Reads the module's `member_overlays_file` at `path` into `options.member_overlays`.
read_member_overlays :: (options: *B.Generate_Bindings_Options, path: string) {
    text, found := read_entire_file(path);
    if !found {
        print("cannot read %\n", path);
        exit(1);
    }

    for line: split(text, "\n") {
        parts := split(line, " ");
        if parts.count != 4 continue;

        array_add(*options.member_overlays, .{
            record = copy_string(parts[0]), member = copy_string(parts[1]), type = copy_string(parts[2]), over = copy_string(parts[3])
        });
    }
}

// Reads the module's `metadata_types_file` at `path` into `state`.
read_metadata_types :: (state: *Visit_State, path: string) {
    text, found := read_entire_file(path);
    if !found {
        print("cannot read %\n", path);
        exit(1);
    }

    for line: split(text, "\n") {
        parts := split(line, " ");
        if parts.count >= 4 && parts[0] == "enum" {
            entry := array_add(*state.metadata_enums);
            entry.name = copy_string(parts[1]);
            entry.integer = copy_string(parts[2]);
            entry.flags = parts[3] == "flags";
            for index: 0..(parts.count - 4) / 2 - 1 array_add(*entry.members, .[copy_string(parts[4 + index * 2]), copy_string(parts[5 + index * 2])]);
        } else if parts.count == 3 && parts[0] == "alias" {
            array_add(*state.metadata_aliases, .[copy_string(parts[1]), copy_string(parts[2])]);
        } else if parts.count == 4 && parts[0] == "parameter" {
            array_add(*state.metadata_parameters, .[copy_string(parts[1]), copy_string(parts[2]), copy_string(parts[3])]);
        } else if parts.count == 3 && parts[0] == "untyped" {
            array_add(*state.metadata_untyped, .[copy_string(parts[1]), copy_string(parts[2])]);
        }
    }
}

// Applies the metadata types to the top-level declaration `decl`. Returns true when `decl` is left out because a
// metadata enum takes its place.
apply_metadata_types :: (state: *Visit_State, decl: *B.Declaration) -> bool {
    if decl.kind == .MACRO_DEFINITION for state.metadata_untyped if it[0] == decl.name {
        value, ok := string_to_int(it[1]);

        assert(ok, "metadata value % of % is not an integer", it[1], it[0]);

        literal := New(B.Literal);
        literal.kind = .LITERAL;
        literal.literal_kind = .INTEGER;
        literal.int_value = value;
        decl.expression = literal;

        type := New(B.CType);
        type.number_flags = ._64BIT | .SIGNED;
        type.size = 8;
        type.alignment = 8;
        decl.type = type;
    }

    // A typedef named as a type of the metadata is written as that type, and one that the header spells the type with
    // (`#define BOOL WINBOOL`) stands for it. Any other declaration takes the name from a metadata enum.
    if decl.kind != .TYPEDEF || !is_plain_integer(decl.type) {
        block_metadata_enum(state, decl.output_name);
        return false;
    }

    if use_metadata_enum(state, decl.name) {
        decl.decl_flags |= .OMIT_FROM_OUTPUT;
        return true;
    }

    for state.metadata_aliases if it[0] == decl.name && use_metadata_enum(state, it[1]) rename_type(state, decl, it[1]);

    return false;
}

// The enum of the module's metadata named `name`, marked as written; null when there is none or its name is taken.
use_metadata_enum :: (state: *Visit_State, name: string) -> *Metadata_Enum {
    for *state.metadata_enums if it.name == name && !it.blocked {
        it.used = true;
        return it;
    }

    return null;
}

// Writes `declaration`, a parameter or a typedef, with the metadata type `name` in place of its integer type.
rename_type :: (state: *Visit_State, declaration: *B.Declaration, name: string) {
    array_add(*state.renamed, .{ declaration, declaration.type, name });

    result := New(B.CType);
    result.* = declaration.type.*;
    result.flags &= ~ .SHARED;
    result.hardcoded_jai_string = name;
    declaration.type = result;
}

// Gives up the metadata enum named as the declaration `name` the headers make: what was written with it gets its
// header type back.
block_metadata_enum :: (state: *Visit_State, name: string) {
    for *entry: state.metadata_enums if entry.name == name {
        entry.blocked = true;
        entry.used = false;

        for state.renamed if it.name == name it.declaration.type = it.original;
    }
}

// Whether `decl` is a `const` variable of an integer type with a value, which is written as a constant.
is_integer_constant :: (decl: *B.Declaration) -> bool {
    if decl.kind != .DECLARATION || !decl.expression || !decl.type return false;
    if !(decl.decl_flags & .IS_CONST) && !(decl.type.flags & .CONST) return false;

    return is_plain_integer(decl.type);
}

// Whether `type` is a plain integer: not a pointer, an enum or a record.
is_plain_integer :: (type: *B.CType) -> bool {
    underlying := B.find_underlying_type(type);

    return underlying && underlying.number_flags && !(underlying.number_flags & .FLOAT) && !underlying.pointer_to &&
           !underlying.type_of_enum && !underlying.type_of_struct && !(underlying.flags & .BOOL);
}

append_metadata_enum :: (builder: *String_Builder, entry: Metadata_Enum) {
    print_to_builder(builder, "\n% :: % % {\n", entry.name, ifx entry.flags then "enum_flags" else "enum", entry.integer);
    for entry.members print_to_builder(builder, "    % :: %;\n", it[0], it[1]);
    append(builder, "}\n");
}

// One line of the parameter names file: the public name of a header parameter and its default.
Parameter_Entry :: struct {
    function: string;
    parameter: string;
    name: string;
    default_value: string;
}

// Writes the parameters of the function `decl` under the names the module's table gives them and with the defaults it
// lists, then gives every optional pointer parameter the default `null`, wherever it is in the list.
adjust_parameters :: (state: *Visit_State, decl: *B.Declaration) {
    if !decl.type || !decl.type.type_of_function return;

    for entry: state.module.result_types {
        if entry[0] != decl.name continue;

        function := decl.type.type_of_function;

        assert(function.return_type != null && is_plain_integer(function.return_type), "% does not return an integer", entry[0]);

        result := New(B.CType);
        result.* = function.return_type.*;
        result.flags &= ~ .SHARED;
        result.hardcoded_jai_string = entry[1];
        function.return_type = result;
    }

    for argument: decl.type.type_of_function.arguments {
        if !argument || !argument.name.count continue;

        for entry: state.parameter_entries {
            if entry.function != decl.name || entry.parameter != argument.name continue;

            if entry.name != "-" argument.output_name = entry.name;
            if entry.default_value != "-" && !argument.expression argument.expression = B.create_literal(entry.default_value);
        }

        for entry: state.module.parameter_types {
            if entry[0] != decl.name || entry[1] != argument.name continue;

            assert(is_plain_integer(argument.type), "% of % is not an integer", entry[1], entry[0]);
            rename_type(state, argument, entry[2]);
        }

        for entry: state.module.pointer_parameter_types {
            if entry[0] != decl.name || entry[1] != argument.name continue;

            underlying := B.find_underlying_type(argument.type);

            assert(underlying != null && underlying.pointer_to != null, "% of % is not a pointer", entry[1], entry[0]);
            rename_type(state, argument, sprint("*%", entry[2]));
        }

        for entry: state.metadata_parameters {
            if entry[0] != decl.name || entry[1] != argument.name || !is_plain_integer(argument.type) continue;

            // A parameter the header already writes with the typedef that stands for the type keeps its spelling.
            spelled := argument.type.type_of_typedef;
            aliased := false;

            for alias: state.metadata_aliases if spelled && alias[0] == spelled.name && alias[1] == entry[2] aliased = true;

            if !aliased && use_metadata_enum(state, entry[2]) rename_type(state, argument, entry[2]);
        }

        if argument.expression continue;

        underlying := B.find_underlying_type(argument.type);
        is_pointer := underlying && underlying.pointer_to && !(underlying.flags & .REFERENCE);

        if is_pointer && is_optional_argument(decl, argument, state) argument.expression = B.create_literal("null");
    }
}

// Whether the module's metadata lists `argument` as optional for `function`.
is_optional_argument :: (function: *B.Declaration, argument: *B.Declaration, data: *void) -> bool {
    state := cast(*Visit_State) data;
    found, names := table_find(*state.optional_arguments, function.name);

    if !found return false;

    for 1..names.count - 1 if names[it] == argument.name return true;

    return false;
}

// Whether `name` matches `pattern`, in which a `*` stands for any text.
matches_pattern :: (pattern: string, name: string) -> bool {
    star := find_index_from_left(pattern, #char "*");
    if star < 0 return pattern == name;

    prefix := slice(pattern, 0, star);
    suffix := slice(pattern, star + 1, pattern.count - star - 1);

    return name.count >= prefix.count + suffix.count && begins_with(name, prefix) && ends_with(name, suffix);
}

omitted_by_prefix :: (module: *Module, name: string) -> bool {
    for module.omit_prefixes if begins_with(name, it) return true;

    return false;
}

// Whether `decl` is from a header that another module declares, which the module imports.
in_shared_header :: (module: *Module, decl: *B.Declaration) -> bool {
    if !module.shared_headers.count || !decl.location.file return false;

    location := B.to_string(decl.location);

    for module.shared_headers if contains(location, it) return true;

    return false;
}

// Writes the integer members of records and the integer typedefs that the module's `member_types` and `typedef_types`
// name as the enums it declares. `parent` is the record of a member, and null for a typedef.
apply_enum_types :: (state: *Visit_State, decl: *B.Declaration, parent: *B.Declaration) {
    if parent && decl.kind == .DECLARATION {
        for state.module.member_types {
            if it[1] != decl.name || !matches_pattern(it[0], parent.name) continue;

            assert(is_plain_integer(decl.type), "% of % is not an integer", it[1], parent.name);
            rename_type(state, decl, it[2]);
        }
    }

    if !parent && decl.kind == .TYPEDEF for state.module.typedef_types if it[0] == decl.name {
        assert(is_plain_integer(decl.type), "% is not an integer", it[0]);
        rename_type(state, decl, it[1]);
    }
}

array_find_group :: (groups: [] Output_Group, name: string) -> bool {
    for groups if it.name == name return true;

    return false;
}

// The name of the group of `module` that holds the top-level declaration `decl`, or empty when the declaration stays in
// the module's own file (no group selects it and the module has no `remainder`).
group_of :: (module: *Module, decl: *B.Declaration) -> string {
    for group: module.groups {
        if group.functions && decl.kind == .FUNCTION return group.name;
        if group.unlocated_functions && decl.kind == .FUNCTION && !decl.location.file return group.name;
        if array_find(group.names, decl.name) return group.name;

        if group.paths.count && decl.location.file {
            location := B.to_string(decl.location);

            for group.except_paths if contains(location, it) continue group;
            for group.paths if contains(location, it) return group.name;
        }
    }

    return module.remainder;
}

// Whether the declaration is left out of the output; it is marked so when it is.
leave_out :: (state: *Visit_State, decl: *B.Declaration, parent: *B.Declaration) -> bool {
    // Each run writes one group, the rest are left out of its file.
    if !parent && state.module.groups.count && group_of(state.module, decl) != state.group {
        // Another group's declaration is still named as the module names it, for the declarations here that use it.
        apply_renames(state.module, decl, parent);
        decl.decl_flags |= .OMIT_FROM_OUTPUT;
        return true;
    }

    if !parent && state.module.only.count && !array_find(state.module.only, decl.name) {
        decl.decl_flags |= .OMIT_FROM_OUTPUT;
        return true;
    }

    if !parent && (array_find(state.module.omit, decl.name) || omitted_by_prefix(state.module, decl.name)) {
        decl.decl_flags |= .OMIT_FROM_OUTPUT;
        return true;
    }

    if !parent && decl.kind == .FUNCTION && array_find(state.module.omit_functions, decl.name) {
        decl.decl_flags |= .OMIT_FROM_OUTPUT;
        return true;
    }

    if !parent && in_shared_header(state.module, decl) {
        decl.decl_flags |= .OMIT_FROM_OUTPUT;
        return true;
    }

    // The methods of an Objective-C class that the module does not name are not bound (`Module.objc_methods_only`).
    if parent && state.module.objc_methods_only && decl.kind == .FUNCTION && !objc_method_wanted(state.module, parent, decl) {
        decl.decl_flags |= .OMIT_FROM_OUTPUT;
        return true;
    }

    // The flag operators of a C++ header's enums are inline definitions: the library has no symbol for them.
    if !parent && decl.kind == .FUNCTION && begins_with(decl.name, "operator") {
        decl.decl_flags |= .OMIT_FROM_OUTPUT;
        return true;
    }

    // A COM interface's non-virtual member functions are inline helpers, such as the by-value form of a
    // function that returns its result through a pointer: they have no table slot and no symbol.
    if parent && state.module.com_interfaces && decl.kind == .FUNCTION && ((cast(*B.Function) decl).flags & .VIRTUAL) == 0 {
        decl.decl_flags |= .OMIT_FROM_OUTPUT;
        return true;
    }

    return false;
}

// Whether `method`, a member of the Objective-C class or protocol `owner`, is one the module binds: its selector is in
// the module's list for `owner`, or the list names `owner` with no selectors.
objc_method_wanted :: (module: *Module, owner: *B.Declaration, method: *B.Declaration) -> bool {
    if owner.kind != .STRUCT return true;

    flags := (cast(*B.Struct) owner).flags;
    if (flags & (.OBJC_INTERFACE | .OBJC_PROTOCOL | .OBJC_CATEGORY)) == 0 return true;

    for module.objc_methods {
        if it.class != owner.name continue;
        if !it.selectors.count return true;
        return array_find(it.selectors, method.name);
    }

    return false;
}

// A C++ header's `Name_` enum and its `Name` typedef are one type: the typedef is left out and the enum takes its name.
pair_enums_and_typedefs :: (state: *Visit_State, decl: *B.Declaration) {
    if decl.kind == .TYPEDEF {
        array_add(*state.paired_typedefs, decl);

        for state.paired_enums if tprint("%_", decl.output_name) == it.output_name {
            decl.decl_flags |= .OMIT_FROM_OUTPUT;
            it.output_name = decl.output_name;
        }
    } else if decl.kind == .ENUM && decl.output_name.count > 1 && decl.output_name[decl.output_name.count - 1] == #char "_" {
        array_add(*state.paired_enums, decl);

        if ends_with(decl.output_name, "Flags_") {
            paired := cast(*B.Enum) decl;
            paired.flags |= .IS_ENUM_FLAGS;
        }

        for state.paired_typedefs if tprint("%_", it.output_name) == decl.output_name {
            it.decl_flags |= .OMIT_FROM_OUTPUT;
            decl.output_name = it.output_name;
        }
    }
}

// The module's own integer or bool type for a typedef, and the types a distinct typedef takes.
override_typedef :: (state: *Visit_State, decl: *B.Declaration) {
    for state.module.typedef_overrides if it[0] == decl.name {
        overridden := New(B.CType);
        overridden.* = decl.type.*;

        if it[1] == "bool" {
            overridden.flags |= .BOOL;
        } else {
            assert(it[1].count > 1 && (it[1][0] == #char "u" || it[1][0] == #char "s"), "typedef override % is not bool or an integer type", it[1]);

            // A typedef of `bool` is written as the byte, with the width a number carries.
            if overridden.flags & .BOOL {
                overridden.flags &= ~ .BOOL;
                overridden.number_flags |= ._8BIT;
            }

            if it[1][0] == #char "u" overridden.number_flags &= ~ .SIGNED;
            else overridden.number_flags |= .SIGNED;
        }

        decl.type = overridden;
    }

    for state.module.typedef_from if it.name == decl.name {
        typedef := cast(*B.Typedef) decl;
        typedef.flags |= .ISA;
        typedef.from = it.from;
    }
}

// A function lives in the library its prefix or the libraries file names, and otherwise in the module's own.
bind_function_library :: (state: *Visit_State, decl: *B.Declaration) {
    decl.library = state.library;

    for prefix: state.module.prefix_libraries {
        if !begins_with(decl.name, prefix[0]) continue;
        for *other: state.others if other.identifier == prefix[1] decl.library = other;
    }

    found, identifier := table_find(*state.function_libraries, decl.name);

    if found {
        for *other: state.others if other.identifier == identifier decl.library = other;
    }
}

// The names of the functions the C file `path` defines under the module's wrapper prefix, without it.
wrapped_names :: (module: *Module, path: string) -> [..] string {
    names: [..] string;
    text, found := read_entire_file(path);

    if !found {
        print("cannot read %\n", path);
        exit(1);
    }

    rest := text;
    start := find_index_from_left(rest, module.wrapper_prefix);

    for 0..text.count {
        if start < 0 break;

        rest = slice(rest, start + module.wrapper_prefix.count, rest.count - start - module.wrapper_prefix.count);

        length := 0;

        for rest {
            if !is_alnum(it) && it != #char "_" break;
            length += 1;
        }

        name := slice(rest, 0, length);

        if !array_find(names, name) array_add(*names, copy_string(name));

        start = find_index_from_left(rest, module.wrapper_prefix);
    }

    return names;
}

// A function the module's wrappers hold is written under the name of what it wraps.
rename_wrapper :: (module: *Module, decl: *B.Declaration) {
    if !begins_with(decl.name, module.wrapper_prefix) return;

    decl.output_name = slice(decl.name, module.wrapper_prefix.count, decl.name.count - module.wrapper_prefix.count);
}

// A record, typedef or function the module renames is written under its new name.
apply_renames :: (module: *Module, decl: *B.Declaration, parent: *B.Declaration) {
    if parent return;
    if decl.kind == .STRUCT || decl.kind == .DECLARATION for module.renames if it[0] == decl.name decl.output_name = it[1];
    if decl.kind == .FUNCTION for module.rename_functions if it[0] == decl.name decl.output_name = it[1];
}

visit :: (decl: *B.Declaration, parent: *B.Declaration, data: *void) -> B.Declaration_Visit_Result {
    state := cast(*Visit_State) data;

    if leave_out(state, decl, parent) return .STOP;

    if !parent && state.module.paired_enums pair_enums_and_typedefs(state, decl);

    // The member functions of a C++ record and the functions of a namespace are in the library too, except a COM interface's, which are reached through its table.
    if parent && state.module.cplusplus && !state.module.com_interfaces && decl.kind == .FUNCTION && !decl.library decl.library = state.library;

    // The methods of an Objective-C class are sent through the runtime; the module's library only names the framework.
    if parent && state.module.objective_c && decl.kind == .FUNCTION && !decl.library decl.library = state.library;

    apply_renames(state.module, decl, parent);

    if !parent && decl.kind == .STRUCT for state.module.record_aliases if it[0] == decl.name {
        decl.decl_flags |= .OMIT_FROM_OUTPUT;
        return .STOP;
    }

    if !parent && decl.kind == .FUNCTION adjust_parameters(state, decl);

    apply_enum_types(state, decl, parent);

    if parent return .RECURSE;

    if apply_metadata_types(state, decl) return .STOP;

    if decl.kind == .TYPEDEF override_typedef(state, decl);

    // A static function or variable has no symbol to bind to; it shows up when a header's implementation
    // section is read for the extern ones it holds. A `static const` integer has a value instead, which is
    // bound as a constant of the type the header declares for it (`VK_ACCESS_2_*`, `WGPU*Usage_*`).
    if decl.kind == .FUNCTION && state.module.wrapper_prefix rename_wrapper(state.module, decl);

    // What the file of wrappers declares is the function, where a header defines a macro of the same name on another system.
    if decl.kind == .FUNCTION && decl.storage_class == .Static && array_find(state.wrapped, decl.name) {
        decl.decl_flags |= .OMIT_FROM_OUTPUT;
        return .STOP;
    }

    if decl.kind == .DECLARATION && decl.storage_class == .Static && is_integer_constant(decl) return .STOP;

    if (decl.kind == .FUNCTION && !state.module.wrapper_prefix || decl.kind == .DECLARATION) && decl.storage_class == .Static {
        decl.decl_flags |= .OMIT_FROM_OUTPUT;
        return .STOP;
    }

    if decl.kind == .FUNCTION && !decl.library bind_function_library(state, decl);

    // A global variable lives in the library: bind it there instead of declaring new storage.
    if decl.kind == .DECLARATION && !decl.library && decl.storage_class != .Static {
        decl.library = state.library;
        decl.foreign_name = decl.name;
    }

    return .RECURSE;
}
