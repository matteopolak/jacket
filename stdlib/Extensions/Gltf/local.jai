#if OS != .WASM {
    // Pass the asset's folder as user data, pointing to a string. Resolves only contained files.
    //
    // ```jai,no_run,skip_on(wasm)
    // folder := "assets"; // contains the .bin and image files the glTF names
    // resolver := Gltf_Resolver.{ gltf_local_resolve, *folder };
    // asset, error := gltf_load("{\"asset\":{\"version\":\"2.0\"}}", resolver);
    // assert(error.kind == .NONE);
    // gltf_free(*asset);
    // ```
    gltf_local_resolve :: (user: *void, uri: string, limit: s64) -> string, bool {
        if !user || limit < 0 || !uri.count return "", false;

        // Decode URI escapes before containment checks, including encoded path separators.
        decoded: String_Builder;
        i: s64;

        while i < uri.count {
            c := uri[i];
            if c == #char "%" {
                if i + 2 >= uri.count {
                    free_buffers(*decoded);
                    return "", false;
                }

                high := hex_digit(uri[i + 1]);
                low := hex_digit(uri[i + 2]);

                if high < 0 || low < 0 {
                    free_buffers(*decoded);
                    return "", false;
                }

                c = cast(u8) (high * 16 + low);
                i += 2;
            }

            if c == 0 || c == #char "\\" || c == #char ":" || c == #char "?" || c == #char "#" {
                free_buffers(*decoded);
                return "", false;
            }

            append(*decoded, string.{ 1, *c });
            i += 1;
        }

        name := builder_to_string(*decoded);

        defer free(name);
        if begins_with(name, "/") return "", false;

        folder := (cast(*string) user).*;
        base, ok := File.get_absolute_path(folder);

        if !ok return "", false;

        defer free(base);
        file: File.File;

        #if OS == .WINDOWS {
            path, valid := File.get_absolute_path(tprint("%/%", base, name));
            if !valid return "", false;

            defer free(path);
            opened: bool;
            file, opened = File.file_open(path);
            if !opened return "", false;

            canonical := Files.final_path_of_handle(file.handle);

            defer free(canonical);

            // Compare final paths on both sides: the asset folder may be a link, a short name or spelled with other separators.
            root := Files.final_path_of(base);

            defer free(root);
            contained := false;

            if canonical.count && root.count {
                inside := tprint("%/", plain_path(root));
                contained = begins_with(plain_path(canonical), inside);
            }

            if !contained {
                File.file_close(*file);
                return "", false;
            }
        } else {
            // Anchor each lookup to an open directory; never follow links or parent components.
            cbase := to_c_string(base);

            defer free(cbase);
            descriptor := Posix_Api_Files.open(cbase, Posix_Api_Files.O_RDONLY | Posix_Api_Files.O_DIRECTORY | Posix_Api_Files.O_NOFOLLOW);
            if descriptor < 0 return "", false;

            start: s64;

            for end: 0..name.count {
                if end < name.count && name[end] != #char "/" continue;

                part := slice(name, start, end - start);

                start = end + 1;
                if part == "." || !part.count continue;

                if part == ".." {
                    _ := Posix_Api_Files.close(descriptor);
                    return "", false;
                }

                cname := to_c_string(part);
                flags: s32 = Posix_Api_Files.O_RDONLY | Posix_Api_Files.O_NOFOLLOW | Posix_Api_Files.O_NONBLOCK;

                if end < name.count flags |= Posix_Api_Files.O_DIRECTORY;

                next := Posix_Api_Files.openat(descriptor, cname, flags);

                free(cname);
                _ := Posix_Api_Files.close(descriptor);

                if next < 0 return "", false;

                descriptor = next;
            }

            file.handle = Posix_Api_Files.fdopen(descriptor, "rb");
            if !file.handle {
                _ := Posix_Api_Files.close(descriptor);
                return "", false;
            }
        }

        defer File.file_close(*file);

        size, sized := File.file_length(file);
        if !sized || size < 0 || size > limit return "", false;

        data := cast(*u8) alloc(size);
        read, count := File.file_read(file, data, size);

        if !read || count != size {
            free(data);
            return "", false;
        }

        return string.{ size, data }, true;
    }
}

#scope_module
#if OS != .WASM {
    File :: #import "File";
    #if OS == .WINDOWS Files :: #import "internal/files/windows-view";

    #if OS != .WINDOWS {
        Posix_Api_Files :: #import "internal/bindings/posix/files";
    }

    hex_digit :: (c: u8) -> s64 {
        if c >= #char "0" && c <= #char "9" return c - #char "0";
        if c >= #char "a" && c <= #char "f" return c - #char "a" + 10;
        if c >= #char "A" && c <= #char "F" return c - #char "A" + 10;
        return -1;
    }

    #if OS == .WINDOWS {
        // A final path from the file system as `/`-separated text without the `\\?\` prefix Windows adds, in temporary storage.
        plain_path :: (path: string) -> string {
            result: string;

            if begins_with(path, "\\\\?\\UNC\\") {
                result = tprint("\\\\%", slice(path, 8, path.count - 8));
            } else if begins_with(path, "\\\\?\\") {
                result = copy_temporary_string(slice(path, 4, path.count - 4));
            } else {
                result = copy_temporary_string(path);
            }

            for *result {
                if it.* == #char "\\" it.* = #char "/";
            }

            return result;
        }
    }
}
