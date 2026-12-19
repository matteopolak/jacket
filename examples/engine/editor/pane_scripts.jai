// The Scripts pane: the project's build state, Rebuild (Ctrl+R) and New Script, the script
// components this program has with their files, the new script waiting to be added, and the last
// build's errors with their file and line.

// A short sentence for the build state.
script_state_text :: (ed: *Editor) -> string {
    s := *ed.scripts;

    if s.hot.enabled && s.state != .FAILED return hot_status_text(ed);

    if s.state == {
        case .NO_PROJECT; return "No project: start the editor with --project <folder>";
        case .NO_SCRIPTS; return "No scripts yet";
        case .UP_TO_DATE; return tprint("Up to date · % script component%", script_count(ed), ifx script_count(ed) == 1 then "" else "s");
        case .OUT_OF_DATE; return "Scripts changed: rebuild to use them (Ctrl+R)";
        case .BUILDING; return "Building…";
        case .FAILED; return tprint("Build failed: % error%", s.errors.count, ifx s.errors.count == 1 then "" else "s");
    }

    return "";
}

// How many script components this program has.
script_count :: (ed: *Editor) -> int {
    scripts := cast(*Scripts) find_service(ed.game, "scripts");
    return ifx scripts then scripts.list.count else 0;
}

// Builds the Scripts pane.
build_scripts_pane :: (ed: *Editor) {
    for scroll(.{ grow = 1 }) {
        for column(.{ gap = 8, padding = 8 }) {
            for section_card() {
                section_header("Scripts", .SCRIPT, TINT_SCRIPT);

                for section_body() {
                    for row(.{ gap = 8, align = .CENTER }) {
                        state := widget(.LEAF, .CUSTOM, .{ width = 8, height = 8 });
                        state.paint_data = ed;
                        state.paint = (ui: *UI_State, node: *Node) {
                            ed := cast(*Editor) node.paint_data;

                            get(ed.structure_signal);
                            t := theme();
                            color := t.text_muted;

                            if ed.scripts.state == .UP_TO_DATE color = t.success;
                            if ed.scripts.state == .OUT_OF_DATE || ed.scripts.state == .BUILDING color = t.warning;
                            if ed.scripts.state == .FAILED color = t.error;

                            draw_circle(ui, .{ node.rect.x + 4, node.rect.y + 4 }, 4, color);
                        };

                        label(ed, (ed: *Editor) -> string {
                            get(ed.structure_signal);
                            return script_state_text(ed);
                        }, .{ grow = 1 });
                    }

                    label(ed, (ed: *Editor) -> string {
                        get(ed.structure_signal);
                        return ifx ed.scripts.project.count then tprint("%/scripts", ed.scripts.project) else "";
                    }, .{ muted = true, size = small_size() });

                    for row(.{ gap = 8 }) {
                        button("Rebuild", .{ icon = .REFRESH, tooltip = "Compile the editor with the project's scripts and reload (Ctrl+R)", on_click = handler(ed, (ed: *Editor) {
                            start_script_build(ed);
                        }) });
                        button("New Script…", .{ icon = .PLUS, tooltip = "Write a new script component from a template", on_click = handler(ed, ask_script_name) });
                    }
                }
            }

            show(ed, (ed: *Editor) -> bool {
                get(ed.structure_signal);
                return pending_script(ed) != null;
            }, (ed: *Editor) {
                for section_card() {
                    section_header("New Script Ready", .ADD_COMPONENT, TINT_SCRIPT);

                    for section_body() {
                        label(ed, (ed: *Editor) -> string {
                            get(ed.structure_signal);
                            e := selected_entity(ed);
                            if !is_valid(e) return tprint("Select an entity to add % to it.", ed.scripts.pending);
                            return tprint("Add % to %?", ed.scripts.pending, display_name(*ed.game.world, e));
                        }, .{ muted = true });

                        for row(.{ gap = 8 }) {
                            button("Add Component", .{ variant = .PRIMARY, icon = .ADD_COMPONENT, on_click = handler(ed, (ed: *Editor) {
                                add_pending_script(ed);
                            }) });
                            button("Not Now", .{ variant = .SUBTLE, on_click = handler(ed, (ed: *Editor) {
                                Basic.free(ed.scripts.pending.data);
                                ed.scripts.pending = "";
                                bump_structure(ed);
                            }) });
                        }
                    }
                }
            });

            for section_card() {
                section_header("Components", .SCRIPT, TINT_SCRIPT);

                for section_body() {
                    each(ed, (ed: *Editor) -> int {
                        get(ed.structure_signal);
                        return script_count(ed);
                    }, (ed: *Editor, item: *Each_Item) {
                        index := get(item.index);
                        scripts := cast(*Scripts) find_service(ed.game, "scripts");
                        script := *scripts.list[index];

                        for row(.{ gap = 8, align = .CENTER }) {
                            icon(.SCRIPT, .{ size = theme().icon_size + 1, color = TINT_SCRIPT });
                            label(script.name, .{ grow = 1 });
                            label(script_procedures_text(script), .{ muted = true, size = small_size() });
                            label(tprint("%:%", script.file, script.line), .{ muted = true, size = small_size(), font = .MONO });
                        }
                    });
                }
            }

            show(ed, (ed: *Editor) -> bool {
                get(ed.structure_signal);
                return ed.scripts.errors.count > 0 && ed.scripts.state == .FAILED;
            }, (ed: *Editor) {
                for section_card() {
                    section_header("Errors", .ERROR, theme().error);

                    for section_body() {
                        each(ed, (ed: *Editor) -> int {
                            get(ed.structure_signal);
                            return ed.scripts.errors.count;
                        }, (ed: *Editor, index: int) -> u64 {
                            // A new build's errors are new rows, even where the count is the same.
                            return ((cast(u64) ed.scripts.errors_rev) << 32) | cast(u64) index;
                        }, (ed: *Editor, item: *Each_Item) {
                            index := get(item.index);
                            if index >= ed.scripts.errors.count return;
                            label(script_error_text(ed.scripts.errors[index]), .{ font = .MONO, size = small_size(), color = theme().error });
                        });
                    }
                }
            });
        }
    }
}

// Which of `start` and `update` a script has, and whether it runs in the edit view.
script_procedures_text :: (script: *Script_Info) -> string {
    parts: [..] string;
    parts.allocator = temp;

    if script.start array_add(*parts, "start");
    if script.update array_add(*parts, "update");
    if script.edit_mode array_add(*parts, "edit mode");
    if !parts.count return "data only";

    return join(..parts, separator = " · ",, temp);
}
