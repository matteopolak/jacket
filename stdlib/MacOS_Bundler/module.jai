// Builds macOS `.app` bundles. [create_app_bundle] lays out the bundle folders, copies in the executable,
// resources and icon, and writes `Info.plist`.
//
// [make_app_bundle_subdirectories] creates only the folders and [convert_image_to_icns] turns an image into an
// `.icns` file. The `plist_*` procedures append property-list XML to a `String_Builder`.
//
// The bundle procedures run `cp`, `mkdir`, `sips` and `iconutil`, so they work only on macOS and assert on
// other hosts. They do not sign or notarize the bundle.

#load "../internal/tooling/plist.jai";
#load "../internal/tooling/bundle.jai";
