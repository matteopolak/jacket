// The frameworks raylib's bundled GLFW needs. OpenGL and the audio frameworks are loaded at run time.
link_cocoa :: #library,system,link_always "Cocoa"; @native(external)
link_iokit :: #library,system,link_always "IOKit"; @native(external)
link_corefoundation :: #library,system,link_always "CoreFoundation"; @native(external)
link_corevideo :: #library,system,link_always "CoreVideo"; @native(external)
link_quartzcore :: #library,system,link_always "QuartzCore"; @native(external)
link_objc :: #library,system,link_always "objc"; @native(external)
