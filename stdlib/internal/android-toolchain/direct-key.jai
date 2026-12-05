#scope_file
#import "Android/Toolchain";
#import "Basic";
#scope_export

// Generates a self-signed certificate and a private key with the `openssl` found on `PATH`, and stores them
// as two DER files.
//
// A new folder `<key_name>-XXXXXX` is made below `out_path`. It receives `<key_name>.certificate.der` and
// `<key_name>.private-key.der` (unencrypted PKCS#8, mode 0600); the intermediate PEM and config files are
// deleted. The certificate is valid for 365 days and signed with SHA-256. `algorithm` is `.EC` (P-256) or `.RSA`
// (2048 bits); `key_size` has no effect. `key_name` must be non-empty and free of slashes, backslashes and NUL.
// Returns `true` and a key whose paths name the files. Returns `false` and an empty key for a rejected
// argument, a failing `openssl`, or a host other than macOS, Linux or Android, and deletes whatever it created.
android_generate_signing_key_direct :: (out_path: string, key_name: string, algorithm := Generated_Key_Algorithm.EC, key_size := 0, common_name := "Jai Android", organization_name := "Jai", country_code := "US") -> bool, Tc_Android_Signing_Key {
    if algorithm != .EC && algorithm != .RSA return false, .{};
    if key_name.count == 0 return false, .{};
    for byte: key_name if byte == 0 || byte == #char "/" || byte == #char "\\" return false, .{};

    #if OS == .MACOS || OS == .LINUX || OS == .ANDROID {
        if !Keygen_File.make_directory_if_it_does_not_exist(out_path, recursive = true) return false, .{};

        folder_template := Keygen_Str.join(out_path, "/", key_name, "-XXXXXX");

        defer free(folder_template);
        template_c := to_c_string(folder_template);

        defer free(template_c);
        if !c_mkdtemp(template_c) return false, .{};

        directory := copy_string(.{ count = folder_template.count, data = template_c });

        defer free(directory);
        certificate := Keygen_Str.join(directory, "/", key_name, ".certificate.der");
        private_key := Keygen_Str.join(directory, "/", key_name, ".private-key.der");
        openssl_config := Keygen_Str.join(directory, "/openssl.cnf");
        certificate_pem := Keygen_Str.join(directory, "/certificate.pem");
        key_pem := Keygen_Str.join(directory, "/private-key.pem");

        defer free(openssl_config);
        defer free(certificate_pem);
        defer free(key_pem);
        subject := openssl_subject(common_name, organization_name, country_code);

        defer free(subject);
        generated := Keygen_File.write_entire_file(openssl_config, "[req]\ndistinguished_name=subject\n[subject]\n");
        if generated {
            arguments: [..] string;

            defer array_free(arguments);
            for word: string.["openssl", "req", "-new", "-x509", "-nodes", "-utf8", "-sha256", "-days", "365", "-config", openssl_config, "-subj", subject, "-keyout", key_pem, "-out", certificate_pem, "-newkey"] array_add(*arguments, word);

            if algorithm == .EC {
                for word: string.["ec", "-pkeyopt", "ec_paramgen_curve:prime256v1"] array_add(*arguments, word);
            } else array_add(*arguments, "rsa:2048");

            generated = run_openssl(arguments);
        }

        if generated generated = run_openssl(string.["openssl", "pkcs8", "-topk8", "-nocrypt", "-in", key_pem, "-outform", "DER", "-out", private_key]);
        if generated generated = run_openssl(string.["openssl", "x509", "-in", certificate_pem, "-outform", "DER", "-out", certificate]);

        if generated {
            private_c := to_c_string(private_key);
            generated = c_chmod(private_c, 0x180) == 0;
            free(private_c);
        }

        cleaned := delete_existing_files(string.[openssl_config, certificate_pem, key_pem]);

        if generated && cleaned {
            key: Tc_Android_Signing_Key;
            key.kind = .ASN1_CERTIFICATE_AND_PRIVATE_KEY;
            key.direct.certificate_path = certificate;
            key.direct.private_key_path = private_key;

            return true, key;
        }

        outputs_removed := delete_existing_files(string.[certificate, private_key]);
        if !outputs_removed cleaned = false;

        directory_removed := Keygen_File.delete_directory(directory);
        if !directory_removed cleaned = false;
        if !cleaned context.logger("Direct signing-key cleanup failed\n", context.logger_data, Log_Info.{ common_flags = .ERROR });

        free(certificate);
        free(private_key);

        return false, .{};
    } else {
        context.logger("Direct signing-key generation needs a supported POSIX host backend\n", context.logger_data, Log_Info.{ common_flags = .ERROR });
        return false, .{};
    }
}

#scope_module
Keygen_File :: #import "File";

Keygen_Util :: #import "File_Utilities";

Keygen_Str :: #import "String";

Keygen_Proc :: #import "Process";

// Builds the `-subj` value, `/CN=.../O=.../C=...`, escaping slashes and backslashes in each value.
openssl_subject :: (common_name: string, organization_name: string, country_code: string) -> string {
    builder: String_Builder;

    defer free_buffers(*builder);
    prefixes: [3] string = .["/CN=", "/O=", "/C="];

    for value, i: string.[common_name, organization_name, country_code] {
        append(*builder, prefixes[i]);

        for byte: value {
            if byte == #char "/" || byte == #char "\\" append(*builder, "\\");
            append(*builder, byte);
        }
    }

    return builder_to_string(*builder);
}

// Deletes each of `paths` that exists. Returns false when any deletion fails; the rest are still tried.
delete_existing_files :: (paths: [] string) -> bool {
    all_removed := true;

    for path: paths {
        if !Keygen_Util.file_exists(path) continue;

        removed := Keygen_File.file_delete(path);
        if !removed all_removed = false;
    }

    return all_removed;
}

// Runs `openssl` with `arguments` and captures its output. Returns false, after logging the error text, unless
// it exits with status 0 within the time limit.
run_openssl :: (arguments: [] string) -> bool {
    result, output, errors, timed_out := Keygen_Proc.run_command(..arguments, capture_and_return_output = true);

    defer free(output);
    defer free(errors);
    if result.type == .EXITED && result.exit_code == 0 && !timed_out return true;

    context.logger("Native crypto key-generation command failed\n", context.logger_data, Log_Info.{ common_flags = .ERROR });
    if errors.count > 0 context.logger(errors, context.logger_data, Log_Info.{ common_flags = .ERROR });

    return false;
}

#scope_file
using #import "Basic";

#if OS == .MACOS || OS == .LINUX || OS == .ANDROID {
    keygen_libc :: #system_library "libc"; @native(external)
    c_mkdtemp :: (template: *u8) -> *u8 #foreign keygen_libc "mkdtemp";
    #if OS == .MACOS Chmod_Mode :: u16;
    else Chmod_Mode :: u32;
    c_chmod :: (path: *u8, mode: Chmod_Mode) -> s32 #foreign keygen_libc "chmod";
}
