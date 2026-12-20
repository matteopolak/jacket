// What the tree's and the tabs' context menus do to files: create, rename, move to the trash, copy a path, show it in the
// system's file manager and open a terminal there. Every procedure reports its outcome in the status line.

Fs :: #import "Extensions/File";
System :: #import "Extensions/System";

// What the name typed in the file tree is for.
Entry_Mode :: enum u8 {
    NONE;
    NEW_FILE;
    NEW_FOLDER;
    RENAME;
}

// Remember the file or folder a menu or a name entry acts on. `ed.target_path` owns the copy.
set_target :: (ed: *Editor, path: string, directory: bool) {
    free(ed.target_path.data);
    ed.target_path = copy_string(path);
    ed.target_directory = directory;
}

// The folder a new entry goes in when the target is `path`: the target itself when it is a folder, else its folder.
target_folder :: (ed: *Editor) -> string {
    if ed.target_directory return ed.target_path;

    return parent_directory(ed.target_path);
}

// Show a row in the file tree to type the name of a new file or folder in the target's folder (the project folder when
// there is no target). Enter creates it, Escape or a click elsewhere leaves it.
begin_new_entry :: (ed: *Editor, directory: bool) {
    if !ed.target_path.count set_target(ed, ed.root, true);

    start_entry_edit(ed, ifx directory then Entry_Mode.NEW_FOLDER else .NEW_FILE, target_folder(ed), "");
}

// Show the target's name in the file tree, to be typed over. A file's name is selected up to its extension.
begin_rename :: (ed: *Editor) {
    if !ed.target_path.count return;

    start_entry_edit(ed, .RENAME, parent_directory(ed.target_path), file_name_of(ed.target_path));
}

start_entry_edit :: (ed: *Editor, mode: Entry_Mode, folder: string, name: string) {
    ed.entry_mode = mode;
    free(ed.entry_folder.data);
    ed.entry_folder = copy_string(folder);
    ed.entry_key = hash_text(ifx mode == .RENAME then ed.target_path else folder, cast(u64) mode + 11);

    set_contents(*ed.entry_name, name);
    move_caret(*ed.entry_name, 0);

    stem := name.count;

    if mode == .RENAME && !ed.target_directory {
        dot := find_index_from_right(name, #char ".");
        if dot > 0 stem = dot;
    }

    move_caret(*ed.entry_name, stem, true);
    set(ed.entry_error, "");

    // The folder opens and the files pane shows it.
    expand_to(ed, folder);

    if !dock_is_open(ed.dock, "files") toggle_pane(ed, "files");
    else if !dock_selected(ed.dock, "files") dock_select(ed.dock, "files");

    mark_tree_dirty(ed);
    bump(ed.entry_rev);
}

// Stop typing a name: the row leaves the tree.
end_entry_edit :: (ed: *Editor) {
    if ed.entry_mode == .NONE return;

    ed.entry_mode = .NONE;
    set(ed.entry_error, "");
    mark_tree_dirty(ed);
}

// Enter in the name: create the entry, or rename the target. A name that cannot be used stays in the row, with the reason.
submit_entry_edit :: (ed: *Editor) {
    name := contents(*ed.entry_name);

    if ed.entry_mode == .RENAME rename_entry(ed, name);
    else if ed.entry_mode != .NONE create_entry(ed, name, ed.entry_mode == .NEW_FOLDER);
}

// Create the file or folder `name` in the entry's folder. A file opens in a tab. When it cannot be made the reason shows
// in the row.
create_entry :: (ed: *Editor, name: string, directory: bool) -> bool {
    if !valid_entry_name(name) {
        set(ed.entry_error, "A name cannot be empty or hold a slash");
        return false;
    }

    folder := ed.entry_folder;
    full := Fs.join(folder, name);

    if Fs.exists(full) {
        set(ed.entry_error, tprint("% already exists", name));
        return false;
    }

    failure := ifx directory then Fs.make_dir(full, parents = true) else Fs.write_text(full, "");

    if Fs.failed(failure) {
        set(ed.entry_error, tprint("Could not create %: %", name, Fs.describe(failure)));
        return false;
    }

    end_entry_edit(ed);
    expand_to(ed, folder);

    if !directory open_document(ed, full);

    set_status(ed, tprint("Created %", name));

    return true;
}

// Whether `name` can be one entry of a folder.
valid_entry_name :: (name: string) -> bool {
    if !name.count || name == "." || name == ".." return false;

    for name if it == #char "/" || it == #char "\\" return false;

    return true;
}

// Make sure the folders from the project folder down to `folder` are open in the tree.
expand_to :: (ed: *Editor, folder: string) {
    path := folder;

    while path.count > ed.root.count && Fs.is_within(path, ed.root) {
        if !is_expanded(ed, path) array_add(*ed.expanded, copy_string(path));

        path = parent_directory(path);
    }

    bump(ed.expanded_rev);
}

// Whether `a` and `b` are the same place, however they are spelled: a tab holds the canonical path of its file, and the
// target the path the tree was built from.
same_path :: (a: string, b: string) -> bool {
    relative, ok := Fs.relative_to(a, b);

    return ok && relative == ".";
}

// Rename the target to `name`, in its folder. Open documents follow. When it cannot be renamed the reason shows in the row.
rename_entry :: (ed: *Editor, name: string) -> bool {
    if !valid_entry_name(name) {
        set(ed.entry_error, "A name cannot be empty or hold a slash");
        return false;
    }

    from := ed.target_path;
    to := Fs.join(parent_directory(from), name);

    if to == from {
        end_entry_edit(ed);
        return true;
    }

    if Fs.exists(to) && compare_names(to, from) != 0 {
        set(ed.entry_error, tprint("% already exists", name));
        return false;
    }

    failure := ifx compare_names(to, from) == 0 then rename_case(from, to) else Fs.move(from, to);

    if Fs.failed(failure) {
        set(ed.entry_error, tprint("Could not rename %: %", file_name_of(from), Fs.describe(failure)));
        return false;
    }

    end_entry_edit(ed);

    // A document inside a renamed folder moves with it.
    for doc: ed.docs {
        if same_path(doc.path, from) change_document_path(ed, doc, to);
        else if Fs.is_within(doc.path, from) change_document_path(ed, doc, Fs.join(to, Fs.relative_to(doc.path, from)));
    }

    for *ed.expanded {
        if Fs.is_within(it.*, from) {
            replacement := ifx same_path(it.*, from) then copy_string(to) else copy_string(Fs.join(to, Fs.relative_to(it.*, from)));

            free(it.data);
            it.* = replacement;
        }
    }

    bump(ed.expanded_rev);
    mark_tree_dirty(ed);
    set_status(ed, tprint("Renamed to %", name));

    return true;
}

// Rename `from` to the same name in another case. Where the file system ignores case `to` is `from` itself, so it goes by
// way of a third name; where it does not, an existing `to` is another file and stays.
rename_case :: (from: string, to: string) -> Fs.Fs_Failure {
    between := tprint("%.renaming", from);
    failure := Fs.move(from, between);

    if Fs.failed(failure) return failure;

    failure = Fs.move(between, to);

    if Fs.failed(failure) Fs.move(between, from);

    return failure;
}

// Move the target to the trash. Open documents stay open: saving one puts the file back.
trash_entry :: (ed: *Editor) -> bool {
    failure := Fs.trash(ed.target_path, ed.trash_folder);

    if Fs.failed(failure) {
        set_status(ed, tprint("Could not move % to the trash: %", file_name_of(ed.target_path), Fs.describe(failure)));
        return false;
    }

    mark_tree_dirty(ed);
    set_status(ed, tprint("Moved % to the trash", file_name_of(ed.target_path)));

    return true;
}

// Put `text` on the clipboard.
copy_text :: (ed: *Editor, text: string, what: string) {
    if !ed.ui.hooks.clipboard_set {
        set_status(ed, "No clipboard");
        return;
    }

    ed.ui.hooks.clipboard_set(text);
    set_status(ed, tprint("Copied the % to the clipboard", what));
}

copy_target_path :: (ed: *Editor) {
    copy_text(ed, ed.target_path, "path");
}

copy_target_relative_path :: (ed: *Editor) {
    relative, inside := Fs.relative_to(ed.target_path, ed.root);

    copy_text(ed, ifx inside then relative else ed.target_path, "relative path");
}

// Show the target in Finder, Explorer or the file manager.
reveal_target :: (ed: *Editor) {
    path := ed.target_path;

    #if OS == .MACOS {
        result := System.run("open", "-R", path, timeout_ms = 5000);
    } else #if OS == .WINDOWS {
        result := System.run("explorer", tprint("/select,%", replace_slashes(path)), timeout_ms = 5000);
    } else {
        result := System.run("xdg-open", target_folder(ed), timeout_ms = 5000);
    }

    defer System.free_run(*result);

    // Explorer exits with 1 even when it worked.
    if result.status == .NOT_STARTED set_status(ed, "Could not start the file manager");
}

