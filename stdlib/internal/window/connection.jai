get_display :: () -> *X11.Display {
    if !X11.x_global_display {
        // Xlib requires this before the first display, including when Clipboard
        // later starts its independent selection-service connection/thread.
        initialized := X11.XInitThreads();
        if initialized == 0 return null;

        X11.x_global_display = X11.XOpenDisplay(null);

        // An X server under load, such as a shared Xvfb with many clients connecting at once,
        // sometimes refuses a connection that succeeds a moment later. Only the first attempt in
        // the process waits, so a machine with no display does not slow down every frame.
        retries := CONNECT_RETRIES;
        if connect_tried retries = 0;

        connect_tried = true;
        delay: s32 = CONNECT_RETRY_FIRST_MILLISECONDS;

        for 1..retries {
            if X11.x_global_display break;

            Basic.sleep_milliseconds(delay);
            delay *= 2;
            X11.x_global_display = X11.XOpenDisplay(null);
        }
    }

    return X11.x_global_display;
}

register_window :: (window: X11.Window, colormap: X11.Colormap) {
    Basic.array_add(*resources, Resource.{ window = window, colormap = colormap });
}

release_window :: (window: X11.Window) {
    // The id may go to another window later.
    CursorMode.release_cursor(window);

    for resource, index: resources if resource.window == window {
        if resource.colormap != 0 X11.XFreeColormap(X11.x_global_display, resource.colormap);
        Basic.array_unordered_remove_by_index(*resources, index);
        break;
    }

    for item, index: Link.session.windows if item == window {
        Basic.array_unordered_remove_by_index(*Link.session.windows, index);
        break;
    }
}

pointer_motion :: (window: X11.Window, x: s32, y: s32) -> int, int {
    for *resource: resources if resource.window == window {
        dx: int;
        dy: int;

        if resource.have_pointer {
            dx = cast(int) x - resource.x;
            dy = cast(int) y - resource.y;
        }

        resource.have_pointer = true;
        resource.x = x;
        resource.y = y;

        return dx, dy;
    }

    return 0, 0;
}

#scope_module
CONNECT_RETRIES :: 6;
CONNECT_RETRY_FIRST_MILLISECONDS :: 10;

X11 :: #import "X11";
Link :: #import "internal/window/x11-link";
Basic :: #import "Basic";
CursorMode :: #import "internal/input/cursor-mode";

Resource :: struct {
    window: X11.Window;
    colormap: X11.Colormap;
    x, y: s32;
    have_pointer: bool;
}

resources: [..] Resource;
connect_tried := false;
