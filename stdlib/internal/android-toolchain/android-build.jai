#scope_file
#import "Android/Toolchain";
#import "Basic";
#scope_export

#scope_module
Io :: #import "File";

Fs :: #import "File_Utilities";

Str :: #import "String";

Proc :: #import "Process";

run_succeeds :: (arguments: [] string, directory := "", verbose := false) -> bool {
    result, output, errors, timed_out := Proc.run_command(..arguments,
        working_directory = directory, capture_and_return_output = true, print_captured_output = verbose);

    defer free(output);
    defer free(errors);

    return result.type == .EXITED && result.exit_code == 0 && !timed_out;
}

deliver_apk :: (options: Android_Build_Options, source: string) -> bool, string {
    if !Fs.file_exists(source) return false, "";
    if options.output_path.count == 0 return true, copy_string(source);
    if options.output_apk_name.count == 0 || Str.path_filename(options.output_apk_name) != options.output_apk_name return false, "";
    if !Io.make_directory_if_it_does_not_exist(options.output_path, true) return false, "";

    name := options.output_apk_name;
    owned_name: string;

    if !Str.ends_with(name, ".apk") {
        owned_name = Str.join(name, ".apk");
        name = owned_name;
    }

    defer free(owned_name);
    destination := Str.path_join(options.output_path, name);
    if source != destination && !Fs.copy_file(source, destination) {
        free(destination);
        return false, "";
    }

    return true, destination;
}

build_via_gradle :: (options: Android_Build_Options, config: Android_Project_Config) -> bool, string {
    release := options.build_type == .RELEASE;

    if options.shared_library_path.count > 0 {
        if !supported_cpu(options.cpu_target) return false, "";

        suffix := tprint("app/src/main/jniLibs/%", get_android_project_jni_architecture_name(options.cpu_target));
        library_dir := Str.path_join(config.project_path, suffix);

        defer free(library_dir);
        if !Io.make_directory_if_it_does_not_exist(library_dir, true) return false, "";

        library := Str.path_join(library_dir, tprint("lib%.so", config.lib_name));

        defer free(library);
        if !Fs.copy_file(options.shared_library_path, library) return false, "";
    }

    if options.assets_path.count > 0 {
        assets := Str.path_join(config.project_path, "app/src/main/assets");

        defer free(assets);
        target := assets;
        owned_target: string;

        if options.assets_path_type == .SINGLE_DIRECTORY {
            owned_target = Str.path_join(assets, Str.path_filename(Str.trim_right(options.assets_path, "/\\")));
            target = owned_target;
        }

        defer free(owned_target);
        if !Fs.copy_directory(options.assets_path, target) return false, "";
    }

    if !gradle_run_task(config.project_path, ifx release then "assembleRelease" else "assembleDebug") return false, "";

    path := Str.path_join(config.project_path, ifx release then "app/build/outputs/apk/release/app-release.apk" else "app/build/outputs/apk/debug/app-debug.apk");

    defer free(path);

    // Gradle writes the APK to a fixed path per build type; deliver_apk checks it exists and copies it if an output path is set.
    return deliver_apk(options, path);
}

supported_cpu :: (cpu: CPU_Tag) -> bool {
    return cpu == .X64 || cpu == .ARM64;
}

newest_build_tools :: (sdk: string) -> string {
    root := Str.path_join(sdk, "build-tools");

    defer free(root);
    best: string;
    select :: (info: *Fs.File_Visit_Info, best: *string) {
        if !info.is_directory || info.had_error return;

        // Versions compare numerically, one dotted component at a time.
        if best.count == 0 || version_is_newer(info.short_name, Str.path_filename(best.*)) {
            free(best.*);
            best.* = copy_string(info.full_name);
        }
    }

    if !Fs.visit_files(root, false, *best, select, visit_files = false, visit_directories = true, follow_directory_symlinks = false) {
        free(best);
        return "";
    }

    return best;
}

// True when version string `left` is newer than `right`.
version_is_newer :: (left: string, right: string) -> bool {
    lpos: s64;
    rpos: s64;

    while lpos < left.count || rpos < right.count {
        lnum: s64;
        rnum: s64;

        while lpos < left.count && left[lpos] >= 48 && left[lpos] <= 57 {
            if lnum > 1000000 return false;
            lnum = lnum * 10 + cast(s64) left[lpos] - 48;
            lpos += 1;
        }

        while rpos < right.count && right[rpos] >= 48 && right[rpos] <= 57 {
            if rnum > 1000000 return true;
            rnum = rnum * 10 + cast(s64) right[rpos] - 48;
            rpos += 1;
        }

        if lnum != rnum return lnum > rnum;
        if lpos < left.count && left[lpos] != 46 return false;
        if rpos < right.count && right[rpos] != 46 return true;
        if lpos < left.count lpos += 1;
        if rpos < right.count rpos += 1;
    }

    return false;
}

