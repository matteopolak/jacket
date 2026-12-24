// The standard library's `ImGui` is the version the project adds, not the default one.

#import "Basic";
#import "ImGui";

Library :: #import "Extensions/Bindings/ImGui";

main :: () {
    #assert IMGUI_VERSION_NUM == Library.IMGUI_VERSION_NUM;

    imgui := CreateContext();
    DestroyContext(imgui);

    print("ok\n");
}

// Ours: checks our own recipes
