#scope_file
#import "Android/Toolchain";
#import "Basic";
#scope_export

#scope_module
Build_File :: #import "File";

Build_Files :: #import "File_Utilities";

Build_String :: #import "String";

Build_Process :: #import "Process";

android_build_process :: (arguments: [] string, directory := "", verbose := false) -> bool {
    result, output, errors, timed_out := Build_Process.run_command(..arguments,
        working_directory = directory, capture_and_return_output = true, print_captured_output = verbose);

    defer free(output);
    defer free(errors);

    return result.type == .EXITED && result.exit_code == 0 && !timed_out;
}

android_build_output :: (options: Android_Build_Options, source: string) -> bool, string {
    if !Build_Files.file_exists(source) return false, "";
    if options.output_path.count == 0 return true, copy_string(source);
    if options.output_apk_name.count == 0 || Build_String.path_filename(options.output_apk_name) != options.output_apk_name return false, "";
    if !Build_File.make_directory_if_it_does_not_exist(options.output_path, true) return false, "";

    name := options.output_apk_name;
    owned_name: string;

    if !Build_String.ends_with(name, ".apk") {
        owned_name = Build_String.join(name, ".apk");
        name = owned_name;
    }

    defer free(owned_name);
    destination := Build_String.path_join(options.output_path, name);
    if source != destination && !Build_Files.copy_file(source, destination) {
        free(destination);
        return false, "";
    }

    return true, destination;
}

android_build_gradle :: (options: Android_Build_Options, config: Android_Project_Config) -> bool, string {
    release := options.build_type == .RELEASE;

    if options.shared_library_path.count > 0 {
        if !android_build_valid_cpu(options.cpu_target) return false, "";

        suffix := tprint("app/src/main/jniLibs/%", get_android_project_jni_architecture_name(options.cpu_target));
        library_dir := Build_String.path_join(config.project_path, suffix);

        defer free(library_dir);
        if !Build_File.make_directory_if_it_does_not_exist(library_dir, true) return false, "";

        library := Build_String.path_join(library_dir, tprint("lib%.so", config.lib_name));

        defer free(library);
        if !Build_Files.copy_file(options.shared_library_path, library) return false, "";
    }

    if options.assets_path.count > 0 {
        assets := Build_String.path_join(config.project_path, "app/src/main/assets");

        defer free(assets);
        target := assets;
        owned_target: string;

        if options.assets_path_type == .SINGLE_DIRECTORY {
            owned_target = Build_String.path_join(assets, Build_String.path_filename(Build_String.trim_right(options.assets_path, "/\\")));
            target = owned_target;
        }

        defer free(owned_target);
        if !Build_Files.copy_directory(options.assets_path, target) return false, "";
    }

    if !Tc_run_gradle_task(config.project_path, ifx release then "assembleRelease" else "assembleDebug") return false, "";

    path := Build_String.path_join(config.project_path, ifx release then "app/build/outputs/apk/release/app-release.apk" else "app/build/outputs/apk/debug/app-debug.apk");

    defer free(path);

    // Unsigned release artifacts are never reported as completed APKs.
    return android_build_output(options, path);
}

android_build_valid_cpu :: (cpu: CPU_Tag) -> bool {
    return cpu == .X64 || cpu == .ARM64;
}

android_build_tool_directory :: (sdk: string) -> string {
    root := Build_String.path_join(sdk, "build-tools");

    defer free(root);
    best: string;
    select :: (info: *Build_Files.File_Visit_Info, best: *string) {
        if !info.is_directory || info.had_error return;

        // Numeric dotted versions are compared component by component.
        if best.count == 0 || android_build_newer_version(info.short_name, Build_String.path_filename(best.*)) {
            free(best.*);
            best.* = copy_string(info.full_name);
        }
    }

    if !Build_Files.visit_files(root, false, *best, select, visit_files = false, visit_directories = true, follow_directory_symlinks = false) {
        free(best);
        return "";
    }

    return best;
}

