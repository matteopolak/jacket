// GLFW and miniaudio load X11, OpenGL and the audio backends at run time, so no development libraries are linked.
link_dl :: #library,system,link_always "dl"; @native(external)
link_pthread :: #library,system,link_always "pthread"; @native(external)
link_m :: #library,system,link_always "m"; @native(external)
link_rt :: #library,system,link_always "rt"; @native(external)
