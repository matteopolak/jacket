// The Windows libraries raylib's bundled GLFW and audio code call.
link_user32 :: #library,system,link_always "user32"; @native(external)
link_gdi32 :: #library,system,link_always "gdi32"; @native(external)
link_winmm :: #library,system,link_always "winmm"; @native(external)
link_shell32 :: #library,system,link_always "shell32"; @native(external)
link_kernel32 :: #library,system,link_always "kernel32"; @native(external)