android_build_newer_version :: (a: string, b: string) -> bool {
    ai: s64;
    bi: s64;

    while ai < a.count || bi < b.count {
        av: s64;
        bv: s64;

        while ai < a.count && a[ai] >= 48 && a[ai] <= 57 {
            if av > 1000000 return false;
            av = av * 10 + cast(s64) a[ai] - 48;
            ai += 1;
        }

        while bi < b.count && b[bi] >= 48 && b[bi] <= 57 {
            if bv > 1000000 return true;
            bv = bv * 10 + cast(s64) b[bi] - 48;
            bi += 1;
        }

        if av != bv return av > bv;
        if ai < a.count && a[ai] != 46 return false;
        if bi < b.count && b[bi] != 46 return true;
        if ai < a.count ai += 1;
        if bi < b.count bi += 1;
    }

    return false;
}

android_build_tool :: (directory: string, name: string) -> string {
    #if OS == .WINDOWS {
        if name == "apksigner" return Build_String.path_join(directory, "apksigner.bat");
        return Build_String.path_join(directory, tprint("%.exe", name));
    } else return Build_String.path_join(directory, name);
}

android_build_add_tree :: (writer: *Zip_Writer, source: string, prefix: string) -> bool {
    root, valid := Build_File.get_absolute_path(source);
    if !valid return false;

    defer free(root);

    State :: struct {
        writer: *Zip_Writer;
        root: string;
        prefix: string;
        success := true;
    }

    state := State.{ writer = writer, root = root, prefix = prefix };

    add :: (info: *Build_Files.File_Visit_Info, state: *State) {
        if info.had_error {
            state.success = false;
            return;
        }

        if !state.success || info.is_directory return;

        relative := string.{ info.full_name.count - state.root.count - 1, info.full_name.data + state.root.count + 1 };
        name := Build_String.path_join(state.prefix, relative);

        defer free(name);
        for *byte: name if byte.* == 92 byte.* = 47;

        // The writer borrows names through central-directory emission.
        retained_name := copy_temporary_string(name);
        if !zip_add_file(state.writer, info.full_name, retained_name) state.success = false;
    }

    visited := Build_Files.visit_files(root, true, *state, add, follow_directory_symlinks = false);

    return visited && state.success;
}

android_build_package :: (options: Android_Build_Options, config: Android_Project_Config, resource_directory: string, manifest: string, unsigned_path: string) -> bool {
    writer: Zip_Writer;

    zip_init_writer(*writer, max_alignment = 4096);
    defer free_buffers(*writer.builder);

    if resource_directory.count > 0 {
        if !android_build_add_tree(*writer, resource_directory, "") return false;
    } else if !zip_add_file_from_memory(*writer, manifest, "AndroidManifest.xml") return false;

    if options.shared_library_path.count > 0 {
        if !android_build_valid_cpu(options.cpu_target) || !Build_Files.file_exists(options.shared_library_path) return false;
        name := tprint("lib/%/lib%.so", get_android_project_jni_architecture_name(options.cpu_target), config.lib_name);
        if !zip_add_file(*writer, options.shared_library_path, name, alignment = 4096) return false;
    }

    if options.assets_path.count > 0 {
        prefix: string = "assets";
        owned_prefix: string;

        if options.assets_path_type == .SINGLE_DIRECTORY {
            owned_prefix = Build_String.path_join(prefix, Build_String.path_filename(Build_String.trim_right(options.assets_path, "/\\")));
            prefix = owned_prefix;
        }

        defer free(owned_prefix);
        if !android_build_add_tree(*writer, options.assets_path, prefix) return false;
    }

    zip_write_central_directory(*writer);
    bytes := builder_to_string(*writer.builder);

    defer free(bytes);
    if writer.builder.failed return false;

    return Build_File.write_entire_file(unsigned_path, bytes);
}

