// Builds macOS `.app` bundles. [create_app_bundle] lays out the bundle folders, copies in the executable,
// resources and icon, and writes `Info.plist`.
//
// [plist_start], [plist_write_key_value] and [plist_end] prepare a custom `Info.plist` for the two-argument
// [create_app_bundle]; [codesign] signs a bundle or file and [create_dmg] packs a bundle into a disk image.
//
// The bundle procedures run `cp`, `mkdir`, `sips`, `iconutil`, `codesign` and `hdiutil`, so they work only on
// macOS and assert on other hosts. Nothing is notarized.

#load "bundle.jai";
