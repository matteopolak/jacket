//! The metaprogram jaic generates for `+Plugin`: it compiles the main file in a workspace of its
//! own, gives that workspace the build's settings with `apply_build_profile` and runs the plugins
//! (`docs/tools/build-profiles.md`).

use std::path::{Path, PathBuf};

use crate::lexer::QuoteMode;

/// One `+Plugin` the metaprogram imports.
pub struct PluginImport {
    /// The module name, without its module parameters.
    pub module: String,
    /// The module parameter list as it follows `#import "Name"`, parentheses included
    /// (`(A=1)`), or empty.
    pub import_parameters: String,
    /// The options passed to the plugin's `init` hook.
    pub options: Vec<String>,
}

/// What the generated metaprogram compiles and how it names the result.
pub struct PluginProgram<'a> {
    pub plugins: &'a [PluginImport],
    /// The program the plugins watch.
    pub main_file: &'a Path,
    /// `-exe`: the executable's name; it may carry a directory.
    pub exe: Option<&'a str>,
    /// `-output_path`.
    pub output_path: Option<&'a Path>,
    /// Source text added to the program's workspace after `main_file`, in order (`-add`,
    /// `-run`).
    pub added_sources: &'a [String],
    /// The triple of a WASI command (`wasm32-unknown-wasi`, `wasm64-unknown-wasi`): its workspace
    /// names it, which makes jaic add the WASI runtime to it.
    pub wasi_triple: Option<&'a str>,
}

fn quote(text: &str) -> String {
    crate::lexer::quote(text, QuoteMode::Plain)
}