android_build_remove_tree :: (path: string) -> bool {
    success := true;
    delete_entry :: (info: *Build_Files.File_Visit_Info, success: *bool) {
        if info.had_error {
            success.* = false;
            return;
        }

        if info.is_directory && !info.is_symlink {
            if !android_build_remove_tree(info.full_name) success.* = false;
        } else if !Build_File.file_delete(info.full_name) success.* = false;
    }

    visited := Build_Files.visit_files(path, false, *success, delete_entry, visit_directories = true, follow_directory_symlinks = false);

    if !visited || !success return false;

    return Build_File.delete_directory(path);
}

android_build_handmade :: (options: Android_Build_Options, config: Android_Project_Config) -> bool, string {
    if !Build_File.make_directory_if_it_does_not_exist(options.intermediate_path, true) return false, "";

    ok, manifest := write_binary_app_manifest_to_memory(config);
    if !ok return false, "";

    defer free(manifest);
    unsigned := Build_String.path_join(options.intermediate_path, "handmade-unsigned.apk");
    signed := Build_String.path_join(options.intermediate_path, "handmade-signed.apk");

    defer free(unsigned);
    defer free(signed);
    if !android_build_package(options, config, "", manifest, unsigned) return false, "";

    key: Android_Build_Key;

    defer android_build_key_free(*key);

    if options.signing_key_source == .AUTO_GENERATE && !options.use_jks_keystore_in_handmade_mode {
        if !android_build_generated_direct_key(options, *key) return false, "";
    } else if !android_build_signing_key(options, *key) return false, "";

    signed_ok, bytes := android_build_sign_in_process(key.key, unsigned);
    if !signed_ok return false, "";

    defer free(bytes);
    if !Build_File.write_entire_file(signed, bytes) || !apk_verify(signed) return false, "";

    return android_build_output(options, signed);
}

// Signs `unsigned` with `key` by this module's own v2 signer, and returns the signed file's bytes.
android_build_sign_in_process :: (key: Tc_Android_Signing_Key, unsigned: string) -> bool, string {
    if key.kind == .JKS {
        if !Build_Files.file_exists(key.jks.keystore_path) return false, "";
        return apk_sign(unsigned, key.jks.keystore_path, key.jks.password);
    }

    certificate, certificate_ok := Build_File.read_entire_file(key.direct.certificate_path);
    if !certificate_ok return false, "";

    defer free(certificate);
    private_key, private_key_ok := Build_File.read_entire_file(key.direct.private_key_path);
    if !private_key_ok return false, "";

    defer {
        memset(private_key.data, 0, private_key.count);
        free(private_key);
    }

    return apk_sign2(unsigned, private_key, certificate);
}

// Is the key a build signs with, and the paths this build made for it, which it frees.
Android_Build_Key :: struct {
    key: Tc_Android_Signing_Key;
    owned: [2] string;
}

android_build_key_free :: (key: *Android_Build_Key) {
    for key.owned free(it);
    key.* = .{};
}

