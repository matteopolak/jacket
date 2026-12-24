// Records facts about a build in a `.codex` file: the modules and files it loaded, and per-procedure code metrics such as call counts and loop depth. It can read the file back.
//
// - [get_plugin] is the metaprogram plugin that writes the file when the build finishes (`-export_file <path>`, default `exported.codex`).
// - [make_help] reads a file's bytes into a [Codex_Help] you can walk.
// - [dump_file] prints a summary of a `.codex` file.
//
// ```jai
// ok, help, error := make_help(.[]);
// assert(!ok && error.count > 0);
// ```

// `USAGE_MODE` says what an importer does with the module: record a build (`.WRITE`, the
// default) or read a recorded one back (`.READ`), or both. Every declaration is available in
// every mode.
// Sources: [@nick-celestin-zizic/joogle, codex_view/src/main.jai:348]
#module_parameters(USAGE_MODE := Usage_Mode.WRITE) {
    // What an importer uses the module for: `READ` to read a recorded build, `WRITE` to record one.
    // Sources: [@jblow-2023-05-15-treemap-viewer-part-4, 0:56:03], [@jblow-stream-2022-07-11-bananas-resurrection, 1:48:00], [@jblow-stream-2022-07-07-bananas-resurrections, 1:32:58]
    Usage_Mode :: enum_flags u32 {
        READ;
        WRITE;
    }
}

// The `Math` module, re-exported so code that imports Codex can name it as `Codex.Math`.
// Sources: [@jblow-stream-2022-07-07-bananas-resurrections, 2:22:47]
Math :: Math_Module;

#load "codex-inspection.jai";
#load "metrics-model.jai";
#load "codex-records.jai";
#load "codex-lifetime.jai";
#load "codex-wire-values.jai";
#load "codex-wire-reader.jai";
#load "codex-plugin.jai";
#load "codex-metrics.jai";

#scope_file
Math_Module :: #import "Math";
