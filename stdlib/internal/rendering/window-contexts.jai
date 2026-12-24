prepare :: (window: WT.Window_Type, wanted_msaa: s32) -> s32 {
    if is_closed(window) return 0;

    existing := find(window);
    if existing return existing.samples;

    value: Context;
    value.window = window;

    #if OS == .MACOS {
        created, actual := GL.nsgl_create_context(3, 3, false, false, wanted_msaa);

        Basic.assert(created != null, "native NSOpenGL context creation failed");
        value.native = created;
        value.samples = actual;

        if shared_root != null {
            format := Cocoa.result_message(created, "pixelFormat", *void);
            allocated := Objc_Api.objc_alloc(Objc_Api.objc_getClass("NSOpenGLContext"));
            Init :: #type (receiver: *void, selector: Objc_Api.Selector, format: *void, shared: *void) -> *void #c_call;
            init := cast(Init) message;

            value.native = init(allocated, Objc_Api.selector("initWithFormat:shareContext:"), format, shared_root);
            Cocoa.release(created);
            Basic.assert(value.native != null, "native shared NSOpenGL context creation failed");
        }

        if shared_root == null shared_root = value.native;

        Cocoa.attach_render_context(window, value.native);
        Lifecycle.listen(close_window);
    } else #if OS == .LINUX {
        created, config, actual := GL.glx_create_context(window, 3, 3, false, false);

        Basic.assert(created != null, "native GLX context creation failed");
        value.native = created;
        value.samples = actual;

        if shared_root != null {
            Create :: #type (display: *X.Display, config: X.GLXFBConfig, shared: X.GLXContext, direct: s32, attributes: *s32) -> X.GLXContext #c_call;
            create := cast(Create) X.glXGetProcAddress("glXCreateContextAttribsARB");

            Basic.assert(create != null, "native GLX shared-context entry point is unavailable");
            attributes := s32.[0x2091, 3, 0x2092, 3, 0x9126, 1, 0];

            value.native = create(X.x_global_display, config, shared_root, 1, attributes.data);
            X.glXDestroyContext(X.x_global_display, created);
            Basic.assert(value.native != null, "native shared GLX context creation failed");
        }

        // The first context outlives its window, so that textures and shaders do too.
        if shared_root == null shared_root = value.native;

        Lifecycle.listen(close_window);
    } else #if OS == .WINDOWS {
        previous := Windows_Api.wglGetCurrentContext();
        previous_dc := Windows_Api.wglGetCurrentDC();

        Windows_Api.SetLastError(0);
        // Made without becoming current: each window's context is made current when it draws.
        created, dc, actual := NativeWGL.create(window, shared_root, 3, 3, false, false, wanted_msaa);

        error_after_cleanup := cast(u32) Windows_Api.GetLastError();

        if !created || !dc log_wgl_creation_failure(window, wanted_msaa, error_after_cleanup, previous, previous_dc);

        Basic.assert(created != null && dc != null, "native WGL context creation failed");
        Basic.assert(Windows_Api.wglGetCurrentContext() == previous && Windows_Api.wglGetCurrentDC() == previous_dc, "native WGL constructor did not restore the previous current context/DC");
        value.native = created;
        value.aux = dc;
        value.samples = actual;
        prepare_retirement_surface(*value);

        if shared_root == null {
            shared_root = created;
            shared_dc = value.retirement_dc;
        }

        Lifecycle.listen(close_window);
    } else {
        #assert false, "this rendering backend requires a native OpenGL context path";
    }

    if !contexts.allocator.proc contexts.allocator = context.default_allocator;

    Basic.array_add(*contexts, value);
    make_current(window);

    return value.samples;
}

Closing_Proc :: #type (window: WT.Window_Type, native_identity: *void);
on_closing: Closing_Proc;

