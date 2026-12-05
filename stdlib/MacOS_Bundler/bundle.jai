#scope_module
// Creates `Contents/MacOS` and `Contents/Resources` inside `app_bundle_name`, with any missing parent folders,
// and returns both paths.
//
// Returns two empty strings if the folders can't be created; the failure is logged. On success the caller
// frees both strings.
make_app_bundle_subdirectories :: (app_bundle_name: string) -> macos_folder_path: string, resources_path: string {
    #if OS == .MACOS {
        macos := B.sprint("%/Contents/MacOS", app_bundle_name);
        resources := B.sprint("%/Contents/Resources", app_bundle_name);

        if execute(string.["/bin/mkdir", "-p", macos, resources]) return macos, resources;

        B.free(macos);
        B.free(resources);

        return "", "";
    } else {
        B.assert(false, "MacOS bundle filesystem operations require macOS");
        return "", "";
    }
}
#scope_export

// Builds the bundle for the executable at `app_exe_path` and returns the bundle folder and its
// `Contents/Resources` folder.
//
// `.app` is appended to `app_name` unless it already ends with it. The executable is copied into
// `Contents/MacOS`. A non-empty `resource_directory_to_copy` is copied into `Contents/Resources`: with
// `only_copy_subdirectories_and_files` its contents are copied directly, otherwise the folder itself is copied
// in. A non-empty `icon_file_path` becomes `Resources/Icon.icns`; an `.icns` file is copied as is and any
// other image goes through [make_icns]. With `write_plist`, `Contents/Info.plist` gets the keys
// `CFBundleExecutable`, `CFBundleName`, `CFBundlePackageType` and, when there is an icon, `CFBundleIconFile`.
//
// Relative paths are taken from the current directory. Returns two empty strings, after logging the failing
// tool, if `app_name` or `app_exe_path` is empty or any step fails; a partly built bundle is left on disk. On
// success the caller frees both strings.
// Sources: [@yanchith/editor, build.jai:289], [@colinbellino/chess-jai, first.jai:81], [@kevinw/jai-shooter, first.jai:91]
create_app_bundle :: (app_name: string, app_exe_path: string, icon_file_path: string, resource_directory_to_copy: string, only_copy_subdirectories_and_files: bool, write_plist: bool) -> app_bundle_dir: string, resources_path: string {
    #if OS == .MACOS {
        if app_name.count == 0 || app_exe_path.count == 0 {
            report("bundle requires an application name and executable path\n");
            return "", "";
        }

        bundle: string;
        if S.ends_with(app_name, ".app") bundle = B.copy_string(app_name);
        else bundle = B.sprint("%.app", app_name);

        macos, resources := make_app_bundle_subdirectories(bundle);
        complete := false;

        defer B.free(macos);

        defer {
            if !complete {
                B.free(bundle);
                B.free(resources);
            }
        }

        if macos.count == 0 return "", "";

        executable := tool_path(app_exe_path);

        defer B.free(executable);
        if !execute(string.["/bin/cp", "-p", executable, macos]) return "", "";

        if resource_directory_to_copy.count > 0 {
            source := tool_path(resource_directory_to_copy);

            defer B.free(source);

            if only_copy_subdirectories_and_files {
                contents := B.sprint("%/.", source);
                defer B.free(contents);
                if !execute(string.["/bin/cp", "-Rp", contents, resources]) return "", "";
            } else if !execute(string.["/bin/cp", "-Rp", source, resources]) return "", "";
        }

        if icon_file_path.count > 0 {
            target := B.sprint("%/Icon.icns", resources);

            defer B.free(target);

            if S.ends_with(icon_file_path, ".icns") {
                source := tool_path(icon_file_path);
                defer B.free(source);
                if !execute(string.["/bin/cp", "-p", source, target]) return "", "";
            } else if !make_icns(icon_file_path, target) return "", "";
        }

        if write_plist {
            builder: B.String_Builder;

            defer B.free_buffers(*builder);
            List.open_document(*builder);
            if !List.write_entry(*builder, "CFBundleExecutable", S.path_filename(app_exe_path)) return "", "";
            if !List.write_entry(*builder, "CFBundleName", S.path_filename(app_name)) return "", "";
            if !List.write_entry(*builder, "CFBundlePackageType", "APPL") return "", "";
            if icon_file_path.count > 0 && !List.write_entry(*builder, "CFBundleIconFile", "Icon.icns") return "", "";

            List.close_document(*builder);
            data := B.builder_to_string(*builder);

            defer B.free(data);
            path := B.sprint("%/Contents/Info.plist", bundle);

            defer B.free(path);

            if !F.write_entire_file(path, data) {
                report("bundle property-list write failed\n");
                return "", "";
            }
        }

        complete = true;

        return bundle, resources;
    } else {
        B.assert(false, "MacOS bundle filesystem operations require macOS");
        return "", "";
    }
}