tool_file :: (directory: string, name: string) -> string {
    #if OS == .WINDOWS {
        if name == "apksigner" return Str.path_join(directory, "apksigner.bat");
        return Str.path_join(directory, tprint("%.exe", name));
    } else return Str.path_join(directory, name);
}

archive_directory_tree :: (writer: *Archive_Builder, source: string, prefix: string) -> bool {
    root, valid := Io.get_absolute_path(source);
    if !valid return false;

    defer free(root);

    State :: struct {
        writer: *Archive_Builder;
        root: string;
        prefix: string;
        success := true;
    }

    state := State.{ writer = writer, root = root, prefix = prefix };

    add :: (info: *Fs.File_Visit_Info, state: *State) {
        if info.had_error {
            state.success = false;
            return;
        }

        if !state.success || info.is_directory return;

        relative := string.{ info.full_name.count - state.root.count - 1, info.full_name.data + state.root.count + 1 };
        name := Str.path_join(state.prefix, relative);

        defer free(name);
        for *byte: name if byte.* == 92 byte.* = 47;

        // The zip writer keeps this pointer until the central directory is written, so the name must outlive `name`.
        retained_name := copy_temporary_string(name);
        if !archive_add_disk_file(state.writer, info.full_name, retained_name) state.success = false;
    }

    visited := Fs.visit_files(root, true, *state, add, follow_directory_symlinks = false);

    return visited && state.success;
}

pack_unsigned_apk :: (options: Android_Build_Options, config: Android_Project_Config, resource_directory: string, manifest: string, unsigned_path: string) -> bool {
    writer: Archive_Builder;

    archive_builder_open(*writer, max_alignment = 4096);
    defer free_buffers(*writer.builder);

    if resource_directory.count > 0 {
        if !archive_directory_tree(*writer, resource_directory, "") return false;
    } else if !archive_add_bytes(*writer, manifest, "AndroidManifest.xml") return false;

    if options.shared_library_path.count > 0 {
        if !supported_cpu(options.cpu_target) || !Fs.file_exists(options.shared_library_path) return false;
        name := tprint("lib/%/lib%.so", get_android_project_jni_architecture_name(options.cpu_target), config.lib_name);
        if !archive_add_disk_file(*writer, options.shared_library_path, name, alignment = 4096) return false;
    }

    if options.assets_path.count > 0 {
        prefix: string = "assets";
        owned_prefix: string;

        if options.assets_path_type == .SINGLE_DIRECTORY {
            owned_prefix = Str.path_join(prefix, Str.path_filename(Str.trim_right(options.assets_path, "/\\")));
            prefix = owned_prefix;
        }

        defer free(owned_prefix);
        if !archive_directory_tree(*writer, options.assets_path, prefix) return false;
    }

    archive_finish(*writer);
    bytes := builder_to_string(*writer.builder);

    defer free(bytes);
    if writer.builder.failed return false;

    return Io.write_entire_file(unsigned_path, bytes);
}

remove_directory_tree :: (path: string) -> bool {
    success := true;
    delete_entry :: (info: *Fs.File_Visit_Info, success: *bool) {
        if info.had_error {
            success.* = false;
            return;
        }

        if info.is_directory && !info.is_symlink {
            if !remove_directory_tree(info.full_name) success.* = false;
        } else if !Io.file_delete(info.full_name) success.* = false;
    }

    visited := Fs.visit_files(path, false, *success, delete_entry, visit_directories = true, follow_directory_symlinks = false);

    if !visited || !success return false;

    return Io.delete_directory(path);
}

build_without_sdk_tools :: (options: Android_Build_Options, config: Android_Project_Config) -> bool, string {
    if !Io.make_directory_if_it_does_not_exist(options.intermediate_path, true) return false, "";

    ok, manifest := app_manifest_to_binary(config);
    if !ok return false, "";

    defer free(manifest);
    unsigned := Str.path_join(options.intermediate_path, "handmade-unsigned.apk");
    signed := Str.path_join(options.intermediate_path, "handmade-signed.apk");

    defer free(unsigned);
    defer free(signed);
    if !pack_unsigned_apk(options, config, "", manifest, unsigned) return false, "";

    key: Signing_Material;

    defer release_signing_material(*key);

    if options.signing_key_source == .AUTO_GENERATE && !options.use_jks_keystore_in_handmade_mode {
        if !resolve_generated_der_key(options, *key) return false, "";
    } else if !resolve_keytool_key(options, *key) return false, "";

    signed_ok, bytes := sign_with_own_signer(key.key, unsigned);
    if !signed_ok return false, "";

    defer free(bytes);
    if !Io.write_entire_file(signed, bytes) || !check_apk_signature(signed) return false, "";

    return deliver_apk(options, signed);
}

