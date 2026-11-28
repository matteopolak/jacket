// Creates a JKS keystore with one new key pair by running Java's `keytool`.
//
// `java_bin_path` is the folder holding `keytool`. The key is valid for 365 days. `algorithm` and `key_size`
// (0 means the default) must be one of: RSA with 1024 (default), 2048, 4096, 8192 or 16384 bits; DSA with 1024
// (default), 2048 or 3072; EC (P-256) only with size 0. Returns `true` and a key naming the store, the alias
// and the password (copies that the caller frees), or `false` and an empty key when an argument is invalid,
// `keystore_path` already exists (the store is never updated), `keytool` fails or the store is empty. The
// password reaches `keytool` through the environment variable `JACKET_ANDROID_KEYSTORE_PASSWORD`, not its
// command line.
android_generate_jks_keystore :: (java_bin_path: string, keystore_path: string, key_alias := DEFAULT_KEYSTORE_ALIAS, key_password := DEFAULT_KEYSTORE_PASSWORD, algorithm := Android_Signing_Key_Signature_Algorithm.EC, key_size := 0, common_name := "Jai Android", organization_name := "Jai", country_code := "US") -> bool, Android_Signing_Key {
    bits := key_size;
    algorithm_name: string;

    if algorithm == .RSA {
        if bits == 0 bits = 1024;
        if bits != 1024 && bits != 2048 && bits != 4096 && bits != 8192 && bits != 16384 return false, .{};
        algorithm_name = "RSA";
    } else if algorithm == .DSA {
        if bits == 0 bits = 1024;
        if bits != 1024 && bits != 2048 && bits != 3072 return false, .{};
        algorithm_name = "DSA";
    } else if algorithm == .EC {
        if bits != 0 return false, .{};
        algorithm_name = "EC";
    } else return false, .{};

    if java_bin_path.count == 0 || keystore_path.count == 0 || key_alias.count == 0 return false, .{};
    // Do not open/update an existing credential store as a side effect of creation.
    if Jks_Files.file_exists(keystore_path) return false, .{};

    executable := Jks_Strings.join(java_bin_path, "/keytool");

    #if OS == .WINDOWS {
        old := executable;
        executable = Jks_Strings.join(executable, ".exe");
        free(old);
    }

    defer free(executable);
    subject := jks_distinguished_name(common_name, organization_name, country_code);

    defer free(subject);
    if !jks_run_keytool(executable, keystore_path, key_alias, key_password, algorithm_name, bits, subject, validity_days = 365) return false, .{};

    _, written_size, exists := Jks_Files.file_modtime_and_size(keystore_path);
    if !exists || written_size <= 0 {
        context.logger("Java keytool output is missing or empty\n", context.logger_data, Log_Info.{ common_flags = .ERROR });
        return false, .{};
    }

    key: Android_Signing_Key;
    key.kind = .JKS;
    key.jks.keystore_path = copy_string(keystore_path);
    key.jks.alias = copy_string(key_alias);
    key.jks.password = copy_string(key_password);

    return true, key;
}

#scope_module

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

#scope_file
using #import "Basic";
Jks_Files :: #import "File_Utilities";
Jks_Strings :: #import "String";
