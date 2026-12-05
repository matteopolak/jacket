// The desktop pixel scale of a native window, for `Simp`, `Extensions/Desktop` and the window tests. Window sizes and input
// coordinates stay in the units the window system uses; this is only the metadata for UI and font sizing.

#if OS == .WINDOWS {
    // The scale of the monitor the window is on, relative to 96 DPI.
    get_pixel_scale :: (hwnd: Windows.HWND) -> float {
        if !hwnd return 1;
        return dpi_scale(cast(float) window_dpi(hwnd));
    }
}

#if OS == .LINUX {
    // The scale from `Xft.dpi` of the root `RESOURCE_MANAGER` property, or a rounded estimate from the screen size in
    // pixels and millimetres when that is missing.
    get_pixel_scale :: (win: Window) -> float {
        if win == None return 1;

        display := Connection.get_display();
        if !display return 1;

        // Read the root property rather than XResourceManagerString's connection-time
        // snapshot so xrdb changes are visible on the next query.
        resource := XInternAtom(display, "RESOURCE_MANAGER", 1);
        actual: Atom;
        format: s32;
        count, remaining: u64;
        bytes: *u8;

        if resource && XGetWindowProperty(display, XDefaultRootWindow(display), resource, 0, 16384, 0, XA_STRING, *actual, *format, *count, *remaining, *bytes) == 0 {
            defer if bytes XFree(bytes);

            if actual == XA_STRING && format == 8 && remaining == 0 {
                dpi := xft_dpi(string.{ cast(s64) count, bytes });
                if dpi > 0 return dpi_scale(dpi);
            }
        }

        attributes: XWindowAttributes;
        if XGetWindowAttributes(display, win, *attributes) == 0 return 1;

        millimeters := XWidthMMOfScreen(attributes.screen);
        if millimeters <= 0 return 1;

        dpi := cast(float) XWidthOfScreen(attributes.screen) * 25.4 / cast(float) millimeters;

        return dpi_scale(dpi, true);
    }
}

#if OS == .MACOS {
    // Device pixels per window coordinate unit: 2 on a Retina display, 1 elsewhere.
    get_pixel_scale :: (window: *ObjC.NSWindow) -> float {
        if !window return 1;
        return Cocoa.backing_scale(window);
    }
}

#scope_file
#load "dpi.jai";

#if OS == .WINDOWS {
    Windows :: #import "Windows";

    user32 :: #library,system "user32"; @native(external)
    window_dpi :: (window: Windows.HWND) -> u32 #foreign user32 "GetDpiForWindow";
}

#if OS == .LINUX {
    #import "X11";
    Connection :: #import "internal/window/connection";
}

#if OS == .MACOS {
    ObjC :: #import "Objective_C/AppKit";
    Cocoa :: #import "internal/window/cocoa";
}