// Signs `unsigned` with the built-in v2 signer and returns the signed bytes.
sign_with_own_signer :: (key: Custom_Signing_Key, unsigned: string) -> bool, string {
    if key.kind == .JKS {
        if !Fs.file_exists(key.jks.keystore_path) return false, "";
        return sign_with_keystore(unsigned, key.jks.keystore_path, key.jks.password);
    }

    certificate, certificate_ok := Io.read_entire_file(key.direct.certificate_path);
    if !certificate_ok return false, "";

    defer free(certificate);
    private_key, private_key_ok := Io.read_entire_file(key.direct.private_key_path);
    if !private_key_ok return false, "";

    defer {
        memset(private_key.data, 0, private_key.count);
        free(private_key);
    }

    return sign_with_key_and_certificate(unsigned, private_key, certificate);
}

// The key a build signs with, plus the path strings allocated for it, which release_signing_material frees.
Signing_Material :: struct {
    key: Custom_Signing_Key;
    owned: [2] string;
}

release_signing_material :: (key: *Signing_Material) {
    for key.owned free(it);
    key.* = .{};
}

// Picks the key named by `options.signing_key_source`: the custom key, the SDK debug keystore, or a generated JKS keystore.
// The debug keystore is `~/.android/debug.keystore`, else `debug.keystore` in `options.sdk_path` (or the SDK found from the environment).
resolve_keytool_key :: (options: Android_Build_Options, key: *Signing_Material) -> bool {
    key.key = options.custom_signing_key;

    if options.signing_key_source == .SDK_DEFAULT_DEBUG {
        Sys :: #import "System";
        home, found_home := Sys.get_home_directory();
        path: string;

        if found_home path = Str.path_join(home, ".android/debug.keystore");

        if path.count == 0 || !Fs.file_exists(path) {
            free(path);
            sdk := copy_string(options.sdk_path);

            if sdk.count == 0 {
                free(sdk);
                found: bool;
                found, sdk = locate_sdk_directory();
                if !found return false;
            }

            defer free(sdk);
            path = Str.path_join(sdk, "debug.keystore");
        }

        key.owned[0] = path;
        key.key.kind = .JKS;
        key.key.jks.keystore_path = path;
        key.key.jks.alias = "androiddebugkey";
        key.key.jks.password = "android";
    } else if options.signing_key_source == .AUTO_GENERATE {
        path := Str.path_join(options.intermediate_path, "generated-signing-key.jks");

        key.owned[0] = path;
        key.key.kind = .JKS;
        key.key.jks.keystore_path = path;
        key.key.jks.alias = DEFAULT_KEYSTORE_ALIAS;
        key.key.jks.password = DEFAULT_KEYSTORE_PASSWORD;

        if !Fs.file_exists(path) {
            tool: string = "keytool";

            if options.java_bin_path.count > 0 {
                #if OS == .WINDOWS key.owned[1] = Str.path_join(options.java_bin_path, "keytool.exe");
                else key.owned[1] = Str.path_join(options.java_bin_path, "keytool");
                tool = key.owned[1];
            }

            subject := keystore_subject_name("Jai Android", "Jai", "US");

            defer free(subject);
            if !run_keytool_genkeypair(tool, path, key.key.jks.alias, key.key.jks.password, "EC", 0, subject, validity_days = 10000) || !Fs.file_exists(path) return false;
        }
    }

    return true;
}

// Uses `generated-signing-key.certificate.der` and `generated-signing-key.private-key.der` in `options.intermediate_path`,
// creating them with `openssl` when either is missing.
resolve_generated_der_key :: (options: Android_Build_Options, key: *Signing_Material) -> bool {
    certificate := Str.path_join(options.intermediate_path, "generated-signing-key.certificate.der");
    private_key := Str.path_join(options.intermediate_path, "generated-signing-key.private-key.der");

    key.owned[0] = certificate;
    key.owned[1] = private_key;
    key.key.kind = .ASN1_CERTIFICATE_AND_PRIVATE_KEY;
    key.key.direct.certificate_path = certificate;
    key.key.direct.private_key_path = private_key;

    if Fs.file_exists(certificate) && Fs.file_exists(private_key) return true;

    generated_ok, generated := create_signing_key_files(options.intermediate_path, "generated-signing-key");
    if !generated_ok return false;

    folder := Str.path_strip_filename(generated.direct.certificate_path);
    moved := Io.file_move(generated.direct.certificate_path, certificate) && Io.file_move(generated.direct.private_key_path, private_key);

    free(generated.direct.certificate_path);
    free(generated.direct.private_key_path);
    Io.delete_directory(folder);

    return moved;
}

