// raylib and the `glfw` recipe in one program: each has its own GLFW. It opens no window.

#import "Basic";
#import "Extensions/Bindings/GLFW";
#import "Extensions/Bindings/Raylib";

main :: () {
    // Never true: InitWindow is here so that raylib's window code, and its GLFW, are linked.
    if get_command_line_arguments().count > 1000 InitWindow(1, 1, "");

    glfwInitHint(GLFW_PLATFORM, GLFW_PLATFORM_NULL);
    assert(glfwInit() == GLFW_TRUE);
    defer glfwTerminate();

    assert(glfwGetPlatform() == GLFW_PLATFORM_NULL);
    assert(!IsWindowReady());

    print("ok\n");
}
