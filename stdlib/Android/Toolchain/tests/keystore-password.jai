// test: skip_on(.WASM, .WINDOWS, reason = "runs shell scripts that stand in for keytool and the SDK's build tools")
// Keystore passwords reach `keytool` and `apksigner` through the environment, never their command lines.
#import "Basic";
#import "String";
#import "Extensions/Environment";
AT :: #import "Android/Toolchain";
F :: #import "File";
FU :: #import "File_Utilities";
P :: #import "Process";

// Each stand-in appends its arguments, in brackets, and the password variable it was given to `calls.log`.
RECORD :: #string SH
#!/bin/sh
log="$(dirname "$0")/calls.log"
printf '%s' "$(basename "$0")" >> "$log"
for a in "$@"; do printf ' [%s]' "$a" >> "$log"; done
printf '\nenv %s\n' "$JACKET_ANDROID_KEYSTORE_PASSWORD" >> "$log"
SH

KEYTOOL :: #string SH
while [ $# -gt 0 ]; do [ "$1" = -keystore ] && printf x > "$2"; shift; done
SH

AAPT2 :: #string SH
while [ $# -gt 0 ]; do [ "$1" = -o ] && mkdir -p "$2" && printf x > "$2/AndroidManifest.xml"; shift; done
SH

ZIPALIGN :: #string SH
cp "$4" "$5"
SH

APKSIGNER :: #string SH
[ "$1" = sign ] || exit 0
out=
while [ $# -gt 1 ]; do [ "$1" = --out ] && out="$2"; shift; done
cp "$1" "$out"
SH

tool :: (directory: string, name: string, body: string) {
    path := tprint("%/%", directory, name);

    assert(F.write_entire_file(path, join(RECORD, body)));
    assert(P.run_command("chmod", "+x", path).exit_code == 0);
}

calls :: (directory: string) -> string {
    text, ok := F.read_entire_file(tprint("%/calls.log", directory));

    assert(ok);
    return text;
}

main :: () {
    root := output_path("portable-tests/android-keystore-password");

    P.run_command("rm", "-rf", root);
    bin := tprint("%/bin", root);
    tools := tprint("%/sdk/build-tools/34.0.0", root);

    assert(F.make_directory_if_it_does_not_exist(bin, recursive = true));
    assert(F.make_directory_if_it_does_not_exist(tools, recursive = true));
    assert(F.make_directory_if_it_does_not_exist(tprint("%/sdk/platforms/android-34", root), recursive = true));
    assert(F.write_entire_file(tprint("%/sdk/platforms/android-34/android.jar", root), "jar"));

    // keytool
    tool(bin, "keytool", KEYTOOL);
    store := tprint("%/generated.jks", root);
    made, key := AT.android_generate_jks_keystore(bin, store, key_password = "first-secret");

    assert(made && FU.file_exists(store));
    log := calls(bin);

    assert(!contains(log, "first-secret ") && !contains(log, "[first-secret]"), log);
    assert(contains(log, "[-storepass:env] [JACKET_ANDROID_KEYSTORE_PASSWORD]"), log);
    assert(contains(log, "[-keypass:env] [JACKET_ANDROID_KEYSTORE_PASSWORD]"), log);
    assert(contains(log, "env first-secret\n"), log);
    assert(!has_environment_variable("JACKET_ANDROID_KEYSTORE_PASSWORD"));

    // apksigner, from the command-line mode
    tool(tools, "aapt2", AAPT2);
    tool(tools, "zipalign", ZIPALIGN);
    tool(tools, "apksigner", APKSIGNER);
    project := tprint("%/project", root);

    assert(F.make_directory_if_it_does_not_exist(tprint("%/app/src/main", project), recursive = true));
    assert(F.write_entire_file(tprint("%/app/src/main/AndroidManifest.xml", project), "<manifest/>"));
    config: AT.Android_Project_Config;
    config.project_path = project;
    options: AT.Android_Build_Options;
    options.mode = .COMMAND_LINE_TOOLS;
    options.sdk_path = tprint("%/sdk", root);
    options.sdk_level = 34;
    options.intermediate_path = tprint("%/build", root);
    options.signing_key_source = .CUSTOM;
    options.custom_signing_key = key;
    options.custom_signing_key.password = "second-secret";
    built, apk := AT.android_generate_apk_command_line_tools(options, config);

    assert(built && FU.file_exists(apk), "the command-line build failed");
    log = calls(tools);

    assert(!contains(log, "second-secret ") && !contains(log, "[second-secret]") && !contains(log, "pass:"), log);
    assert(contains(log, "[--ks-pass] [env:JACKET_ANDROID_KEYSTORE_PASSWORD] [--key-pass] [env:JACKET_ANDROID_KEYSTORE_PASSWORD]"), log);
    assert(contains(log, "env second-secret\n"), log);
    assert(!has_environment_variable("JACKET_ANDROID_KEYSTORE_PASSWORD"));
    print("ok\n");
}