build_via_sdk_tools :: (options: Android_Build_Options, config: Android_Project_Config) -> bool, string {
    sdk := copy_string(options.sdk_path);
    if sdk.count == 0 {
        free(sdk);
        found: bool;
        found, sdk = locate_sdk_directory();
        if !found return false, "";
    }

    defer free(sdk);
    tools := newest_build_tools(sdk);

    defer free(tools);
    if tools.count == 0 return false, "";

    aapt := tool_file(tools, "aapt2");
    align := tool_file(tools, "zipalign");
    signer := tool_file(tools, "apksigner");

    defer free(aapt);
    defer free(align);
    defer free(signer);
    if !Fs.file_exists(aapt) || !Fs.file_exists(align) || !Fs.file_exists(signer) return false, "";

    platform := Str.path_join(sdk, tprint("platforms/android-%/android.jar", options.sdk_level));

    defer free(platform);
    if !Fs.file_exists(platform) || !Io.make_directory_if_it_does_not_exist(options.intermediate_path, true) return false, "";

    manifest_path := Str.path_join(config.project_path, "app/src/main/AndroidManifest.xml");

    defer free(manifest_path);

    if !Fs.file_exists(manifest_path) {
        if !generate_android_project(config) return false, "";
    }

    resources := Str.path_join(options.intermediate_path, "linked-resources");

    defer free(resources);
    // Clear the output folder first so entries from an earlier link cannot survive.
    if Fs.file_exists(resources) && !remove_directory_tree(resources) return false, "";
    if !Io.make_directory_if_it_does_not_exist(resources, true) return false, "";
    if !run_succeeds(string.[aapt, "link", "--manifest", manifest_path, "-I", platform, "--min-sdk-version", tprint("%", config.min_sdk_level), "--target-sdk-version", tprint("%", config.target_sdk_level), "--output-to-dir", "-o", resources], verbose = __no_gradle_build_be_verbose) return false, "";

    binary_manifest := Str.path_join(resources, "AndroidManifest.xml");

    defer free(binary_manifest);
    if !Fs.file_exists(binary_manifest) return false, "";

    unsigned := Str.path_join(options.intermediate_path, "command-line-unsigned.apk");
    aligned := Str.path_join(options.intermediate_path, "command-line-aligned.apk");
    signed := Str.path_join(options.intermediate_path, "command-line-signed.apk");

    defer free(unsigned);
    defer free(aligned);
    defer free(signed);
    if !pack_unsigned_apk(options, config, resources, "", unsigned) return false, "";
    if Fs.file_exists(aligned) && !Io.file_delete(aligned) return false, "";
    if !run_succeeds(string.[align, "-f", "-p", "4", unsigned, aligned], verbose = __no_gradle_build_be_verbose) || !Fs.file_exists(aligned) return false, "";
    if !sign_with_apksigner(options, signer, aligned, signed) return false, "";

    return deliver_apk(options, signed);
}

sign_with_apksigner :: (options: Android_Build_Options, signer: string, aligned: string, signed: string) -> bool {
    key: Signing_Material;

    defer release_signing_material(*key);

    if !resolve_keytool_key(options, *key) return false;
    if Fs.file_exists(signed) && !Io.file_delete(signed) return false;

    if key.key.kind == .JKS {
        if !Fs.file_exists(key.key.jks.keystore_path) return false;
    } else if !Fs.file_exists(key.key.direct.private_key_path) || !Fs.file_exists(key.key.direct.certificate_path) return false;

    arguments := apksigner_arguments(signer, key.key, aligned, signed);

    defer array_free(arguments);
    result, output, errors, timed_out := run_with_keystore_password(arguments, ifx key.key.kind == .JKS then key.key.jks.password else "", verbose = __no_gradle_build_be_verbose);

    defer free(output);
    defer free(errors);
    if result.type != .EXITED || result.exit_code != 0 || timed_out || !Fs.file_exists(signed) return false;

    #if OS == .WINDOWS return run_succeeds(string.["cmd.exe", "/c", signer, "verify", signed], verbose = __no_gradle_build_be_verbose);
    else return run_succeeds(string.[signer, "verify", signed], verbose = __no_gradle_build_be_verbose);
}

// Builds the `apksigner sign` command line for `key`. A keystore password is passed as
// `env:<ANDROID_KEYSTORE_PASSWORD_VARIABLE>`, never as text; see [run_with_keystore_password].
apksigner_arguments :: (signer: string, key: Custom_Signing_Key, aligned: string, signed: string) -> [..] string {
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
