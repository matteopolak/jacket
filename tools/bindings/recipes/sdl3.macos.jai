// SDL3 static dependencies. Preserve SDL's optional weak framework linkage.
link_cocoa :: #library,system,link_always "Cocoa"; @native(external)
link_carbon :: #library,system,link_always "Carbon"; @native(external)
link_iokit :: #library,system,link_always "IOKit"; @native(external)
link_corefoundation :: #library,system,link_always "CoreFoundation"; @native(external)
link_coreaudio :: #library,system,link_always "CoreAudio"; @native(external)
link_audiotoolbox :: #library,system,link_always "AudioToolbox"; @native(external)
link_avfoundation :: #library,system,link_always "AVFoundation"; @native(external)
link_coremedia :: #library,system,link_always "CoreMedia"; @native(external)
link_corevideo :: #library,system,link_always "CoreVideo"; @native(external)
link_foundation :: #library,system,link_always "Foundation"; @native(external)
link_gamecontroller :: #library,system,link_always "GameController"; @native(external)
link_metal :: #library,system,link_always "Metal"; @native(external)
link_quartzcore :: #library,system,link_always "QuartzCore"; @native(external)
link_forcefeedback :: #library,system,link_always "ForceFeedback"; @native(external)
link_objc :: #library,system,link_always "objc"; @native(external)

#scope_file
C :: #import "Compiler";
Basic :: #import "Basic";

// Preserve all settings, including output controls set during compilation.
#run {
    options := C.get_build_options();

    defer Basic.array_free(options.import_path);
    arguments: [..] string;

    defer Basic.array_free(arguments);

    for arg: options.additional_linker_arguments Basic.array_add(*arguments, arg);

    Basic.array_add(*arguments, "-Wl,-weak_framework,CoreHaptics");
    Basic.array_add(*arguments, "-Wl,-weak_framework,UniformTypeIdentifiers");
    options.additional_linker_arguments = arguments;
    C.set_build_options(options);
}
