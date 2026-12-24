// Native system cursors. Windows handles are borrowed shared cursors; macOS
// objects are retained explicitly and released by destroy. No private selectors.
// One shared borrowed-object identity is used by every UI module instance.
// No concrete NSCursor layout is supplied; never allocate/dereference.
NSCursor :: struct {}

create :: () -> (handles: [8] *void, success: bool, message: string) {
    #if OS == .WINDOWS {
        ids: [8] u64 = .[32512, 32649, 32648, 32644, 32645, 32646, 32642, 32643];
        for id, i: ids {
            handles[i] = Windows_Api.LoadCursorW(null, cast(*u16) id);
            if handles[i] == null return handles, false, "LoadCursorW failed for a native system cursor";
        }

        return handles, true, "";
    } else #if OS == .MACOS {
        if NSApplicationLoad() == 0 return handles, false, "AppKit initialization failed";

        cls := objc_getClass("NSCursor\0".data);
        if cls == null return handles, false, "AppKit NSCursor class is unavailable";

        names: [6] string = .["arrowCursor", "pointingHandCursor", "operationNotAllowedCursor", "resizeLeftRightCursor", "resizeUpDownCursor", "closedHandCursor"];
        for name, i: names {
            selector := selector_for(name);
            cursor := message_object(cls, selector);

            if cursor == null {
                destroy(handles);
                handles = .{};
                return handles, false, "AppKit returned a null system cursor";
            }

            handles[i] = objc_retain(cursor);
        }

        selector := selector_for("frameResizeCursorFromPosition:inDirections:");
        if message_bool(cls, selector_for("respondsToSelector:"), selector) == 0 {
            destroy(handles);
            handles = .{};
            return handles, false, "Native diagonal cursors require macOS 15; provide the documented cursor callback on earlier systems";
        }

        handles[6] = objc_retain(message_resize(cls, selector, 3, 3));
        handles[7] = objc_retain(message_resize(cls, selector, 9, 3));
        if handles[6] == null || handles[7] == null {
            destroy(handles);
            handles = .{};
            return handles, false, "AppKit returned a null diagonal cursor";
        }

        return handles, true, "";
    } else {
        return handles, false, "Native cursor creation is unavailable on this target; provide the documented cursor callback";
    }
}

destroy :: (handles: [8] *void) {
    #if OS == .MACOS for handle: handles if handle != null objc_release(handle);
    // Windows LoadCursorW returns shared system handles: DestroyCursor is forbidden.
}

set :: (handle: *void) -> (success: bool, message: string) {
    if handle == null return false, "Cannot set a null native cursor";

    #if OS == .WINDOWS {
        Windows_Api.SetCursor(handle);
        return true, "";
    } else #if OS == .MACOS {
        message_void(handle, selector_for("set"));
        return true, "";
    } else return false, "Native cursor updates require a caller callback on this target";
}

#scope_file
#import "Basic";

#if OS == .WINDOWS {
    Windows_Api :: #import "internal/bindings/windows-api/user";
} else #if OS == .MACOS {
    AppKit :: #import "Objective_C/AppKit";
    Objc :: #import "internal/objc-runtime";

    // NSApplicationLoad ensures AppKit is linked and initialized before class lookup.
    NSApplicationLoad :: AppKit.NSApplicationLoad;

    objc_getClass :: Objc.objc_getClass;
    sel_registerName :: Objc.sel_registerName;

    message_object :: (receiver: *void, selector: *void) -> *void #c_call {
        send := cast((receiver: *void, selector: *void) -> *void #c_call) Objc.objc_msgSend;
        return send(receiver, selector);
    }

    message_bool :: (receiver: *void, selector: *void, argument: *void) -> u8 #c_call {
        send := cast((receiver: *void, selector: *void, argument: *void) -> u8 #c_call) Objc.objc_msgSend;
        return send(receiver, selector, argument);
    }

    message_resize :: (receiver: *void, selector: *void, position: u64, directions: u64) -> *void #c_call {
        send := cast((receiver: *void, selector: *void, position: u64, directions: u64) -> *void #c_call) Objc.objc_msgSend;
        return send(receiver, selector, position, directions);
    }

    message_void :: (receiver: *void, selector: *void) #c_call {
        send := cast((receiver: *void, selector: *void) #c_call) Objc.objc_msgSend;
        send(receiver, selector);
    }

    // `retain` and `release` are messages of NSObject, which every cursor is.
    objc_retain :: (object: *void) -> *void {
        return message_object(object, selector_for("retain"));
    }

    objc_release :: (object: *void) {
        message_void(object, selector_for("release"));
    }

    selector_for :: (name: string) -> *void {
        c_name := to_c_string(name);
        defer free(c_name);
        return sel_registerName(c_name);
    }
}