// Selects the window's context. Returns false, selecting nothing, when the window has no context
// (never prepared, or already closed).
make_current :: (window: WT.Window_Type) -> bool {
    if is_closed(window) return false;

    found := find(window);
    if found == null return false;

    previous := current_native();
    desired := found.native;

    #if OS == .MACOS desired = Cocoa.result_message(found.native, "CGLContextObj", *void);
    fence: GL.GLsync;

    if previous != null && previous != desired && GL.gl.glFlush {
        if owned_native(previous) {
            Basic.assert(GL.gl.glFenceSync != null && GL.gl.glWaitSync != null && GL.gl.glDeleteSync != null, "shared contexts require native GPU synchronization");
            fence = GL.gl.glFenceSync(GL.GL_SYNC_GPU_COMMANDS_COMPLETE, 0);
            Basic.assert(fence != null, "shared-context fence allocation failed");
        }

        GL.gl.glFlush();
    }

    #if OS == .MACOS Cocoa.void_message(found.native, "makeCurrentContext");
    else #if OS == .LINUX {
        selected := X.glXMakeCurrent(X.x_global_display, window, found.native);
        Basic.assert(selected != 0, "GLX context selection failed");
    } else #if OS == .WINDOWS {
        dc := found.aux;
        if found.retiring dc = found.retirement_dc;
        select_wgl(dc, found.native, window, "select");
    }

    if fence != null {
        GL.gl.glWaitSync(fence, 0, 0xffffffffffffffff);
        GL.gl.glDeleteSync(fence);
    }

    return true;
}

// Whether the window is gone, so that nothing can be drawn into it or asked about it.
is_closed :: (window: WT.Window_Type) -> bool {
    #if OS == .LINUX return Connection.is_closed(window);
    else return false;
}

// Selects no window: what is drawn from here on goes nowhere, and textures stay usable.
select_none :: () {
    #if OS == .LINUX {
        if !shared_root return;

        selected := X.glXMakeCurrent(X.x_global_display, X.None, shared_root);

        Basic.assert(selected != 0, "GLX context selection failed");
        // A render target still bound here would take the drawing.
        if GL.gl.glBindFramebuffer GL.gl.glBindFramebuffer(GL.GL_FRAMEBUFFER, 0);
    }
}

// Does nothing for a window without a context.
update :: (window: WT.Window_Type) {
    found := find(window);
    if found == null return;
    #if OS == .MACOS Cocoa.void_message(found.native, "update");
}

// Presents the window's back buffer. Does nothing for a window without a context.
swap :: (window: WT.Window_Type, vsync: bool) {
    if !make_current(window) return;

    found := find(window);

    #if OS == .MACOS {
        interval: s32 = cast(s32) vsync;
        Set :: #type (receiver: *void, selector: Objc_Api.Selector, values: *s32, parameter: u64) #c_call;
        set := cast(Set) message;

        set(found.native, Objc_Api.selector("setValues:forParameter:"), *interval, 222);
        Cocoa.void_message(found.native, "flushBuffer");
    } else #if OS == .LINUX {
        Swap_Interval :: #type (display: *X.Display, window: X.GLXDrawable, interval: s32) #c_call;
        interval := cast(Swap_Interval) X.glXGetProcAddress("glXSwapIntervalEXT");
        if interval interval(X.x_global_display, window, cast(s32) vsync);
        X.glXSwapBuffers(X.x_global_display, window);
    } else #if OS == .WINDOWS {
        // The canonical loader rejects WGL's non-null failure sentinels. It runs once per context,
        // since resolving the whole table every frame costs more than the frame.
        if swap_loaded_for != found.native {
            GL.gl_load(*GL.gl);
            swap_loaded_for = found.native;
        }

        if GL.gl.wglSwapIntervalEXT {
            set := GL.gl.wglSwapIntervalEXT(cast(s32) vsync);
            Basic.assert(set != 0, "WGL swap interval failed");
        }

        swapped := Windows_Api.SwapBuffers(found.aux);

        Basic.assert(swapped != 0, "native window buffer swap failed");
    }
}

current_native :: () -> *void {
    #if OS == .MACOS return native_current_context();
    else #if OS == .LINUX return X.glXGetCurrentContext();
    else #if OS == .WINDOWS return Windows_Api.wglGetCurrentContext();
    else return null;
}

Selection :: struct {
    native: *void;
    display_or_dc: *void;
    #if OS == .LINUX drawable: X.GLXDrawable;
}

