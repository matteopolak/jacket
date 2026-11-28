// Bindings to AAudio, the Android NDK's native audio API.
//
// Create a stream builder with `AAudio_createStreamBuilder`, configure it, open it with
// `AAudioStreamBuilder_openStream`, then start the stream and move samples with `AAudioStream_write` or
// `AAudioStream_read`.

#assert OS == .ANDROID, "Android/AAudio requires its documented native platform";

#load "declarations.jai";
