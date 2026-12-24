//! Ours: Windows MSVC C runtime and C++ ABI details: the DLL CRT, long double math,
//! dllimport variables and method result pointers.
use test_support::TempDir;

use super::{jaic, read_ir_parts};

/// A static library compiled against the DLL CRT (`/MD`, as Visual Studio builds them) links into
/// a native build: its calls go through `__imp_` pointers that only the DLL CRT's import
/// libraries define, so the link must not fall back to the static CRT Clang's driver names.
#[cfg(windows)]
#[test]
fn dll_crt_static_library_links_on_windows() {
    use std::process::Command;

    use test_support::toolchain;

    use super::{build_and_run, exe_path};

    let dir = TempDir::new("native-dll-crt");

    std::fs::write(
        dir.join("crtuser.c"),
        "#include <stdio.h>\n#include <stdlib.h>\n\
         int crtuser_lines(const char *path) {\n\
             FILE *f = fopen(path, \"r\");\n\
             char line[128];\n\
             int n = 0;\n\
             if (!f) return -1;\n\
             while (!feof(f) && fgets(line, sizeof line, f)) n++;\n\
             fclose(f);\n\
             if (n < 0) system(\"exit\");\n\
             return n;\n\
         }\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("main.jai"),
        "#import \"Basic\";\n\
         crtuser :: #library,no_dll \"crtuser\";\n\
         crtuser_lines :: (path: *u8) -> s32 #foreign crtuser;\n\
         main :: () {\n    print(\"lines: %\\n\", crtuser_lines(temp_c_string(#file)));\n}\n",
    )
    .unwrap();

    for (program, args) in [
        (
            "clang",
            &["-c", "-fms-runtime-lib=dll", "crtuser.c", "-o", "crtuser.o"][..],
        ),
        ("llvm-ar", &["rcs", "crtuser.lib", "crtuser.o"][..]),
    ] {
        let output = Command::new(program)
            .args(args)
            .current_dir(&dir)
            .output()
            .unwrap();

        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    let output =
        build_and_run(&dir.join("main.jai"), &dir, "main").unwrap_or_else(|e| panic!("{e}"));

    assert_eq!(String::from_utf8_lossy(&output.stdout), "lines: 6\n");
    // The DLL CRT, not a static copy: the executable imports the UCRT's stdio set.
    let imports = toolchain::command("llvm-readobj")
        .args(["--coff-imports"])
        .arg(exe_path(&dir, "main"))
        .output()
        .unwrap();
    let imports = String::from_utf8_lossy(&imports.stdout).to_ascii_lowercase();

    assert!(imports.contains("api-ms-win-crt-stdio"), "{imports}");
}

/// An MSVC C runtime exports no `long double` math (`sqrtl` is an inline call of `sqrt` in its
/// headers, `long double` being `double`), so an MSVC build calls the `double` functions.
#[test]
fn msvc_long_double_math_calls_the_double_functions() {
    let dir = TempDir::new("native-msvc-long-double");
    let msvc = jaic::target::Target::parse("x86_64-pc-windows-msvc")
        .unwrap()
        .toolchain();
    let double = msvc.rename("sqrtl").expect("sqrtl is a renamed symbol");

    assert!(msvc.is_runtime("libm"));
    std::fs::write(
        dir.join("main.jai"),
        "Long_Double :: #jaic_type long_double;\n\
         libm :: #system_library \"libm\";\n\
         sqrtl :: (x: Long_Double) -> Long_Double #foreign libm;\n\
         sqrt :: (x: float64) -> float64 #foreign libm;\n\
         main :: () {\n    x := sqrtl(2) + sqrt(2);\n}\n",
    )
    .unwrap();
    // Only the IR matters: the link needs a Windows toolchain this host may lack.
    jaic!()
        .args(["-backend", "llvm"])
        .args([
            "main.jai",
            "-target",
            "x86_64-pc-windows-msvc",
            "-emit_ir",
            "main.ll",
            "-exe",
            "main",
        ])
        .current_dir(&dir)
        .output()
        .unwrap();
    let ir = read_ir_parts(&dir.join("main.ll"));

    assert!(
        ir.contains(&format!("declare double @{double}(double)")),
        "{ir}"
    );
    assert!(!ir.contains("@sqrtl"), "{ir}");
}

/// Every MSVC link uses the DLL C runtime, which exports a variable only as `__imp_<name>`, so
/// a C-runtime variable is `dllimport` there, on both Windows CPUs; MinGW links its runtime
/// statically, and functions stay plain declarations.
#[test]
fn msvc_c_runtime_variables_are_dllimport() {
    let dir = TempDir::new("native-msvc-crt-data");
    // The runtime library that promises DLL data, and a generic name that does not.
    let msvc = jaic::target::Target::parse("x86_64-pc-windows-msvc")
        .unwrap()
        .toolchain();
    let jaic::c_runtime::DataImport::DllImport {
        only,
    } = msvc.runtime_data
    else {
        panic!("the MSVC runtime is a DLL");
    };
    let dll = only[0];
    let generic = msvc
        .runtime_names
        .iter()
        .map(|row| row.name)
        .find(|name| !only.contains(name))
        .unwrap();

    std::fs::write(
        dir.join("main.jai"),
        format!(
            "crt :: #system_library \"{dll}\";\n\
             k32 :: #system_library \"kernel32\";\n\
             _fmode: s32 #elsewhere crt;\n\
             other_data: s32 #elsewhere k32;\n\
             generic :: #system_library \"{generic}\";\n\
             _HUGE: float64 #elsewhere generic;\n\
             sqrt :: (x: float64) -> float64 #foreign crt;\n\
             main :: () {{\n    x := _fmode + other_data;\n    y := sqrt(2) + _HUGE;\n}}\n"
        ),
    )
    .unwrap();
    let emit = |target: &str| {
        let name = format!("{target}.ll");

        // Only the IR matters: the link needs a toolchain this host may lack.
        jaic!()
            .args(["-backend", "llvm"])
            .args([
                "main.jai", "-target", target, "-emit_ir", &name, "-exe", "main",
            ])
            .current_dir(&dir)
            .output()
            .unwrap();
        read_ir_parts(&dir.join(name))
    };

    for target in ["x86_64-pc-windows-msvc", "aarch64-pc-windows-msvc"] {
        let ir = emit(target);

        assert!(
            ir.contains("@_fmode = external dllimport global"),
            "{target}: {ir}"
        );
        assert!(
            ir.contains("@other_data = external dllimport global"),
            "{target}: {ir}"
        );
        assert!(ir.contains("@_HUGE = external global"), "{target}: {ir}");
        assert!(
            ir.contains("declare double @sqrt(double)"),
            "{target}: {ir}"
        );
    }

    let ir = emit("x86_64-pc-windows-gnu");

    assert!(ir.contains("@_fmode = external global"), "{ir}");
    assert!(
        ir.contains("@other_data = external dllimport global"),
        "{ir}"
    );
}

/// The Microsoft C++ ABI returns a member function's struct, however small, through a pointer
/// passed after `this` (#86: an 8-byte D3D12 descriptor handle). MinGW follows the C rules and
/// returns it in a register. Calls and definitions agree.
#[test]
fn msvc_cpp_methods_take_the_result_pointer_after_this() {
    let dir = TempDir::new("native-msvc-cpp-method");

    std::fs::write(
        dir.join("main.jai"),
        "Handle :: struct { ptr: u64; }\n\
         Heap :: struct { vtable: *Heap_Vtable; }\n\
         Heap_Vtable :: struct { start: #type (this: *Heap) -> Handle #cpp_method; }\n\
         start :: (this: *Heap) -> Handle #cpp_method { return .{ ptr = 7 }; }\n\
         main :: () {\n    vtable := Heap_Vtable.{ start };\n    heap := Heap.{ *vtable };\n    handle := heap.vtable.start(*heap);\n}\n",
    )
    .unwrap();

    // On arm64 the pointer is also `inreg`: LLVM puts any other `sret` pointer in x8, not x1.
    for (target, method, result) in [
        ("x86_64-pc-windows-msvc", true, "ptr sret([8 x i8])"),
        ("aarch64-pc-windows-msvc", true, "ptr inreg sret([8 x i8])"),
        ("x86_64-w64-windows-gnu", false, ""),
    ] {
        // Only the IR matters: the link needs a Windows toolchain this host may lack.
        jaic!()
            .args(["-backend", "llvm"])
            .args([
                "main.jai", "-target", target, "-emit_ir", "main.ll", "-exe", "main",
            ])
            .current_dir(&dir)
            .output()
            .unwrap();
        let ir = read_ir_parts(&dir.join("main.ll"));
        let definition = ir
            .lines()
            .find(|l| l.starts_with("define") && l.contains("@start"))
            .unwrap_or_else(|| panic!("{target}: no definition of start\n{ir}"));
        // The program's `main` (`@main.N`, beside the C entry `@main`): other indirect calls
        // in the standard library come earlier or later depending on how the IR is ordered.
        let call = ir
            .lines()
            .skip_while(|l| !(l.starts_with("define") && l.contains("@main.")))
            .take_while(|l| *l != "}")
            .find(|l| l.contains("call") && l.contains("(ptr %") && !l.contains('@'))
            .unwrap_or_else(|| panic!("{target}: no call through the vtable\n{ir}"));

        if method {
            assert!(
                definition.contains(&format!("(ptr %0, {result} %1)")),
                "{target}: {definition}"
            );
            assert!(
                call.contains("call void") && call.contains(&format!(", {result} ")),
                "{target}: {call}"
            );
        } else {
            assert!(
                definition.contains("i64 @start") && !definition.contains("sret"),
                "{target}: {definition}"
            );
            assert!(
                call.contains("call i64") && !call.contains("sret"),
                "{target}: {call}"
            );
        }

        for part in std::fs::read_dir(dir.path()).unwrap() {
            let path = part.unwrap().path();

            if path.extension().is_some_and(|e| e == "ll") {
                std::fs::remove_file(path).unwrap();
            }
        }
    }
}

/// A struct too large for a register also comes back through the pointer after `this`, ahead of the
/// method's own arguments (a D3D12 `GetDesc` of 56 bytes; `GetResourceAllocationInfo` takes more).
#[test]
fn msvc_cpp_methods_put_a_large_result_pointer_before_their_arguments() {
    let dir = TempDir::new("native-msvc-cpp-large-result");

    std::fs::write(
        dir.join("main.jai"),
        "Desc :: struct { a: u64; b: u64; c: u64; d: u64; e: u64; f: u64; g: u32; }\n\
         Heap :: struct { vtable: *Heap_Vtable; }\n\
         Heap_Vtable :: struct { describe: #type (this: *Heap, node: u32) -> Desc #cpp_method; }\n\
         describe :: (this: *Heap, node: u32) -> Desc #cpp_method { return .{ g = node }; }\n\
         main :: () {\n    vtable := Heap_Vtable.{ describe };\n    heap := Heap.{ *vtable };\n    desc := heap.vtable.describe(*heap, 3);\n}\n",
    )
    .unwrap();

    jaic!()
        .args(["-backend", "llvm"])
        .args([
            "main.jai",
            "-target",
            "x86_64-pc-windows-msvc",
            "-emit_ir",
            "main.ll",
            "-exe",
            "main",
        ])
        .current_dir(&dir)
        .output()
        .unwrap();
    let ir = read_ir_parts(&dir.join("main.ll"));
    let definition = ir
        .lines()
        .find(|l| l.starts_with("define") && l.contains("@describe"))
        .unwrap_or_else(|| panic!("no definition of describe\n{ir}"));
    let call = ir
        .lines()
        .skip_while(|l| !(l.starts_with("define") && l.contains("@main.")))
        .take_while(|l| *l != "}")
        .find(|l| l.contains("call") && l.contains("(ptr %") && !l.contains('@'))
        .unwrap_or_else(|| panic!("no call through the vtable\n{ir}"));

    assert!(
        definition.contains("(ptr %0, ptr sret([56 x i8]) %1, i32 %2)"),
        "{definition}"
    );
    assert!(
        call.contains("call void") && call.contains(", ptr sret([56 x i8]) "),
        "{call}"
    );
}