#scope_module
// Converts the image at `input_path` into an `.icns` file at `output_path` and returns whether it succeeded.
//
// Renders the image at 16, 32, 128, 256 and 512 points, each at 1x and 2x, with `sips`, then packs them with
// `iconutil`. The work happens in a temporary folder beside `output_path`; if removing it fails the result is
// false even though the output was written. Failures are logged.
make_icns :: (input_path: string, output_path: string) -> bool {
    #if OS == .MACOS {
        pattern := B.sprint("%.work-XXXXXX", output_path);

        defer B.free(pattern);
        native := B.to_c_string(pattern);

        defer B.free(native);

        if !Posix_Api.mkdtemp(native) {
            report("icon conversion temporary directory creation failed\n");
            return false;
        }

        temporary := B.to_string(native, pattern.count);
        result := convert_icon(input_path, output_path, temporary);

        // Cleanup failure is observable failure even if the output was produced.
        if !execute(string.["/bin/rm", "-rf", temporary]) return false;

        return result;
    } else {
        B.assert(false, "MacOS icon conversion requires macOS");
        return false;
    }
}
#scope_export

#scope_file
B :: #import "Basic";
List :: #import "internal/macos-bundler/property-list";

#if OS == .MACOS {
    S :: #import "String";
    F :: #import "File";
    P :: #import "Process";
    Posix_Api :: #import "internal/bindings/posix-api";

    tool_path :: (path: string) -> string {
        if S.is_absolute_path(path) return B.copy_string(path);
        return B.sprint("./%", path);
    }

    report :: (message: string) {
        context.logger(message, context.logger_data, Log_Info.{ common_flags = .ERROR });
    }

    execute :: (args: [] string) -> bool {
        status, output, error, timed := P.run_command(..args, capture_and_return_output = true);

        defer B.free(output);
        defer B.free(error);
        if status.type == .EXITED && status.exit_code == 0 && !timed return true;

        report("bundle tool failed: ");
        report(args[0]);
        report("\n");
        if output.count > 0 report(output);
        if error.count > 0 report(error);

        return false;
    }

    convert_icon :: (input_path: string, output_path: string, temporary: string) -> bool {
        iconset := B.sprint("%/App.iconset", temporary);

        defer B.free(iconset);
        if !execute(string.["/bin/mkdir", "-p", iconset]) return false;

        input := tool_path(input_path);
        output := tool_path(output_path);

        defer B.free(input);
        defer B.free(output);

        for size: s64.[16, 32, 128, 256, 512] {
            for scale: s64.[1, 2] {
                filename: string;
                if scale == 1 filename = B.sprint("%/icon_%x%.png", iconset, size, size);
                else filename = B.sprint("%/icon_%x%@2x.png", iconset, size, size);

                defer B.free(filename);
                pixels := B.sprint("%", size * scale);

                defer B.free(pixels);
                if !execute(string.["/usr/bin/sips", "-z", pixels, pixels, input, "--out", filename]) return false;
            }
        }

        return execute(string.["/usr/bin/iconutil", "-c", "icns", iconset, "-o", output]);
    }
}