// The SDK's debug key, the generated JKS keystore, or the custom key, as `options.signing_key_source` says.
// The SDK debug keystore is looked up in `~/.android`, then in the SDK `options.sdk_path` or the one found by
// the environment.
android_build_signing_key :: (options: Android_Build_Options, key: *Android_Build_Key) -> bool {
    key.key = options.custom_signing_key;

    if options.signing_key_source == .SDK_DEFAULT_DEBUG {
        Build_System :: #import "System";
        home, found_home := Build_System.get_home_directory();
        path: string;

        if found_home path = Build_String.path_join(home, ".android/debug.keystore");

        if path.count == 0 || !Build_Files.file_exists(path) {
            free(path);
            sdk := copy_string(options.sdk_path);

            if sdk.count == 0 {
                free(sdk);
                found: bool;
                found, sdk = Tc_android_find_sdk_path();
                if !found return false;
            }

            defer free(sdk);
            path = Build_String.path_join(sdk, "debug.keystore");
        }

        key.owned[0] = path;
        key.key.kind = .JKS;
        key.key.jks.keystore_path = path;
        key.key.jks.alias = "androiddebugkey";
        key.key.jks.password = "android";
    } else if options.signing_key_source == .AUTO_GENERATE {
        path := Build_String.path_join(options.intermediate_path, "generated-signing-key.jks");

        key.owned[0] = path;
        key.key.kind = .JKS;
        key.key.jks.keystore_path = path;
        key.key.jks.alias = DEFAULT_KEYSTORE_ALIAS;
        key.key.jks.password = DEFAULT_KEYSTORE_PASSWORD;

        if !Build_Files.file_exists(path) {
            tool: string = "keytool";

            if options.java_bin_path.count > 0 {
                #if OS == .WINDOWS key.owned[1] = Build_String.path_join(options.java_bin_path, "keytool.exe");
                else key.owned[1] = Build_String.path_join(options.java_bin_path, "keytool");
                tool = key.owned[1];
            }

            subject := jks_distinguished_name("Jai Android", "Jai", "US");

            defer free(subject);
            if !jks_run_keytool(tool, path, key.key.jks.alias, key.key.jks.password, "EC", 0, subject, validity_days = 10000) || !Build_Files.file_exists(path) return false;
        }
    }

    return true;
}

// The certificate and private key DER files `generated-signing-key.certificate.der` and
// `generated-signing-key.private-key.der` in `options.intermediate_path`, made with `openssl` on first use.
android_build_generated_direct_key :: (options: Android_Build_Options, key: *Android_Build_Key) -> bool {
    certificate := Build_String.path_join(options.intermediate_path, "generated-signing-key.certificate.der");
    private_key := Build_String.path_join(options.intermediate_path, "generated-signing-key.private-key.der");

    key.owned[0] = certificate;
    key.owned[1] = private_key;
    key.key.kind = .ASN1_CERTIFICATE_AND_PRIVATE_KEY;
    key.key.direct.certificate_path = certificate;
    key.key.direct.private_key_path = private_key;

    if Build_Files.file_exists(certificate) && Build_Files.file_exists(private_key) return true;

    generated_ok, generated := android_generate_signing_key_direct(options.intermediate_path, "generated-signing-key");
    if !generated_ok return false;

    folder := Build_String.path_strip_filename(generated.direct.certificate_path);
    moved := Build_File.file_move(generated.direct.certificate_path, certificate) && Build_File.file_move(generated.direct.private_key_path, private_key);

    free(generated.direct.certificate_path);
    free(generated.direct.private_key_path);
    Build_File.delete_directory(folder);

    return moved;
}

