// test: only(.LINUX,.MACOS)
// C++ classes whose methods only send a message are written as the Objective-C classes and protocols they stand for.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-message-wrappers.hpp", #filepath));
    array_add(*options.extra_clang_arguments, "-x", "c++", "-std=c++17");
    array_add(*options.namespace_prefixes, .["GPU", "GPU"], .["NS", "NS"]);
    array_add(*options.objc_superclasses, .["GPULayer", "CALayer"]);
    defer array_free(options.source_files);
    defer array_free(options.extra_clang_arguments);
    defer array_free(options.namespace_prefixes);
    defer array_free(options.objc_superclasses);
    options.objc_message_wrappers = true;
    library := B.Library_Info.{ identifier = "gpu", is_system_library = true };

    options.visitor_with_data = use_library;
    options.visitor_data = *library;
    options.strip_flags = .FUNCTIONS_WITH_VALIST;
    options.generate_library_declarations = false;
    options.add_generator_command = false;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);

    queue := declaration_of(text, "GPUQueue");

    assert(contains(queue, "shared :: () -> *GPUQueue"), "a static method is a class method");
    assert(contains(queue, "init :: (self: *GPUQueue) -> *GPUQueue"), "a method that only calls another sends its message");
    assert(contains(queue, "isBusy :: (self: *GPUQueue) -> BOOL"), "bool is BOOL");
    assert(!contains(queue, "busy ::"), "two functions that send one message are one method");
    assert(contains(queue, "nsobject: NSObject"), "a class inherits from the root class");

    assert(contains(text, "// The C++ class has these methods too, which do more than send a message:\n//\n// - `wait(int)`\nGPUQueue :: struct"), "a method that sends no message by itself is named");
    assert(contains(text, "- `setLabel(const char *)`\nGPUResource :: struct"), "so is an overload that calls another");
    assert(!contains(text, "- `busy()`") && !contains(text, "~Queue") && !contains(text, "- `alloc()`"), "only methods that are missing are named");

    resource := declaration_of(text, "GPUResource");

    assert(contains(resource, "label :: (self: *void) -> *u8"), "a method of a protocol takes any object");
    assert(contains(resource, "setLabel_index :: (self: *void, label: *u8, index: u64)") && contains(resource, "\"setLabel:index:\""), "a method has its selector");

    layer := declaration_of(text, "GPULayer");

    assert(contains(layer, "CALayer"), "an option gives the superclass");

    assert(contains(layer, "screen :: (self: *GPULayer) -> *GPUScreen"), "a class that a method names first");
    assert(contains(text, "\nGPUScreen :: struct"), "a class that a method names first is declared beside it");

    note := declaration_of(text, "GPUNote");

    assert(contains(note, "nsobject: NSObject") && contains(note, "GPUResource"), "a class that conforms to a protocol has a superclass too");
    page := declaration_of(text, "GPUPage");

    assert(contains(page, "nsobject: NSObject"), "a class behind two templates is a class too");
    assert(!contains(text, "s_k"), "a variable set when the program starts is left out");
}

// The text of the declaration of `name`.
declaration_of :: (text: string, name: string) -> string {
    start := find_index_from_left(text, tprint("\n% :: struct", name));

    assert(start >= 0, "% is not written", name);
    rest := slice(text, start, text.count - start);
    end := find_index_from_left(rest, " :: struct", start_index = name.count + 10);

    return ifx end < 0 then rest else slice(rest, 0, end);
}

use_library :: (decl: *B.Declaration, parent: *B.Declaration, data: *void) -> B.Declaration_Visit_Result {
    if decl.kind == .FUNCTION && !decl.library decl.library = cast(*B.Library_Info) data;

    return .RECURSE;
}

// Ours: generator output for classes that wrap Objective-C objects
//= exit 0
