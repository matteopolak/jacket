// Run by tools/bindings/recipe_tests.py for each tested version of the `glfw` recipe. It uses
// GLFW's null platform, which opens windows without a display.

#import "Basic";
#import "Extensions/Bindings/GLFW";

errors: int;

main :: () {
    // A release's version names its revision only when it is not zero.
    #if GLFW_VERSION_REVISION == 0 {
        print("version %.%\n", GLFW_VERSION_MAJOR, GLFW_VERSION_MINOR);
    } else {
        print("version %.%.%\n", GLFW_VERSION_MAJOR, GLFW_VERSION_MINOR, GLFW_VERSION_REVISION);
    }

    // A callback the library calls back into the program.
    glfwSetErrorCallback((code: s32, description: *u8) #c_call {
        errors += 1;
    });

    glfwInitHint(GLFW_PLATFORM, GLFW_PLATFORM_NULL);
    assert(glfwInit() == GLFW_TRUE);

    defer glfwTerminate();

    assert(glfwGetPlatform() == GLFW_PLATFORM_NULL);
    glfwWindowHint(GLFW_CLIENT_API, GLFW_NO_API);
    window := glfwCreateWindow(320, 200, "glfw", null, null);

    assert(window != null);

    defer glfwDestroyWindow(window);

    width, height: s32;

    glfwGetWindowSize(window, *width, *height);
    assert(width == 320 && height == 200);
    assert(errors == 0);

    glfwWindowHint(-1, 0);
    assert(errors == 1);

    // The handles under a window, declared and linked for each system. The null platform has none.
    #if OS == .LINUX {
        assert(glfwGetX11Window(window) == 0);
        assert(glfwGetWaylandWindow(window) == null);
    } else #if OS == .MACOS {
        assert(glfwGetCocoaWindow(window) == null);
    } else {
        assert(glfwGetWin32Window(window) == null);
    }

    assert(errors > 1);

    print("ok\n");
}