android_build_command_line :: (options: Android_Build_Options, config: Android_Project_Config) -> bool, string {
    sdk := copy_string(options.sdk_path);
    if sdk.count == 0 {
        free(sdk);
        found: bool;
        found, sdk = Tc_android_find_sdk_path();
        if !found return false, "";
    }

    defer free(sdk);
    tools := android_build_tool_directory(sdk);

    defer free(tools);
    if tools.count == 0 return false, "";

    aapt := android_build_tool(tools, "aapt2");
    align := android_build_tool(tools, "zipalign");
    signer := android_build_tool(tools, "apksigner");

    defer free(aapt);
    defer free(align);
    defer free(signer);
    if !Build_Files.file_exists(aapt) || !Build_Files.file_exists(align) || !Build_Files.file_exists(signer) return false, "";

    platform := Build_String.path_join(sdk, tprint("platforms/android-%/android.jar", options.sdk_level));

    defer free(platform);
    if !Build_Files.file_exists(platform) || !Build_File.make_directory_if_it_does_not_exist(options.intermediate_path, true) return false, "";

    manifest_path := Build_String.path_join(config.project_path, "app/src/main/AndroidManifest.xml");

    defer free(manifest_path);

    if !Build_Files.file_exists(manifest_path) {
        if !generate_android_project(config) return false, "";
    }

    resources := Build_String.path_join(options.intermediate_path, "linked-resources");

    defer free(resources);
    // Remove previous resources before linking so a successful build cannot retain stale entries.
    if Build_Files.file_exists(resources) && !android_build_remove_tree(resources) return false, "";
    if !Build_File.make_directory_if_it_does_not_exist(resources, true) return false, "";
    if !android_build_process(string.[aapt, "link", "--manifest", manifest_path, "-I", platform, "--min-sdk-version", tprint("%", config.min_sdk_level), "--target-sdk-version", tprint("%", config.target_sdk_level), "--output-to-dir", "-o", resources], verbose = __no_gradle_build_be_verbose) return false, "";

    binary_manifest := Build_String.path_join(resources, "AndroidManifest.xml");

    defer free(binary_manifest);
    if !Build_Files.file_exists(binary_manifest) return false, "";

    unsigned := Build_String.path_join(options.intermediate_path, "command-line-unsigned.apk");
    aligned := Build_String.path_join(options.intermediate_path, "command-line-aligned.apk");
    signed := Build_String.path_join(options.intermediate_path, "command-line-signed.apk");

    defer free(unsigned);
    defer free(aligned);
    defer free(signed);
    if !android_build_package(options, config, resources, "", unsigned) return false, "";
    if Build_Files.file_exists(aligned) && !Build_File.file_delete(aligned) return false, "";
    if !android_build_process(string.[align, "-f", "-p", "4", unsigned, aligned], verbose = __no_gradle_build_be_verbose) || !Build_Files.file_exists(aligned) return false, "";
    if !android_build_sign_external(options, signer, aligned, signed) return false, "";

    return android_build_output(options, signed);
}

android_build_sign_external :: (options: Android_Build_Options, signer: string, aligned: string, signed: string) -> bool {
    key: Android_Build_Key;

    defer android_build_key_free(*key);

    if !android_build_signing_key(options, *key) return false;
    if Build_Files.file_exists(signed) && !Build_File.file_delete(signed) return false;

    if key.key.kind == .JKS {
        if !Build_Files.file_exists(key.key.jks.keystore_path) return false;
    } else if !Build_Files.file_exists(key.key.direct.private_key_path) || !Build_Files.file_exists(key.key.direct.certificate_path) return false;

    arguments := android_build_signer_arguments(signer, key.key, aligned, signed);

    defer array_free(arguments);
    result, output, errors, timed_out := android_run_with_password(arguments, ifx key.key.kind == .JKS then key.key.jks.password else "", verbose = __no_gradle_build_be_verbose);

    defer free(output);
    defer free(errors);
    if result.type != .EXITED || result.exit_code != 0 || timed_out || !Build_Files.file_exists(signed) return false;

    #if OS == .WINDOWS return android_build_process(string.["cmd.exe", "/c", signer, "verify", signed], verbose = __no_gradle_build_be_verbose);
    else return android_build_process(string.[signer, "verify", signed], verbose = __no_gradle_build_be_verbose);
}

// Returns the `apksigner sign` command line for `key`. A keystore password is named as
// `env:<ANDROID_KEYSTORE_PASSWORD_VARIABLE>` rather than written out; see [android_run_with_password].
android_build_signer_arguments :: (signer: string, key: Tc_Android_Signing_Key, aligned: string, signed: string) -> [..] string {
    arguments: [..] string;

    #if OS == .WINDOWS {
        array_add(*arguments, "cmd.exe");
        array_add(*arguments, "/c");
    }

    array_add(*arguments, signer);
    array_add(*arguments, "sign");

    if key.kind == .JKS {
        password := tprint("env:%", ANDROID_KEYSTORE_PASSWORD_VARIABLE);

        for word: string.["--ks", key.jks.keystore_path, "--ks-key-alias", key.jks.alias, "--ks-pass", password, "--key-pass", password] array_add(*arguments, word);
    } else {
        for word: string.["--key", key.direct.private_key_path, "--cert", key.direct.certificate_path] array_add(*arguments, word);
    }

    for word: string.["--out", signed, aligned] array_add(*arguments, word);

    return arguments;
}
