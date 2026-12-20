// What the tree's and the tabs' context menus do to files: create, rename, move to the trash, copy a path, show it in the
// system's file manager and open a terminal there. Every procedure reports its outcome in the status line.

Fs :: #import "Extensions/File";
System :: #import "Extensions/System";

// What a prompt (the bar under the title) asks for.
Prompt_Mode :: enum u8 {
    DIALOG; // a path for the open and save dialogs' fallback
    NEW_FILE;
    NEW_FOLDER;
    RENAME;
}

// Remember the file or folder a menu or a prompt acts on. `ed.target_path` owns the copy.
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

// Open the prompt for a new file or folder in the target's folder (the project folder when there is no target).
begin_new_entry :: (ed: *Editor, directory: bool) {
    if !ed.target_path.count set_target(ed, ed.root, true);

    set(ed.prompt_mode, ifx directory then Prompt_Mode.NEW_FOLDER else .NEW_FILE);
    set_contents(*ed.quick_open_path, "");
    set(ed.quick_open_open, true);
}

// Open the prompt to rename the target.
begin_rename :: (ed: *Editor) {
    if !ed.target_path.count return;

    set(ed.prompt_mode, .RENAME);
    set_contents(*ed.quick_open_path, file_name_of(ed.target_path));
    set(ed.quick_open_open, true);
}

// Create the file or folder named in the prompt. A file opens in a tab.
create_entry :: (ed: *Editor, name: string, directory: bool) -> bool {
    if !valid_entry_name(name) {
        set_status(ed, "A name cannot be empty or hold a slash");
        return false;
    }

    folder := target_folder(ed);
    full := Fs.join(folder, name);

    if Fs.exists(full) {
        set_status(ed, tprint("% already exists", name));
        return false;
    }

    failure := ifx directory then Fs.make_dir(full, parents = true) else Fs.write_text(full, "");

    if Fs.failed(failure) {
        set_status(ed, tprint("Could not create %: %", name, Fs.describe(failure)));
        return false;
    }

    expand_to(ed, folder);
    mark_tree_dirty(ed);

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

// Rename the target to `name`, in its folder. Open documents follow.
rename_entry :: (ed: *Editor, name: string) -> bool {
    if !valid_entry_name(name) {
        set_status(ed, "A name cannot be empty or hold a slash");
        return false;
    }

    from := ed.target_path;
    to := Fs.join(parent_directory(from), name);

    if to == from return true;

    failure := Fs.move(from, to);

    if Fs.failed(failure) {
        set_status(ed, tprint("Could not rename %: %", file_name_of(from), Fs.describe(failure)));
        return false;
    }

    // A document inside a renamed folder moves with it.
    for doc: ed.docs {
        if doc.path == from change_document_path(ed, doc, to);
        else if Fs.is_within(doc.path, from) change_document_path(ed, doc, Fs.join(to, Fs.relative_to(doc.path, from)));
    }

    for *ed.expanded {
        if it.* == from || Fs.is_within(it.*, from) {
            replacement := ifx it.* == from then copy_string(to) else copy_string(Fs.join(to, Fs.relative_to(it.*, from)));

            free(it.data);
            it.* = replacement;
        }
    }

    bump(ed.expanded_rev);
    mark_tree_dirty(ed);
    set_status(ed, tprint("Renamed to %", name));

    return true;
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

    show_terminal(ed, folder);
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

// Show the terminal pane, starting a shell in `folder` when none is running and otherwise moving the running one there.
show_terminal :: (ed: *Editor, folder: string) {
    started := ensure_terminal(ed, folder);

    if ed.terminal_started && !started && folder.count {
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
