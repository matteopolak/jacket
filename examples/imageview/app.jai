#import "Basic";
#import "Input";
#import "String";
#import "File";
#import "File_Utilities";
#import "Extensions/UI";
#import,dir "viewer";

// The model is plain data (the cache, the decoded picture, the view). What the window shows is
// bound to the signals below: the build procedure declares the widgets once, and a handler that
// changes the model sets the signal that says so. Only the labels, the canvas and the effects that
// read that signal run again.
Viewer :: struct {
    cache: Cache;
    picture: Picture;
    view: View; // the transform the canvas last drew, or the one the user set
    open_path: Text_Edit;
    export_path: Text_Edit;
    dragging: bool;
    last_x: float;
    last_y: float;
    gif_frame: s64;
    canvas: *Node;
    initial: string; // opened by `build`, once the signals exist

    grid: *Signal(bool);
    page: *Signal(s64);
    selected: *Signal(s64);
    fitting: *Signal(bool);
    paused: *Signal(bool);
    status: *Signal(string);
    folder_rev: *Signal(int); // the cache was replaced
    thumbs_rev: *Signal(int); // thumbnails were admitted
    picture_rev: *Signal(int); // another picture, or the picture changed shape
    frame_rev: *Signal(int); // the animation advanced
    view_rev: *Signal(int); // the user moved the view
}

PAGE_SIZE :: 24;

bump :: (s: *Signal(int)) {
    set(s, peek(s) + 1);
}

set_status :: (app: *Viewer, message: string) {
    set(app.status, message);
}

close_viewer :: (app: *Viewer) {
    free_cache(*app.cache);
    release_picture(*app.picture);
    free(*app.open_path);
    free(*app.export_path);
}

open_target :: (app: *Viewer, target: string) -> bool {
    if !file_exists(target) && !is_directory(target) {
        set_status(app, "File or folder does not exist");
        return false;
    }

    next: Cache;
    next.cap = app.cache.cap;
    if !open_folder(*next, target) {
        free_cache(*next);
        set_status(app, "Cannot read folder");
        return false;
    }

    free_cache(*app.cache);
    release_picture(*app.picture);
    app.cache = next;
    set(app.selected, -1);
    set(app.page, 0);
    set(app.grid, true);
    bump(app.folder_rev);
    bump(app.picture_rev);

    set_status(app, tprint("% images", app.cache.entries.count));

    if !is_directory(target) {
        chosen: s64 = -1;

        for app.cache.entries if path_filename(it.path) == path_filename(target) {
            chosen = it_index;
            break;
        }

        if chosen < 0 {
            array_add(*app.cache.entries, .{ path = copy_string(target) });
            chosen = app.cache.entries.count - 1;
        }

        select_image(app, chosen);
    }

    return true;
}

select_image :: (app: *Viewer, index: s64) {
    if index < 0 || index >= app.cache.entries.count return;

    release_picture(*app.picture);
    app.picture = decode_picture(app.cache.entries[index].path, true);
    app.gif_frame = 0;
    set(app.selected, index);
    set(app.grid, false);
    set(app.fitting, true);
    set(app.paused, false);
    bump(app.picture_rev);
    set_status(app, app.picture.error);
}

rotate_image :: (app: *Viewer) {
    if !app.picture.image.pixels.count return;

    turned := Image.rotate_90(app.picture.image);

    Image.free(*app.picture.image);
    app.picture.image = turned;
    // Rotation turns this into a still so animation cannot restore an unrotated frame.
    array_free(app.picture.frames);
    array_free(app.picture.delays);
    app.picture.frames = .{};
    app.picture.delays = .{};
    set(app.fitting, true);
    bump(app.picture_rev);
}

set_view :: (app: *Viewer, view: View) {
    app.view = view;
    bump(app.view_rev);
}

actual_size :: (app: *Viewer) {
    set_view(app, .{});
    set(app.fitting, false);
}

go_to_grid :: (app: *Viewer) {
    set(app.page, max(0, peek(app.selected) / PAGE_SIZE));
    set(app.grid, true);
}

export_current :: (app: *Viewer) {
    ok := export_picture(app.picture.image, contents(*app.export_path));
    set_status(app, ifx ok then "Exported" else "Export failed (choose .png or .jpg)");
}

open_typed :: (app: *Viewer) {
    open_target(app, contents(*app.open_path));
}