capture :: () -> Selection {
    value: Selection;
    value.native = current_native();

    #if OS == .LINUX {
        value.display_or_dc = current_display();
        value.drawable = current_drawable();
    }

    #if OS == .WINDOWS value.display_or_dc = Windows_Api.wglGetCurrentDC();

    return value;
}

restore :: (value: Selection) {
    #if OS == .MACOS {
        status := native_set_context(value.native);
        if status != 0 {
            context.logger("CGL context restoration failed\n", context.logger_data, Log_Info.{ common_flags = .ERROR });
            Basic.assert(false, "CGL context restoration failed");
        }
    }

    #if OS == .LINUX {
        restored := X.glXMakeCurrent(value.display_or_dc, value.drawable, value.native);
        if restored == 0 {
            context.logger("GLX context restoration failed\n", context.logger_data, Log_Info.{ common_flags = .ERROR });
            Basic.assert(false, "GLX context restoration failed");
        }
    }

    #if OS == .WINDOWS select_wgl(value.display_or_dc, value.native, null, "restore");
}

is_shared_native :: (native: *void) -> bool {
    return native != null && owned_native(native);
}

share_owner_selection :: () -> Selection {
    value: Selection;

    #if OS == .MACOS {
        Basic.assert(shared_root != null);
        value.native = Cocoa.result_message(shared_root, "CGLContextObj", *void);
    } else #if OS == .WINDOWS {
        Basic.assert(shared_root != null);
        value.native = shared_root;
        value.display_or_dc = shared_dc;
    } else #if OS == .LINUX {
        // Only names the share group: nothing that needs a drawable is selected from this.
        Basic.assert(shared_root != null);
        value.native = shared_root;
    } else {
        Basic.assert(false, "this backend has no detached share-owner context");
    }

    return value;
}

#scope_module
WT :: #import "Window_Type";
GL :: #import "GL";
#if OS == .WINDOWS NativeWGL :: #import "internal/bindings/wgl";
Basic :: #import "Basic";
Lifecycle :: #import "internal/window/lifecycle";

#if OS == .MACOS {
    Cocoa :: #import "internal/window/cocoa";
    Objc_Api :: #import "internal/bindings/objc-api";

    Mac :: #import "macOS";

    message :: Objc_Api.objc_msgSend;

    native_current_context :: () -> *void {
        return cast(*void) Mac.CGLGetCurrentContext();
    }

    native_set_context :: (native: *void) -> s32 {
        return cast(s32) Mac.CGLSetCurrentContext(cast(Mac.CGLContextObj) native);
    }
}

#if OS == .LINUX {
    X :: #import "X11";
    Link :: #import "internal/window/x11-link";
    Connection :: #import "internal/window/connection";

    current_display :: X.glXGetCurrentDisplay;
    current_drawable :: X.glXGetCurrentDrawable;
}

