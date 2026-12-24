//! The LLVM triples of the targets jacket builds itself (`--target ios`, `web`, `android`),
//! which the commands that build an app and `jacket dep sync --target` share.
use std::collections::BTreeMap;

use jacket_config::schema::Target as Table;
use jaic::target::IOS_MIN_VERSION;

/// The triple of a web build: the WebAssembly program a page runs, with 32-bit memory, which
/// every browser with WebGPU can run.
pub const WEB: &str = "wasm32-unknown-web";

/// The triple of a `--target web64` build, whose memory is 64-bit (Memory64: Chrome, Firefox and
/// Edge, not Safari).
pub const WEB64: &str = "wasm64-unknown-web";

/// The CPUs an Android app is built for: the folder of each in an APK and its `-cpu` word.
pub const ANDROID_ABIS: [(&str, &str); 2] = [("arm64-v8a", "arm64"), ("x86_64", "x64")];

/// The triple of an app for an iOS device, or with `simulator` for the simulator on this
/// machine, which runs its CPU.
#[must_use]
pub fn ios(simulator: bool) -> String {
    let arch = match std::env::consts::ARCH {
        other if simulator && other != "aarch64" => other,
        _ => "arm64",
    };
    let suffix = if simulator {
        "-simulator"
    } else {
        ""
    };

    format!("{arch}-apple-ios{IOS_MIN_VERSION}{suffix}")
}

/// The triples the `--target` word `word` stands for: one of jacket's own words, a
/// `[target.NAME]` table of the project, or the word itself as an LLVM triple.
///
/// ```
/// use std::collections::BTreeMap;
///
/// let triples = jacket_dep::target_triples::of("android", &BTreeMap::new());
///
/// assert_eq!(triples, ["aarch64-linux-android", "x86_64-linux-android"]);
/// ```
#[must_use]
pub fn of(word: &str, named: &BTreeMap<String, Table>) -> Vec<String> {
    match word {
        "ios" => vec![ios(false)],
        "ios-simulator" => vec![ios(true)],
        "web" => vec![WEB.to_string()],
        "web64" => vec![WEB64.to_string()],
        "android" => ANDROID_ABIS
            .iter()
            .map(|(_, cpu)| {
                let arch = if *cpu == "arm64" {
                    "aarch64"
                } else {
                    "x86_64"
                };

                format!("{arch}-linux-android")
            })
            .collect(),
        _ => vec![
            named
                .get(word)
                .and_then(|table| table.triple.clone())
                .unwrap_or_else(|| word.to_string()),
        ],
    }
}
