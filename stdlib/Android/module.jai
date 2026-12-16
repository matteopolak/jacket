// Bindings to the Android NDK: the native activity and its event loop, assets, input, native windows and
// the system log, plus the media and camera APIs when `INCLUDE_MEDIA_BINDINGS` or `INCLUDE_CAMERA_BINDINGS`
// is on.

#module_parameters()(
    // Includes the bindings for the NDK's media APIs.
    INCLUDE_MEDIA_BINDINGS := false,
    // Includes the bindings for the NDK's camera API.
    INCLUDE_CAMERA_BINDINGS := false
);

#assert OS == .ANDROID, "Android requires its documented native platform";

#load "declarations.jai";