#if OS == .WINDOWS {
    Windows_Api :: #import "internal/bindings/windows-api/user";

    context_kernel32 :: #library,system "kernel32"; @native(external)

    select_wgl :: (dc: Windows_Api.HDC, native: Windows_Api.HGLRC, window: Windows_Api.HWND, stage: string) {
        previous := Windows_Api.wglGetCurrentContext();
        previous_dc := Windows_Api.wglGetCurrentDC();

        // Selecting what is already current changes nothing, and some drivers fail it.
        if native != null && previous == native && previous_dc == dc return;

        Windows_Api.SetLastError(0);
        if Windows_Api.wglMakeCurrent(dc, native) != 0 return;

        error := cast(u32) Windows_Api.GetLastError();
        report := Basic.sprint("WGL native failure: stage=%, error=%, window=%, context=%, dc=%, prior_context=%, prior_dc=%\n", stage, error, window, native, dc, previous, previous_dc);

        defer Basic.free(report);
        context.logger(report, context.logger_data, Log_Info.{ common_flags = .ERROR });
        Basic.assert(false, "WGL context selection failed");
    }

    prepare_retirement_surface :: (value: *Context) {
        // An actual native window/DC keeps the context drawable valid after
        // driver WM_DESTROY hooks retire the application's visible surface.
        // Copy the immutable pixel format exactly, including multisampling.
        bounds: Windows_Api.RECT;

        placed := Windows_Api.GetWindowRect(value.window, *bounds);

        Basic.assert(placed != 0, "retirement surface placement failed");
        name := u16.[83, 84, 65, 84, 73, 67, 0];

        value.retirement_window = Windows_Api.CreateWindowExW(0, name.data, null, 0, bounds.left, bounds.top, 1, 1, null, null, null, null);
        Basic.assert(value.retirement_window != null, "retirement native surface creation failed");
        value.retirement_dc = Windows_Api.GetDC(value.retirement_window);
        Basic.assert(value.retirement_dc != null, "retirement native DC acquisition failed");
        format := Windows_Api.GetPixelFormat(value.aux);
        descriptor: Windows_Api.PIXELFORMATDESCRIPTOR;

        described: s32;

        if format != 0 described = Windows_Api.DescribePixelFormat(value.aux, format, cast(u32) size_of(Windows_Api.PIXELFORMATDESCRIPTOR), *descriptor);

        Basic.assert(described != 0, "retirement pixel format query failed");
        installed := Windows_Api.SetPixelFormat(value.retirement_dc, format, *descriptor);

        Basic.assert(installed != 0, "retirement pixel format installation failed");
    }

    log_wgl_creation_failure :: (window: Windows_Api.HWND, samples: s32, error_after_cleanup: u32, previous: Windows_Api.HGLRC, previous_dc: Windows_Api.HDC) {
        report := Basic.sprint("WGL creation failed: requested=3.3 core, debug=false, MSAA=%, window=%, share=%, post_cleanup_error=%, prior_context=%, prior_dc=%, current_context=%, current_dc=%\n", samples, window, shared_root, error_after_cleanup, previous, previous_dc, Windows_Api.wglGetCurrentContext(), Windows_Api.wglGetCurrentDC());

        defer Basic.free(report);
        context.logger(report, context.logger_data, Log_Info.{ common_flags = .ERROR });
        // The binding's cleanup can replace GetLastError. Report that fact rather
        // than mislabelling this as the error at the failed native creation call.
        dc := Windows_Api.GetDC(window);
        if dc {
            format := Windows_Api.GetPixelFormat(dc);
            descriptor: Windows_Api.PIXELFORMATDESCRIPTOR;
            described := false;

            if format != 0 described = Windows_Api.DescribePixelFormat(dc, format, cast(u32) size_of(Windows_Api.PIXELFORMATDESCRIPTOR), *descriptor) != 0;

            detail: string;
            if described detail = Basic.sprint("WGL target surface: pixel_format=%, PFD_size=%, flags=%, RGBA_type=%, color_bits=%, alpha_bits=%, depth_bits=%, stencil_bits=%\n", format, size_of(Windows_Api.PIXELFORMATDESCRIPTOR), descriptor.dwFlags, descriptor.iPixelType, descriptor.cColorBits, descriptor.cAlphaBits, descriptor.cDepthBits, descriptor.cStencilBits);
            else detail = Basic.sprint("WGL target surface: pixel_format=%, descriptor unavailable, diagnostic_error=%\n", format, cast(u32) Windows_Api.GetLastError());

            defer Basic.free(detail);
            context.logger(detail, context.logger_data, Log_Info.{ common_flags = .ERROR });
            Windows_Api.SetLastError(0);
            style := Windows_Api.GetClassLongW(window, .GCL_STYLE);

            Basic.assert(style != 0 || cast(u32) Windows_Api.GetLastError() == 0, "WGL diagnostic window class query failed");

            if (style & (Windows_Api.CS_OWNDC | 0x40)) == 0 {
                released := Windows_Api.ReleaseDC(window, dc);
                Basic.assert(released != 0, "WGL diagnostic common DC release failed");
            }
        } else {
            context.logger("WGL target surface: GetDC failed during diagnostic capture\n", context.logger_data, Log_Info.{ common_flags = .ERROR });
        }
    }
}

