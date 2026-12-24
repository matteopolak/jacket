// Run by tools/bindings/recipe_tests.py for each tested version of the `x11` recipe.
// Asks Xlib and GLX what they answer without a display.

#import "Basic";
#import "Extensions/Bindings/X11";

main :: () {
    assert(XStringToKeysym("Escape") == XK_Escape);
    assert(to_string(XKeysymToString(XK_a)) == "a");

    // A display name that no server has.
    assert(XOpenDisplay("no-such-host.invalid:0") == null);
    assert(glXGetProcAddressARB("glXCreateContextAttribsARB") != null);

    // The header writes both as macros.
    #assert Bool == s32 && Status == s32;

    // Room for the largest event, whatever the CPU's `long` is.
    #assert size_of(XEvent) == 24 * size_of(type_of(XWMHints.flags));

    print("ok\n");
}
