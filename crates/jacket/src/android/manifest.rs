//! The `AndroidManifest.xml` of an app that is one native activity.

use crate::markup::escape;

/// The text of the manifest for `package`, whose native activity loads `lib<library>.so`.
/// `exported` is written when the platform the manifest is built against knows the attribute
/// (API 31, which also requires it).
pub(crate) fn generate(package: &str, label: &str, library: &str, exported: bool) -> String {
    let exported = if exported {
        "\n            android:exported=\"true\""
    } else {
        ""
    };
    let label = escape(label);

    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<manifest xmlns:android="http://schemas.android.com/apk/res/android"
    package="{package}"
    android:versionCode="1"
    android:versionName="1.0">
    <application android:label="{label}" android:hasCode="false">
        <activity android:name="android.app.NativeActivity"
            android:label="{label}"
            android:configChanges="orientation|keyboardHidden|screenSize"{exported}>
            <meta-data android:name="android.app.lib_name" android:value="{library}" />
            <intent-filter>
                <action android:name="android.intent.action.MAIN" />
                <category android:name="android.intent.category.LAUNCHER" />
            </intent-filter>
        </activity>
    </application>
</manifest>
"#
    )
}

/// An application id (`dev.jacket.hello_world`) and a library name (`hello_world`) for a project
/// called `name`: lowercase letters, digits and underscores, starting with a letter.
pub(crate) fn identifiers(name: &str) -> (String, String) {
    let mut library: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();

    if !library.starts_with(|c: char| c.is_ascii_lowercase()) {
        library.insert_str(0, "app_");
    }

    (format!("dev.jacket.{library}"), library)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_manifest_names_the_library_the_activity_loads() {
        let text = generate("dev.jacket.hi", "Hi & <bye>", "hi", false);

        assert!(text.contains(r#"android:name="android.app.lib_name" android:value="hi""#));
        assert!(text.contains(r#"android:hasCode="false""#));
        assert!(text.contains("Hi &amp; &lt;bye&gt;"));
        assert!(!text.contains("exported"));
        assert!(generate("p", "l", "x", true).contains(r#"android:exported="true""#));
    }

    #[test]
    fn a_label_with_a_control_character_stays_well_formed_xml() {
        let text = generate("dev.jacket.hi", "Hi\u{7}", "hi", false);

        assert!(text.contains(r#"android:label="Hi?""#), "{text}");
    }

    #[test]
    fn the_manifest_has_the_version_a_bundle_requires() {
        let text = generate("dev.jacket.hi", "Hi", "hi", false);

        assert!(text.contains(r#"android:versionCode="1""#), "{text}");
        assert!(text.contains(r#"android:versionName="1.0""#), "{text}");
    }

    #[test]
    fn a_project_name_becomes_valid_identifiers() {
        assert_eq!(
            identifiers("Hello-World"),
            ("dev.jacket.hello_world".into(), "hello_world".into())
        );
        assert_eq!(identifiers("3d").1, "app_3d");
    }
}
