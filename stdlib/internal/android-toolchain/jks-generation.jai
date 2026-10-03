#scope_file
#import "Android/Toolchain";
#import "Basic";
#scope_export

#scope_export
// Runs the `keytool` at `executable` to create the JKS store `keystore_path` with one key. `password` protects
// both the store and the key and travels through the environment (see [run_with_keystore_password]), never the
// command line. `bits` is not used for `EC`, which always gets P-256. Returns `false` after a logged error
// when `keytool` fails.
run_keytool_genkeypair :: (executable: string, keystore_path: string, alias: string, password: string, algorithm_name: string, bits: int, subject: string, validity_days: int) -> bool {
    arguments := keytool_genkeypair_arguments(executable, keystore_path, alias, algorithm_name, bits, subject, validity_days);

    defer array_free(arguments);
    result, output, errors, timed_out := run_with_keystore_password(arguments, password);

    defer free(output);
    defer free(errors);

    if result.type != .EXITED || result.exit_code != 0 || timed_out {
        context.logger("Java keytool did not create the requested JKS store\n", context.logger_data, Log_Info.{ common_flags = .ERROR });
        return false;
    }

    return true;
}

// Builds the `keytool -genkeypair` command line that [run_keytool_genkeypair] runs. The strings are borrowed, except
// the numbers, which live in temporary storage.
keytool_genkeypair_arguments :: (executable: string, keystore_path: string, alias: string, algorithm_name: string, bits: int, subject: string, validity_days: int) -> [..] string {
    arguments: [..] string;

    for word: string.[executable, "-genkeypair", "-noprompt", "-storetype", "JKS", "-keystore", keystore_path, "-alias", alias, "-storepass:env", ANDROID_KEYSTORE_PASSWORD_VARIABLE, "-keypass:env", ANDROID_KEYSTORE_PASSWORD_VARIABLE, "-dname", subject, "-validity", tprint("%", validity_days), "-keyalg", algorithm_name] array_add(*arguments, word);

    if algorithm_name == "EC" {
        for word: string.["-groupname", "secp256r1"] array_add(*arguments, word);
    } else {
        array_add(*arguments, "-keysize");
        array_add(*arguments, tprint("%", bits));
    }

    return arguments;
} @TempAllocates(0)

DEFAULT_KEYSTORE_ALIAS :: "jaiiskewl";

DEFAULT_KEYSTORE_PASSWORD :: "password";

// Builds the `-dname` value for a key. Each value is quoted, with quotes and backslashes escaped.
keystore_subject_name :: (common_name: string, organization_name: string, country_code: string) -> string {
    builder: String_Builder;

    defer free_buffers(*builder);
    prefixes: [3] string = .["CN=", ",O=", ",C="];

    for value, i: string.[common_name, organization_name, country_code] {
        append(*builder, prefixes[i]);
        append(*builder, "\"");

        for byte: value {
            if byte == #char "\"" || byte == #char "\\" append(*builder, "\\");
            append(*builder, byte);
        }

        append(*builder, "\"");
    }

    return builder_to_string(*builder);
}
