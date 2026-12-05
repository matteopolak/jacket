// Builds macOS `.app` bundles. [create_app_bundle] lays out the bundle folders, copies in the executable,
// resources and icon, and writes `Info.plist`.
//
// The bundle procedures run `cp`, `mkdir`, `sips` and `iconutil`, so they work only on macOS and assert on
// other hosts. They do not sign or notarize the bundle.

#load "bundle.jai";
