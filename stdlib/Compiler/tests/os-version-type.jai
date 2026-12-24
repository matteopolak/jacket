// The minimum OS version has a named type, so a build program can keep one in a constant.
// Ours: the nested type of `Build_Options.minimum_os_version`, by name.
#import "Basic";
#import "Compiler";

OLDEST :: Build_Options.Os_Version.{ 12, 0 };

main :: () {
    options: Build_Options;
    options.minimum_os_version = OLDEST;
    assert(options.minimum_os_version.major == 12 && options.minimum_os_version.minor == 0);
}

//= exit 0
