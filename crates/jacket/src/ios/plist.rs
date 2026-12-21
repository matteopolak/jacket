//! The `Info.plist` of an app that is one `UIKit` scene with a Metal layer.

use crate::markup::escape;

/// What an `Info.plist` says about the app.
pub(crate) struct Identity<'a> {
    /// The bundle identifier (`dev.jacket.hello`).
    pub bundle_id: &'a str,
    /// The name the home screen shows.
    pub name: &'a str,
    /// The file in the bundle that is the program.
    pub executable: &'a str,
    /// The oldest iOS the app runs on (`16.0`).
    pub minimum_os: &'a str,
    /// Whether the app is for the simulator (`iPhoneSimulator`) or a device (`iPhoneOS`).
    pub simulator: bool,
}

/// The text of the `Info.plist` for `identity`. It declares the scene `Extensions/iOS_App` makes
/// (`UIKit` refuses an app built with a current SDK that has none), a launch screen that fills the
/// screen (without one `UIKit` runs the app letterboxed), and both device families.
pub(crate) fn generate(identity: &Identity) -> String {
    let Identity {
        bundle_id,
        name,
        executable,
        minimum_os,
        simulator,
    } = *identity;
    let platform = if simulator {
        "iPhoneSimulator"
    } else {
        "iPhoneOS"
    };
    let (bundle_id, name, executable) = (escape(bundle_id), escape(name), escape(executable));

    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleDevelopmentRegion</key>
    <string>en</string>
    <key>CFBundleExecutable</key>
    <string>{executable}</string>
    <key>CFBundleIdentifier</key>
    <string>{bundle_id}</string>
    <key>CFBundleInfoDictionaryVersion</key>
    <string>6.0</string>
    <key>CFBundleName</key>
    <string>{name}</string>
    <key>CFBundleDisplayName</key>
    <string>{name}</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleShortVersionString</key>
    <string>1.0</string>
    <key>CFBundleVersion</key>
    <string>1</string>
    <key>CFBundleSupportedPlatforms</key>
    <array>
        <string>{platform}</string>
    </array>
    <key>MinimumOSVersion</key>
    <string>{minimum_os}</string>
    <key>UIDeviceFamily</key>
    <array>
        <integer>1</integer>
        <integer>2</integer>
    </array>
    <key>UIRequiredDeviceCapabilities</key>
    <array>
        <string>arm64</string>
    </array>
    <key>UILaunchScreen</key>
    <dict/>
    <key>UIApplicationSceneManifest</key>
    <dict>
        <key>UIApplicationSupportsMultipleScenes</key>
        <false/>
        <key>UISceneConfigurations</key>
        <dict>
            <key>UIWindowSceneSessionRoleApplication</key>
            <array>
                <dict>
                    <key>UISceneConfigurationName</key>
                    <string>Default</string>
                    <key>UISceneDelegateClassName</key>
                    <string>JaiSceneDelegate</string>
                </dict>
            </array>
        </dict>
    </dict>
</dict>
</plist>
"#
    )
}

/// A bundle identifier (`dev.jacket.hello-world`) and an executable name (`hello_world`) for a
/// project called `name`. A bundle identifier has letters, digits, hyphens and dots; the
/// executable's name is the one Android builds its library with.
pub(crate) fn identifiers(name: &str) -> (String, String) {
    let (_, executable) = crate::android::identifiers(name);
    let bundle = executable.replace('_', "-");

    (format!("dev.jacket.{bundle}"), executable)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn identity(simulator: bool) -> Identity<'static> {
        Identity {
            bundle_id: "dev.jacket.hello",
            name: "Hello & <Co>",
            executable: "hello",
            minimum_os: "16.0",
            simulator,
        }
    }

    #[test]
    fn the_plist_names_the_program_the_platform_and_the_scene() {
        let text = generate(&identity(true));

        assert!(text.contains("<key>CFBundleExecutable</key>\n    <string>hello</string>"));
        assert!(text.contains("<string>dev.jacket.hello</string>"));
        assert!(text.contains("<string>iPhoneSimulator</string>"));
        assert!(text.contains("<string>JaiSceneDelegate</string>"));
        assert!(text.contains("<key>UILaunchScreen</key>"));
        assert!(generate(&identity(false)).contains("<string>iPhoneOS</string>"));
    }

    #[test]
    fn a_name_is_escaped() {
        assert!(generate(&identity(false)).contains("<string>Hello &amp; &lt;Co&gt;</string>"));
    }

    #[test]
    fn identifiers_are_bundle_identifier_text() {
        assert_eq!(
            identifiers("Hello World"),
            ("dev.jacket.hello-world".into(), "hello_world".into())
        );
        assert_eq!(
            identifiers("3d"),
            ("dev.jacket.app-3d".into(), "app_3d".into())
        );
    }
}