// The GIF timer: advance one frame, unless playback stopped since the timer was armed. Changing
// `frame_rev` re-runs the effect in `build`, which arms the next one.
tick :: (app: *Viewer) {
    if peek(app.paused) || peek(app.grid) || app.picture.delays.count <= 1 return;

    app.gif_frame = (app.gif_frame + 1) % app.picture.delays.count;
    bytes := app.picture.image.pixels.count;

    memcpy(app.picture.image.pixels.data, app.picture.frames.data + app.gif_frame * bytes, bytes);
    bump(app.frame_rev);
}

// An effect: it owns the timer it arms, so any change it reads cancels the timer and it re-arms.
animate :: (app: *Viewer) {
    get(app.picture_rev);
    get(app.frame_rev);

    if get(app.grid) || get(app.paused) || app.picture.delays.count <= 1 return;

    after(max(10, app.picture.delays[app.gif_frame]) / 1000.0, handler(app, tick));
}

// An effect: the visible page of thumbnails, loaded when the page, the folder or the mode changes.
load_page :: (app: *Viewer) {
    get(app.folder_rev);
    page := get(app.page);

    if !get(app.grid) return;

    load_thumbnails(*app.cache, page * PAGE_SIZE, PAGE_SIZE);
    bump(app.thumbs_rev);
}

info_line :: (app: *Viewer) -> string {
    get(app.picture_rev);
    index := get(app.selected);
    if index < 0 || index >= app.cache.entries.count return "";

    image := app.picture.image;

    return tprint("% | % x % | % | % bits/channel -> RGBA8 | % bytes | % frames", path_filename(app.cache.entries[index].path), image.width, image.height, app.picture.format, app.picture.bits, app.picture.file_bytes, max(1, app.picture.delays.count));
}

status_line :: (app: *Viewer) -> string {
    return get(app.status);
}

build :: (app: *Viewer) {
    app.grid = create_signal(true);
    app.page = create_signal(cast(s64) 0);
    app.selected = create_signal(cast(s64) -1);
    app.fitting = create_signal(true);
    app.paused = create_signal(false);
    app.status = create_signal("");
    app.folder_rev = create_signal(0);
    app.thumbs_rev = create_signal(0);
    app.picture_rev = create_signal(0);
    app.frame_rev = create_signal(0);
    app.view_rev = create_signal(0);

    if app.initial.count open_target(app, app.initial);

    for column(.{ grow = 1, gap = 6, padding = 8 }) {
        for row(.{ gap = 6, height = 32 }) {
            text_field(*app.open_path, .{ grow = 1, on_submit = handler(app, open_typed) });
            button("Open", .{ on_click = handler(app, open_typed) });
            button("Grid", .{ on_click = handler(app, go_to_grid) });
            button("Previous", .{ on_click = handler(app, (a: *Viewer) {
                select_image(a, max(0, peek(a.selected) - 1));
            }) });
            button("Next", .{ on_click = handler(app, (a: *Viewer) {
                select_image(a, peek(a.selected) + 1);
            }) });
            button("Fit", .{ on_click = handler(app, (a: *Viewer) {
                set(a.fitting, true);
            }) });
            button("1:1", .{ on_click = handler(app, actual_size) });
            button("Rotate", .{ on_click = handler(app, rotate_image) });
            button("Pause GIF", .{ on_click = handler(app, (a: *Viewer) {
                set(a.paused, !peek(a.paused));
            }) });
        }

        for row(.{ gap = 6, height = 30 }) {
            text_field(*app.export_path, .{ grow = 1, on_submit = handler(app, export_current) });
            button("Export as", .{ on_click = handler(app, export_current) });
            button("Page back", .{ on_click = handler(app, (a: *Viewer) {
                set(a.page, max(0, peek(a.page) - 1));
            }) });
            button("Page forward", .{ on_click = handler(app, (a: *Viewer) {
                set(a.page, min(max(0, (a.cache.entries.count - 1) / PAGE_SIZE), peek(a.page) + 1));
            }) });
        }

        show(app, (a: *Viewer) -> bool {
            return get(a.selected) >= 0;
        }, (a: *Viewer) {
            label_with(a, info_line);
        });

        label_with(app, status_line);

        node := widget(.LEAF, .CUSTOM, .{ grow = 1, min_height = 100 });

        set_label(node, "Images");
        node.pointer = true;
        node.focusable = true;
        node.paint = paint_canvas;
        node.paint_data = app;
        node.on_click = handler(app, canvas_click);
        node.on_input = .{ canvas_input, app };
        app.canvas = node;
    }

    create_effect(app, load_page);
    create_effect(app, animate);
}