Context :: struct {
    window: WT.Window_Type;
    native: *void;
    aux: *void;
    samples: s32;
    #if OS == .WINDOWS {
        retirement_window: Windows_Api.HWND;
        retirement_dc: Windows_Api.HDC;
        retiring: bool;
    }
}

contexts: [..] Context;
shared_root: *void;
#if OS == .WINDOWS swap_loaded_for: *void;
#if OS == .WINDOWS shared_dc: Windows_Api.HDC;

owned_native :: (native: *void) -> bool {
    #if OS == .MACOS {
        if shared_root && Cocoa.result_message(shared_root, "CGLContextObj", *void) == native return true;
        for value: contexts if Cocoa.result_message(value.native, "CGLContextObj", *void) == native return true;
    } else {
        if shared_root == native return true;
        for value: contexts if value.native == native return true;
    }

    return false;
}

close_window :: (window: WT.Window_Type) {
    #if OS == .LINUX {
        for value, index: contexts if value.window == window {
            previous := capture();

            if on_closing on_closing(window, value.native);
            if GL.gl.glFinish GL.gl.glFinish();

            if previous.native == value.native {
                select_none();
            } else restore(previous);

            if value.native != shared_root X.glXDestroyContext(X.x_global_display, value.native);

            Basic.array_unordered_remove_by_index(*contexts, index);

            return;
        }
    } else #if OS == .MACOS {
        for value, index: contexts if value.window == window {
            previous := capture();
            identity := Cocoa.result_message(value.native, "CGLContextObj", *void);

            if on_closing on_closing(window, identity);
            if GL.gl.glFinish GL.gl.glFinish();

            Cocoa.detach_render_context(window, value.native);

            if previous.native == identity {
                Cocoa.void_message(shared_root, "makeCurrentContext");
            } else restore(previous);

            if value.native != shared_root Cocoa.release(value.native);

            Basic.array_unordered_remove_by_index(*contexts, index);

            return;
        }
    } else #if OS == .WINDOWS {
        for value, index: contexts if value.window == window {
            previous := capture();

            // Native driver hooks can retire the visible drawable before WM_DESTROY
            // reaches our procedure. Never select that drawable during cleanup.
            contexts[index].retiring = true;

            if previous.native == value.native {
                previous.display_or_dc = value.retirement_dc;
                // Renderer retirement flushes queued work before deleting its
                // objects. A current dying drawable must already be replaced.
                select_wgl(value.retirement_dc, value.native, window, "retiring current window");
            }

            if on_closing on_closing(window, value.native);
            if GL.gl.glFinish GL.gl.glFinish();

            if previous.native != value.native {
                restore(previous);
            } else {
                next: *Context;

                for *other: contexts if other.window != window {
                    next = other;
                    break;
                }

                if next select_wgl(next.aux, next.native, next.window, "surviving window");
                else select_wgl(shared_dc, shared_root, null, "share owner");
            }

            if value.native != shared_root {
                deleted := Windows_Api.wglDeleteContext(value.native);

                Basic.assert(deleted != 0, "WGL context deletion failed");
                released := Windows_Api.ReleaseDC(value.retirement_window, value.retirement_dc);

                Basic.assert(released != 0, "retirement common DC release failed");
                destroyed := Windows_Api.DestroyWindow(value.retirement_window);

                Basic.assert(destroyed != 0, "retirement surface destruction failed");
            }

            Windows_Api.SetLastError(0);
            style := Windows_Api.GetClassLongW(window, .GCL_STYLE); // A DWORD rather than a pointer.

            Basic.assert(style != 0 || cast(u32) Windows_Api.GetLastError() == 0, "native window class query failed");

            // The OS owns class/private DCs. Only common GetDC results need ReleaseDC.
            if (style & (Windows_Api.CS_OWNDC | 0x40)) == 0 {
                released := Windows_Api.ReleaseDC(window, value.aux);
                Basic.assert(released != 0, "native window DC release failed");
            }

            Basic.array_unordered_remove_by_index(*contexts, index);

            return;
        }
    }
}

#scope_export

find :: (window: WT.Window_Type) -> *Context {
    for *item: contexts if item.window == window return item;
    return null;
}
