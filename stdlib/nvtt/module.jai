// Bindings to NVIDIA Texture Tools, a library that compresses images into GPU texture formats.
//
// Load an image into a `Surface`, describe the format with `CompressionOptions` and the destination with
// `OutputOptions`, then call `Compressor.compress`.

#assert OS == .WINDOWS || OS == .LINUX || OS == .MACOS, "nvtt requires its documented native platform";

#load "declarations.jai";