canvas_click :: (app: *Viewer) {
    if !peek(app.grid) return;

    ui := context.ui;
    r := app.canvas.rect;
    col := cast(s64) ((ui.input.mouse_x - r.x) / max(1.0, r.w / 6));
    row := cast(s64) ((ui.input.mouse_y - r.y) / max(1.0, r.h / 4));

    select_image(app, peek(app.page) * PAGE_SIZE + row * 6 + col);
}

canvas_input :: (data: *void, ui: *UI_State, node: *Node, event: Input_Event) {
    app := cast(*Viewer) data;
    if peek(app.grid) && event.kind != .KEY return;

    if event.kind == {
        case .SCROLL;
            if event.dy == 0 return;

            r := node.rect;

            set(app.fitting, false);
            zoom_at(*app.view, ifx event.dy < 0 then 1.2 else 1.0 / 1.2, ui.input.mouse_x - r.x, ui.input.mouse_y - r.y);
            bump(app.view_rev);
        case .MOUSE_DOWN;
            app.dragging = true;
            app.last_x = ui.input.mouse_x;
            app.last_y = ui.input.mouse_y;
        case .MOUSE_MOVE;
            if !app.dragging return;

            set(app.fitting, false);
            app.view.x += event.x - app.last_x;
            app.view.y += event.y - app.last_y;
            app.last_x = event.x;
            app.last_y = event.y;
            bump(app.view_rev);
        case .MOUSE_UP;
            app.dragging = false;
        case .KEY;
            if event.key == .ARROW_RIGHT select_image(app, peek(app.selected) + 1);
            if event.key == .ARROW_LEFT select_image(app, peek(app.selected) - 1);
            if event.key == .ESCAPE set(app.grid, true);
            if event.key == cast(Key_Code) #char "R" rotate_image(app);
            if event.key == cast(Key_Code) #char "F" set(app.fitting, true);
            if event.key == cast(Key_Code) #char "1" actual_size(app);
        case;
            // The canvas ignores text and composition input, and focus loss.
    }
}

// Runs with tracking on: the signals it reads are what repaint the canvas.
paint_canvas :: (ui: *UI_State, node: *Node) {
    app := cast(*Viewer) node.paint_data;
    r := node.rect;

    grid := get(app.grid);
    page := get(app.page);
    fitting := get(app.fitting);

    get(app.thumbs_rev);
    get(app.picture_rev);
    get(app.frame_rev);
    get(app.view_rev);

    push_clip(ui, r);
    defer pop_clip(ui);
    draw_rect(ui, r, rgb(28, 30, 36));

    if grid {
        for i: 0..PAGE_SIZE - 1 {
            index := page * PAGE_SIZE + i;
            if index >= app.cache.entries.count break;

            entry := *app.cache.entries[index];
            w := r.w / 6;
            h := r.h / 4;
            x := r.x + (i % 6) * w;
            tile_row := i / 6;
            y := r.y + tile_row * h;
            thumb := entry.thumb;

            if thumb.pixels.count {
                ratio := min(1.0, min((w - 12) / thumb.width, (h - 24) / thumb.height));
                draw_image(ui, .{ x + 6, y + 4, thumb.width * ratio, thumb.height * ratio }, thumb);
            }

            draw_text(ui, x + 6, y + h - 18, path_filename(entry.path), .{ size = 11, color = rgb(220, 220, 230) });
        }
    } else if app.picture.image.pixels.count {
        image := app.picture.image;
        if fitting app.view = fit_view(image.width, image.height, r.w, r.h);

        // Checkerboard makes alpha visible without flattening the source or exports.
        for y: 0..cast(int) (r.h / 16) for x : 0..cast(int) (r.w / 16) {
            c: u8 = ifx (x + y) % 2 == 0 then 60 else 85;
            draw_rect(ui, .{ r.x + x * 16, r.y + y * 16, 16, 16 }, rgb(c, c, c));
        }

        draw_image(ui, .{ r.x + app.view.x, r.y + app.view.y, image.width * app.view.zoom, image.height * app.view.zoom }, image);
    }
}