// Open the integrated terminal in the target's folder: a shell that is already running changes to it, and none starts one.
open_terminal_here :: (ed: *Editor) {
    folder := target_folder(ed);

    show_terminal(ed, folder, move = true);
}

// The shell the terminal runs: `$SHELL`, or `%COMSPEC%` on Windows.
terminal_shell :: () -> string {
    #if OS == .WINDOWS {
        shell := environment_variable("COMSPEC");

        return ifx shell.count then shell else "cmd.exe";
    } else {
        shell := environment_variable("SHELL");

        return ifx shell.count then shell else "/bin/sh";
    }
}

// Make sure a shell is running: start one in `folder` when there is none, or when the last one exited. Returns whether
// it was started now.
ensure_terminal :: (ed: *Editor, folder: string) -> bool {
    if ed.terminal_started && ed.terminal_ended {
        Term.close_session(*ed.terminal);
        ed.terminal_started = false;
    }

    if ed.terminal_started return false;

    ed.terminal_ended = false;

    if !Term.start_session(*ed.terminal, terminal_shell(), "", 80, 24, folder) {
        set_status(ed, "Could not start a terminal");
        return false;
    }

    ed.terminal_started = true;

    return true;
}

// Show the terminal pane, starting a shell in `folder` when none is running. With `move` a running shell is also told to
// change to it; without, nothing is typed into it, since a program may be reading.
show_terminal :: (ed: *Editor, folder: string, move := false) {
    started := ensure_terminal(ed, folder);

    if move && ed.terminal_started && !started && folder.count {
        #if OS == .WINDOWS Term.send_input(*ed.terminal, tprint("cd /d \"%\"\r", replace_slashes(folder)));
        else Term.send_input(*ed.terminal, tprint("cd '%'\r", replace_single_quotes(folder)));
    }

    show_panel(ed, "terminal");
}

// `text` for inside single quotes in a shell: each quote becomes close, escaped quote, reopen.
replace_single_quotes :: (text: string) -> string {
    b: String_Builder;
    b.allocator = temp;

    for text {
        if it == #char "'" append(*b, "'\\''");
        else append(*b, string.{ 1, *it });
    }

    return builder_to_string(*b,, temp);
}

replace_slashes :: (path: string) -> string {
    copy := copy_string(path,, temp);

    for *copy if it.* == #char "/" it.* = #char "\\";

    return copy;
}
