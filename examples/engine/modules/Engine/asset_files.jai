// Reading the files a game ships with. Natively they come from disk; in the browser there is no file
// system, so they are fetched from the page's asset folder (Extensions/Assets). Every loader asks
// here, so a game loads the same paths on both.
//
// ```jai,no_run
// bytes, ok := read_game_file("assets/wood.png");
// ```

// Whether the file at `path` is there and when it last changed. The browser cannot look at a file
// without fetching it, so it reports the file as there with no time, and the read says if it is not.
game_file_info :: (path: string) -> modified: Apollo_Time, found: bool {
    #if OS == .WASM {
        return .{}, true;
    } else {
        modified, _, found := File_Utilities.file_modtime_and_size(path);

        return modified, found;
    }
}

// The bytes of the file at `path`, allocated with the context's allocator (release them with
// `Basic.free(bytes.data)`), and whether it could be read. In the browser `path` must be relative and
// stay inside the asset folder.
read_game_file :: (path: string) -> bytes: string, ok: bool {
    #if OS == .WASM {
        bytes, ok := Web_Assets.load_asset(path);

        return cast(string) bytes, ok;
    } else {
        return File.read_entire_file(path);
    }
}

// Writes `text` to the file at `path`, replacing it whole: the text goes to a new file beside it, which then takes its
// name, so a crash or a full disk leaves the old file as it was. False if the file cannot be written.
write_game_file :: (path: string, text: string) -> bool {
    return !Fs.failed(Fs.write_text(path, text));
}

// A glTF resolver for the files a model names beside itself: `user` points to the model's folder, a
// string. The browser has no `gltf_local_resolve`, so this fetches `uri` under the folder.
#if OS == .WASM {
    gltf_fetch_resolve :: (user: *void, uri: string, limit: s64) -> string, bool {
        if !user || !uri.count return "", false;

        folder := (cast(*string) user).*;
        bytes, ok := read_game_file(ifx folder.count then tprint("%/%", folder, uri) else uri);

        if !ok || bytes.count > limit {
            if ok Basic.free(bytes.data);

            return "", false;
        }

        return bytes, true;
    }
}

#scope_file

Basic :: #import "Basic";
File :: #import "File";
Fs :: #import "Extensions/File";
File_Utilities :: #import "File_Utilities";
Web_Assets :: #import "Extensions/Assets";
