#scope_file
#import "Android/Toolchain";
#import "Basic";
#scope_export

#scope_export
// Runs `keytool` at `executable` to create the JKS store `keystore_path` holding one key, with `password` for
// both the store and the key. The password goes through the environment, never the command line; see
// [android_run_with_password]. `bits` is ignored for `EC`, which uses P-256. Logs an error and returns `false`
// when `keytool` fails.
jks_run_keytool :: (executable: string, keystore_path: string, alias: string, password: string, algorithm_name: string, bits: int, subject: string, validity_days: int) -> bool {
    arguments := jks_keytool_arguments(executable, keystore_path, alias, algorithm_name, bits, subject, validity_days);

    defer array_free(arguments);
    result, output, errors, timed_out := android_run_with_password(arguments, password);

    defer free(output);
    defer free(errors);

    if result.type != .EXITED || result.exit_code != 0 || timed_out {
        context.logger("Java keytool did not create the requested JKS store\n", context.logger_data, Log_Info.{ common_flags = .ERROR });
        return false;
    }

    return true;
}

// Returns the `keytool -genkeypair` command line for [jks_run_keytool]. The strings are borrowed, except the
// numbers, which are in temporary storage.
jks_keytool_arguments :: (executable: string, keystore_path: string, alias: string, algorithm_name: string, bits: int, subject: string, validity_days: int) -> [..] string {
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

// Returns the `-dname` text for a key: each value quoted, with quotes and backslashes escaped.
jks_distinguished_name :: (common_name: string, organization_name: string, country_code: string) -> string {
    builder: String_Builder;

    defer free_buffers(*builder);
    labels: [3] string = .["CN=", ",O=", ",C="];

    for value, i: string.[common_name, organization_name, country_code] {
        append(*builder, labels[i]);
        append(*builder, "\"");

        for byte: value {
            if byte == #char "\"" || byte == #char "\\" append(*builder, "\\");
            append(*builder, byte);
        }

        append(*builder, "\"");
    }

    return builder_to_string(*builder);
}