/// The metaprogram jaic runs: import each plugin module, then compile the main file in a
/// workspace using the public Compiler lifecycle procedures, with the build's settings applied
/// (`internal/build-settings`) before `-exe` names the program.
pub fn plugin_metaprogram(program: &PluginProgram) -> String {
    let lossy = |p: Option<&std::ffi::OsStr>| p.map(|n| n.to_string_lossy().into_owned());
    // `-exe` and `-output_path` name the executable; otherwise it is named after the file, next
    // to it.
    let target = match (program.exe, program.output_path) {
        (Some(exe), Some(dir)) => Some(dir.join(exe)),
        (Some(exe), None) => Some(PathBuf::from(exe)),
        (None, Some(dir)) => Some(dir.join(program.main_file.file_stem().unwrap_or_default())),
        (None, None) => None,
    };
    let (name, dir) = match &target {
        Some(out) => (
            lossy(out.file_name()),
            lossy(out.parent().map(std::path::Path::as_os_str)),
        ),
        None => (lossy(program.main_file.file_stem()), None),
    };
    let plugins = program.plugins;
    let mut text = String::from("Compiler :: #import \"Compiler\";\n");

    text += "__jaic_settings :: #import \"internal/build-settings\";\n__jaic_basic :: #import \"Basic\";\n";

    for (i, plugin) in plugins.iter().enumerate() {
        text += &format!(
            // The comment is what an error on this line shows of the command line.
            "__plugin_{i} :: #import {}{}; // from `+{}`\n",
            quote(&plugin.module),
            plugin.import_parameters,
            plugin.module
        );
    }

    text += "#scope_file\n__jaic_plugin_failure :: (plugins: [] *Compiler.Metaprogram_Plugin, initialized: s64, w: Workspace, message: string) {\n    for p: plugins {\n        if it_index >= initialized break;\n        if p.shutdown p.shutdown(p);\n    }\n    Compiler.compiler_set_workspace_status(.FAILED, w);\n    Compiler.compiler_report(\"\", 0, 0, message);\n}\n";
    text += &format!(
        "#run,stallable {{\n    w := Compiler.compiler_create_workspace(\"Target Program\");\n    plugins: [{}] *Compiler.Metaprogram_Plugin;\n",
        plugins.len()
    );
    text += "    build := Compiler.get_build_options();\n    defer __jaic_basic.array_free(build.import_path);\n    metaprogram := build;\n    metaprogram.output_type = .NO_OUTPUT;\n    Compiler.set_build_options(metaprogram);\n";
    text += "    __jaic_settings.apply_build_profile(*build);\n";

    text += &format!(
        "    build.output_executable_name = {};\n",
        quote(&name.unwrap_or_default())
    );

    if let Some(triple) = program.wasi_triple {
        text += &format!(
            "    build.llvm_options.target_system_triple = {};\n",
            quote(triple)
        );
    }

    // The settings carry `-output_path`; `-exe` with a folder of its own adds to it.
    if dir.is_some() {
        text += &format!(
            "    build.output_path = {};\n",
            quote(&dir.unwrap_or_default())
        );
    }

    text += "    Compiler.set_build_options(build, w);\n";

    for (i, plugin) in plugins.iter().enumerate() {
        let not_a_plugin = format!(
            "`+{0}`: module `{0}` is not a plugin, as it has no `get_plugin`",
            plugin.module
        );

        text += &format!(
            "    #if #exists(__plugin_{i}.get_plugin) {{\n        plugins[{i}] = __plugin_{i}.get_plugin();\n    }} else {{\n        __jaic_plugin_failure(plugins, {i}, w, {});\n    }}\n    if plugins[{i}] == null __jaic_plugin_failure(plugins, {i}, w, \"plugin get_plugin returned null\");\n    plugins[{i}].workspace = w;\n",
            quote(&not_a_plugin)
        );
        let options = plugin
            .options
            .iter()
            .map(|s| quote(s))
            .collect::<Vec<_>>()
            .join(", ");

        text += &format!(
            "    options_{i}: [{}] string = .[{options}];\n",
            plugin.options.len()
        );

        if let Some(first) = plugin.options.first() {
            let message = format!(
                "`+{}` takes no options, but `{first}` follows it: the plugin has no `init` hook",
                plugin.module
            );

            text += &format!(
                "    if !plugins[{i}].init __jaic_plugin_failure(plugins, {}, w, {});\n",
                i + 1,
                quote(&message)
            );
        }

        text += &format!(
            "    if plugins[{i}].init && !plugins[{i}].init(plugins[{i}], options_{i}) __jaic_plugin_failure(plugins, {}, w, \"plugin initialization failed\");\n",
            i + 1
        );
    }

    text += "    flags: Compiler.Intercept_Flags;\n    for p: plugins if p.before_intercept p.before_intercept(p, *flags);\n    Compiler.compiler_begin_intercept(w, flags);\n    for p: plugins if p.add_source p.add_source(p);\n";
    text += &format!(
        "    Compiler.add_build_file({}, w);\n",
        quote(&program.main_file.to_string_lossy())
    );

    for added in program.added_sources {
        text += &format!("    Compiler.add_build_string({}, w);\n", quote(added));
    }

    text += "    failed := false;\n    while true {\n        message := Compiler.compiler_wait_for_message();\n        if message == null Compiler.compiler_report(\"\", 0, 0, \"plugin workspace ended without COMPLETE\");\n        for p: plugins if p.message p.message(p, message);\n        if message.workspace == w && message.kind == .COMPLETE {\n            complete := cast(*Compiler.Message_Complete) message;\n            failed = complete.error_code != .NONE;\n            break;\n        }\n    }\n    Compiler.compiler_end_intercept(w);\n    for p: plugins if p.finish p.finish(p);\n    for p: plugins if p.shutdown p.shutdown(p);\n    if failed Compiler.compiler_set_workspace_status(.FAILED, w);\n}\n";
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plugin(module: &str, parameters: &str, options: &[&str]) -> PluginImport {
        PluginImport {
            module: module.into(),
            import_parameters: parameters.into(),
            options: options
                .iter()
                .map(std::string::ToString::to_string)
                .collect(),
        }
    }

    fn generate(
        plugins: &[PluginImport],
        exe: Option<&str>,
        output_path: Option<&Path>,
        added: &[String],
        wasi: Option<&str>,
    ) -> String {
        plugin_metaprogram(&PluginProgram {
            plugins,
            main_file: Path::new("/src/game.jai"),
            exe,
            output_path,
            added_sources: added,
            wasi_triple: wasi,
        })
    }

    #[test]
    fn imports_each_plugin_with_its_module_parameters() {
        let plugins = [plugin("Check", "", &[]), plugin("Lint", "(LEVEL=2)", &[])];
        let text = generate(&plugins, None, None, &[], None);

        assert!(text.starts_with("Compiler :: #import \"Compiler\";\n"));
        assert!(text.contains("__plugin_0 :: #import \"Check\"; // from `+Check`\n"));
        assert!(text.contains("__plugin_1 :: #import \"Lint\"(LEVEL=2); // from `+Lint`\n"));
        assert!(text.contains("plugins: [2] *Compiler.Metaprogram_Plugin;"));
    }

    #[test]
    fn options_need_an_init_hook() {
        let plugins = [plugin("Check", "", &["-strict", "a\"b"])];
        let text = generate(&plugins, None, None, &[], None);

        assert!(text.contains("options_0: [2] string = .[\"-strict\", \"a\\\"b\"];"));
        assert!(text.contains("if !plugins[0].init __jaic_plugin_failure(plugins, 1, w,"));
        let plain = generate(&[plugin("Check", "", &[])], None, None, &[], None);

        assert!(plain.contains("options_0: [0] string = .[];"));
        assert!(!plain.contains("takes no options"));
    }

    #[test]
    fn the_executable_is_named_after_the_file_unless_told_otherwise() {
        let plugins = [plugin("Check", "", &[])];
        let default = generate(&plugins, None, None, &[], None);

        assert!(default.contains("build.output_executable_name = \"game\";"));
        assert!(!default.contains("build.output_path"));
        let exe = generate(&plugins, Some("app"), None, &[], None);

        assert!(exe.contains("build.output_executable_name = \"app\";"));
        let dir = generate(&plugins, None, Some(Path::new("/out")), &[], None);

        assert!(dir.contains("build.output_executable_name = \"game\";"));
        assert!(dir.contains("build.output_path = \"/out\";"));
        let both = generate(&plugins, Some("app"), Some(Path::new("/out")), &[], None);

        assert!(both.contains("build.output_executable_name = \"app\";"));
        assert!(both.contains("build.output_path = \"/out\";"));
    }

    #[test]
    fn a_wasi_program_names_its_own_triple_for_its_workspace() {
        let plugins = [plugin("Check", "", &[])];
        let native = generate(&plugins, None, None, &[], None);

        assert!(!native.contains("target_system_triple"));

        for triple in ["wasm32-unknown-wasi", "wasm64-unknown-wasi"] {
            let text = generate(&plugins, None, None, &[], Some(triple));

            assert!(text.contains(&format!(
                "build.llvm_options.target_system_triple = \"{triple}\";"
            )));
        }
    }

    #[test]
    fn adds_the_program_then_added_code() {
        let plugins = [plugin("Check", "", &[])];
        let added = ["#run print(\"x\\n\");\n".to_string()];
        let text = generate(&plugins, None, None, &added, None);
        let file = text
            .find("Compiler.add_build_file(\"/src/game.jai\", w);")
            .unwrap();
        let extra = text
            .find("Compiler.add_build_string(\"#run print(\\\"x\\\\n\\\");\\n\", w);")
            .unwrap();

        assert!(file < extra);
        let without = generate(&plugins, None, None, &[], None);

        assert_eq!(without.matches("add_build_string").count(), 0);
    }

    #[test]
    fn the_settings_are_applied_before_the_program_is_named() {
        let program = |output_path| {
            plugin_metaprogram(&PluginProgram {
                plugins: &[],
                main_file: Path::new("/src/game.jai"),
                exe: None,
                output_path,
                added_sources: &[],
                wasi_triple: None,
            })
        };
        let text = program(None);

        assert!(text.contains("__jaic_settings :: #import \"internal/build-settings\";\n"));
        assert!(text.contains("plugins: [0] *Compiler.Metaprogram_Plugin;"));
        let applied = text.find("apply_build_profile(*build);").unwrap();
        let named = text
            .find("build.output_executable_name = \"game\";")
            .unwrap();

        assert!(applied < named);
        // The settings carry the output folder unless `-exe` names one.
        assert!(!text.contains("build.output_path"));
        assert!(program(Some(Path::new("/out"))).contains("build.output_path = \"/out\";"));
    }
}
