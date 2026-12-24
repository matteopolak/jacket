//! The network and archives, for `jacket upgrade`, `jacket toolchain add` and `jacket dep`: one
//! way to start `curl` ([`Curl`]) and one to start `tar` ([`untar`]).
//!
//! Both ship with macOS, nearly every Linux and Windows 10 and later (`curl.exe`, and a `tar.exe`
//! that also reads zip and xz), and `curl` honours `HTTPS_PROXY`, `NO_PROXY` and the system
//! certificate store, so no HTTP or TLS stack is linked into `jacket`. The commands keep their
//! own traits over these (`upgrade::net::Source`, `dep::forge::Forge`) so tests run offline.
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use jaic_toolchain::package::Need;

use crate::prerequisite::spawn_error;

/// The `User-Agent` of every request.
const USER_AGENT: &str = concat!("jacket/", env!("CARGO_PKG_VERSION"));

/// How many seconds a connection may take to open.
const CONNECT_SECONDS: &str = "30";

/// How many seconds a transfer may go without a byte before it counts as failed, which [`Curl::retry`] tries again.
const STALLED_SECONDS: &str = "60";

/// How many files [`download_all`] fetches at once.
const TRANSFERS: &str = "8";

/// One request run by `curl`. HTTPS only unless [`Curl::allow_http`]; an HTTP error status is a
/// failure unless [`Curl::include`] asks for the status and headers instead.
///
/// ```ignore
/// let body = Curl::get("https://api.github.com/repos/o/r", "jacket upgrade")
///     .header("Accept: application/vnd.github+json")
///     .secret_header("Authorization", &format!("Bearer {token}"))
///     .retry(3)
///     .run()?;
/// ```
pub struct Curl<'a> {
    url: &'a str,
    /// The command that needs it, for the error when `curl` is missing.
    command: &'a str,
    https_only: bool,
    include: bool,
    follow: bool,
    retries: u32,
    max_time: Option<u32>,
    headers: Vec<String>,
    /// A header name and value, given through standard input so no other user can list it.
    secret: Option<(&'a str, &'a str)>,
    /// A JSON body, which makes it a POST.
    json: Option<&'a str>,
    output: Option<&'a Path>,
}

impl<'a> Curl<'a> {
    /// A GET of `url`, following redirects, for `command`.
    pub fn get(url: &'a str, command: &'a str) -> Self {
        Self {
            url,
            command,
            https_only: true,
            include: false,
            follow: true,
            retries: 0,
            max_time: None,
            headers: Vec::new(),
            secret: None,
            json: None,
            output: None,
        }
    }

    /// Allows `http://` (a local test server named through the environment).
    #[must_use]
    pub fn allow_http(mut self) -> Self {
        self.https_only = false;
        self
    }

    /// Returns the status line and headers before the body, whatever the status, and does not
    /// follow redirects: the caller reads the answer itself ([`parse_response`]).
    #[must_use]
    pub fn include(mut self) -> Self {
        self.include = true;
        self.follow = false;
        self
    }

    /// Retries a transient failure up to `times` times (curl's `--retry`).
    #[must_use]
    pub fn retry(mut self, times: u32) -> Self {
        self.retries = times;
        self
    }

    /// Gives up on the whole transfer after `seconds`.
    #[must_use]
    pub fn max_time(mut self, seconds: u32) -> Self {
        self.max_time = Some(seconds);
        self
    }

    /// Sends `header` (`Name: value`); it shows in the process list, so a secret goes through
    /// [`Curl::secret_header`].
    #[must_use]
    pub fn header(mut self, header: impl Into<String>) -> Self {
        self.headers.push(header.into());
        self
    }

    /// A header with a secret value (a token).
    #[must_use]
    pub fn secret_header(mut self, name: &'a str, value: &'a str) -> Self {
        self.secret = Some((name, value));
        self
    }

    /// POSTs `body` as JSON.
    #[must_use]
    pub fn post_json(mut self, body: &'a str) -> Self {
        self.json = Some(body);
        self
    }

    /// Saves the body as `path` instead of returning it.
    #[must_use]
    pub fn output(mut self, path: &'a Path) -> Self {
        self.output = Some(path);
        self
    }

    /// The arguments before the URL, and what goes to `curl`'s standard input.
    fn arguments(&self) -> Result<(Vec<String>, Option<String>), String> {
        let url = self.url;

        if self.https_only {
            require_https(url)?;
        }

        let mut args = limits(self.https_only);

        if self.include {
            args.push("--include".into());
        } else {
            args.push("--fail".into());
        }

        if self.follow {
            args.push("--location".into());
        }

        if self.retries > 0 {
            args.extend(["--retry".into(), self.retries.to_string()]);
        }

        if let Some(seconds) = self.max_time {
            args.extend(["--max-time".into(), seconds.to_string()]);
        }

        args.extend(["--user-agent".into(), USER_AGENT.into()]);

        for header in &self.headers {
            args.extend(["--header".into(), header.clone()]);
        }

        if let Some(body) = self.json {
            args.extend([
                "--header".into(),
                "Content-Type: application/json".into(),
                "--data-binary".into(),
                body.into(),
            ]);
        }

        if let Some(path) = self.output {
            args.extend(["--output".into(), path.to_string_lossy().into_owned()]);
        }

        let config = match self.secret {
            Some((name, value)) => {
                if value.contains(['"', '\\', '\n', '\r']) {
                    return Err(format!(
                        "the {name} header has characters a token never has"
                    ));
                }

                args.extend(["--config".into(), "-".into()]);
                Some(format!("header = \"{name}: {value}\"\n"))
            }
            None => None,
        };
        Ok((args, config))
    }

    /// Runs the request; the body (or with [`Curl::include`] the whole answer), empty when
    /// saved to a file. A failure says what `curl` printed.
    pub fn run(&self) -> Result<Vec<u8>, String> {
        let (mut args, config) = self.arguments()?;

        args.push(self.url.into());
        let output = run_curl(&args, config.as_deref(), self.command)?;

        if output.status.success() && self.output.is_none_or(Path::exists) {
            Ok(output.stdout)
        } else {
            Err(format!("could not fetch {}: {}", self.url, ending(&output)))
        }
    }
}

fn require_https(url: &str) -> Result<(), String> {
    if url.starts_with("https://") {
        Ok(())
    } else {
        Err(format!("refusing to fetch {url}: only https URLs are used"))
    }
}

/// The arguments every `curl` gets. Without the limits a server that stops answering holds the
/// request for ever.
fn limits(https_only: bool) -> Vec<String> {
    let mut args = vec![
        "--silent",
        "--show-error",
        "--connect-timeout",
        CONNECT_SECONDS,
        "--speed-limit",
        "1",
        "--speed-time",
        STALLED_SECONDS,
    ];

    if https_only {
        args.extend(["--proto", "=https", "--tlsv1.2"]);
    }

    args.into_iter().map(String::from).collect()
}

/// Runs `curl` with `args`, and `config` as its standard input, for `command`.
fn run_curl(args: &[String], config: Option<&str>, command: &str) -> Result<Output, String> {
    let mut curl = Command::new("curl");

    jacket_config::console::hidden(&mut curl);
    let mut child = curl
        .args(args)
        .stdin(if config.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| spawn_error(&e, &Need::Curl, "curl", command))?;

    if let (Some(config), Some(mut stdin)) = (config, child.stdin.take()) {
        stdin
            .write_all(config.as_bytes())
            .map_err(|e| format!("could not give curl its settings: {e}"))?;
    }

    child
        .wait_with_output()
        .map_err(|e| format!("curl failed: {e}"))
}

/// Why a `curl` failed: what it printed, or how it ended when it printed nothing. Some builds exit
/// 0 after an HTTP error when `--retry` is given (and print the error), so a caller that asked for
/// a file also checks that it is there.
fn ending(output: &Output) -> String {
    match String::from_utf8_lossy(&output.stderr).trim() {
        "" if output.status.success() => "curl wrote no file".into(),
        "" => format!("curl stopped with {}", output.status),
        printed => printed.to_string(),
    }
}

/// An HTTP answer: the status, the headers (names in lower case) and the body.
pub type Response = (u16, Vec<(String, String)>, String);

/// The status, headers and body of a [`Curl::include`] answer, after any interim `1xx` heads.
pub fn parse_response(text: &str) -> Option<Response> {
    let mut rest = text;

    loop {
        let (head, body) = rest
            .split_once("\r\n\r\n")
            .or_else(|| rest.split_once("\n\n"))?;
        let mut lines = head.lines();
        let status: u16 = lines.next()?.split_whitespace().nth(1)?.parse().ok()?;

        if (100..200).contains(&status) {
            rest = body;
            continue;
        }

        let headers = lines
            .filter_map(|l| l.split_once(':'))
            .map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_string()))
            .collect();

        return Some((status, headers, body.to_string()));
    }
}

/// The `tar` to run. On Windows it is System32's `tar.exe`, which is bsdtar and reads xz and zip;
/// a `tar` earlier on PATH (Git's) may not. Its folder comes from `SystemRoot`, which Windows
/// always sets: without it this is an error, not a guessed `C:\Windows`.
fn tar_program() -> Result<PathBuf, String> {
    if !cfg!(windows) {
        return Ok("tar".into());
    }

    system_tar(
        jacket_config::env::SYSTEM_ROOT
            .os()
            .filter(|root| !root.is_empty()),
    )
}

fn system_tar(root: Option<std::ffi::OsString>) -> Result<PathBuf, String> {
    let root = root.ok_or_else(|| {
        format!(
            "{} is not set, so jacket cannot find Windows' own tar.exe\nnote: set it to the Windows folder, as Windows does for every program",
            jacket_config::env::SYSTEM_ROOT.name
        )
    })?;
    Ok(Path::new(&root).join("System32").join("tar.exe"))
}

/// A file to download, which must have the hash `sha256`.
pub struct Pinned<'a> {
    pub url: String,
    pub sha256: &'a str,
    pub dest: PathBuf,
}

/// Saves `url` as `dest` for `command` and returns its sha256, unless `dest` already holds a file
/// with the hash `sha256`. A download whose hash differs from `sha256` is deleted and is an error;
/// without one the hash is for the caller to record. Only https, or a server on this machine.
pub fn download(
    url: &str,
    sha256: Option<&str>,
    dest: &Path,
    command: &str,
) -> Result<String, String> {
    if let Some(pinned) = sha256 {
        let file = Pinned {
            url: url.into(),
            sha256: pinned,
            dest: dest.into(),
        };

        download_all(&[file], command)?;

        return Ok(pinned.to_string());
    }

    let partial = Partial::new(dest)?;

    transfer(&[(url, &partial.0)], command)?;
    let hash = partial.hash()?;

    partial.publish(dest)?;
    Ok(hash)
}

/// [`download`] of each of `files`, by one `curl` that opens few connections, however many files
/// there are. Files already there with their hash are left alone.
///
/// ```ignore
/// let file = Pinned { url: "https://example.com/a.h".into(), sha256: HASH, dest: folder.join("a.h") };
/// download_all(&[file], "jacket dep")?;
/// ```
pub fn download_all(files: &[Pinned], command: &str) -> Result<(), String> {
    let mut wanted = Vec::new();

    for file in files {
        let there = file.dest.is_file()
            && crate::sha256::of_file(&file.dest).is_ok_and(|hash| hash == file.sha256);

        if !there {
            wanted.push((file, Partial::new(&file.dest)?));
        }
    }

    if wanted.is_empty() {
        return Ok(());
    }

    let transfers: Vec<_> = wanted
        .iter()
        .map(|(file, partial)| (file.url.as_str(), partial.0.as_path()))
        .collect();

    transfer(&transfers, command)?;

    for (file, partial) in &wanted {
        let hash = partial.hash()?;

        if hash != file.sha256 {
            return Err(format!(
                "{} has the sha256 {hash}, not the pinned {}; nothing was installed",
                file.url, file.sha256
            ));
        }
    }

    for (file, partial) in wanted {
        partial.publish(&file.dest)?;
    }

    Ok(())
}

/// The file a download is written to before it has its name, which no other download writes. It is
/// removed when dropped, unless published.
struct Partial(PathBuf);

impl Partial {
    fn new(dest: &Path) -> Result<Self, String> {
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }

        Ok(Self(crate::staging::own_name(dest)))
    }

    fn hash(&self) -> Result<String, String> {
        crate::sha256::of_file(&self.0).map_err(|e| format!("{}: {e}", self.0.display()))
    }

    fn publish(self, dest: &Path) -> Result<(), String> {
        std::fs::rename(&self.0, dest).map_err(|e| format!("{}: {e}", dest.display()))
    }
}

impl Drop for Partial {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Downloads each address to its file with one `curl`, and stops at the first that fails.
fn transfer(files: &[(&str, &Path)], command: &str) -> Result<(), String> {
    let on_this_machine = |url: &str| url.starts_with("http://127.0.0.1:");
    let https_only = !files.iter().all(|(url, _)| on_this_machine(url));
    let mut config = String::new();

    for (url, path) in files {
        if https_only {
            require_https(url)?;
        }

        let path = path
            .to_str()
            .ok_or_else(|| format!("{}: the path is not valid Unicode", path.display()))?;

        config.push_str(&format!(
            "url = {}\noutput = {}\n",
            quoted(url)?,
            quoted(path)?
        ));
    }

    let mut args = limits(https_only);

    args.extend(
        [
            "--fail",
            "--fail-early",
            "--location",
            "--retry",
            "3",
            "--parallel",
            "--parallel-max",
            TRANSFERS,
            "--write-out",
            "%{urlnum}\\t%{exitcode}\\t%{errormsg}\\n",
            "--user-agent",
            USER_AGENT,
            "--config",
            "-",
        ]
        .map(String::from),
    );

    let output = run_curl(&args, Some(&config), command)?;

    if !output.status.success() {
        let urls: Vec<_> = files.iter().map(|(url, _)| *url).collect();

        return Err(failed_transfer(&urls, &output));
    }

    match files.iter().find(|(_, path)| !path.exists()) {
        Some((url, _)) => Err(format!("could not fetch {url}: {}", ending(&output))),
        None => Ok(()),
    }
}

/// What to say of a `curl` that failed to download `urls`: the address that failed and why, or
/// how `curl` itself ended.
fn failed_transfer(urls: &[&str], output: &Output) -> String {
    /// The exit code of a transfer that stopped because another one failed.
    const STOPPED_BY_ANOTHER: &str = "42";

    let report = String::from_utf8_lossy(&output.stdout);
    let failed = report.lines().find_map(|line| {
        let mut parts = line.splitn(3, '\t');
        let url = urls.get(parts.next()?.parse::<usize>().ok()?)?;
        let code = parts.next()?;

        (code != "0" && code != STOPPED_BY_ANOTHER).then_some((url, code, parts.next()?))
    });

    match (failed, urls) {
        (Some((url, code, why)), _) => format!("could not fetch {url}: curl: ({code}) {why}"),
        (None, [url]) => format!("could not fetch {url}: {}", ending(output)),
        (None, _) => format!(
            "could not fetch {} files, the first {}: {}",
            urls.len(),
            urls[0],
            ending(output)
        ),
    }
}

/// `text` as a quoted value of a `curl` config file.
fn quoted(text: &str) -> Result<String, String> {
    if text.contains(char::is_control) {
        return Err(format!("{text:?} has a control character"));
    }

    Ok(format!(
        "\"{}\"",
        text.replace('\\', "\\\\").replace('"', "\\\"")
    ))
}

/// Unpacks `archive`, a `.zip` or what [`untar`] takes, into the existing folder `dest`, for
/// `command`.
pub(crate) fn unpack(archive: &Path, dest: &Path, command: &str) -> Result<(), String> {
    let failed = |e: String| format!("could not unpack {}: {e}", archive.display());
    let mut start = Vec::new();
    let mut file = std::fs::File::open(archive).map_err(|e| failed(e.to_string()))?;

    std::io::Read::read_to_end(&mut std::io::Read::take(&mut file, 4), &mut start)
        .map_err(|e| failed(e.to_string()))?;

    if !crate::unzip::is_zip(&start) {
        return untar(archive, dest, command);
    }

    let bytes = std::fs::read(archive).map_err(|e| failed(e.to_string()))?;

    crate::unzip::unzip(&bytes, dest).map_err(failed)
}

/// Unpacks `archive` (`.tar`, `.tar.gz`, `.tar.xz`, and `.zip` on Windows) into the existing
/// folder `dest`, for `command`.
pub fn untar(archive: &Path, dest: &Path, command: &str) -> Result<(), String> {
    let mut tar = Command::new(tar_program()?);

    jacket_config::console::hidden(&mut tar);
    let output = tar
        .arg("-xf")
        .arg(archive)
        .arg("-C")
        .arg(dest)
        .output()
        .map_err(|e| spawn_error(&e, &Need::Tar, "tar", command))?;

    if output.status.success() {
        Ok(())
    } else {
        Err(format!(
            "could not unpack {}: {}",
            archive.display(),
            String::from_utf8_lossy(&output.stderr).trim()
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Answers `requests` requests at once: 404 for a path with `missing`, else with the path.
    fn echo(requests: usize) -> String {
        use std::io::{Read, Write};

        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();

        std::thread::spawn(move || {
            for _ in 0..requests {
                let mut stream = listener.accept().unwrap().0;

                std::thread::spawn(move || {
                    let mut request = [0; 4096];
                    let length = stream.read(&mut request).unwrap();
                    let request = String::from_utf8_lossy(&request[..length]).into_owned();
                    let path = request.split(' ').nth(1).unwrap();
                    let status = if path.contains("missing") {
                        "404 Not Found"
                    } else {
                        "200 OK"
                    };

                    // curl drops the other connections once a file fails.
                    let _ = write!(
                        stream,
                        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{path}",
                        path.len()
                    );
                });
            }
        });

        format!("http://{address}")
    }

    #[test]
    fn many_files_are_downloaded_to_their_own_paths() {
        let dir = test_support::TempDir::new("download-all");
        let server = echo(20);
        let hashes: Vec<_> = (0..20)
            .map(|n| crate::sha256::hex_of(format!("/{n}").as_bytes()))
            .collect();
        let files: Vec<_> = hashes
            .iter()
            .enumerate()
            .map(|(n, sha256)| Pinned {
                url: format!("{server}/{n}"),
                sha256,
                dest: dir.join(format!("a \"folder\" {}/{n}", n % 3).replace('"', QUOTE)),
            })
            .collect();

        download_all(&files, "jacket test").unwrap();

        for (n, file) in files.iter().enumerate() {
            assert_eq!(
                std::fs::read_to_string(&file.dest).unwrap(),
                format!("/{n}")
            );
        }

        // The server answers no more: the files are there.
        download_all(&files, "jacket test").unwrap();
    }

    /// A character of a path that `curl` needs escaped and the system allows.
    const QUOTE: &str = if cfg!(windows) {
        "'"
    } else {
        "\""
    };

    #[test]
    fn a_file_that_fails_is_named_and_nothing_is_left() {
        let dir = test_support::TempDir::new("download-all-failed");
        let server = echo(3);
        let hash = crate::sha256::hex_of(b"/a");
        let files = ["a", "missing", "b"].map(|name| Pinned {
            url: format!("{server}/{name}"),
            sha256: &hash,
            dest: dir.join(name),
        });
        let error = download_all(&files, "jacket test").unwrap_err();

        assert!(
            error.starts_with(&format!("could not fetch {server}/missing: curl: (22) ")),
            "{error}"
        );
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[test]
    fn a_curl_that_ends_without_a_report_says_how() {
        let ended = Command::new("curl")
            .arg("--no-such-option")
            .output()
            .unwrap();
        let silent = Output {
            stderr: Vec::new(),
            ..ended.clone()
        };
        let status = ended.status;

        assert_eq!(
            failed_transfer(&["https://h/f"], &silent),
            format!("could not fetch https://h/f: curl stopped with {status}")
        );
        assert_eq!(
            failed_transfer(&["https://h/f", "https://h/g"], &silent),
            format!("could not fetch 2 files, the first https://h/f: curl stopped with {status}")
        );
        assert!(failed_transfer(&["https://h/f"], &ended).contains("no-such-option"));
    }

    #[test]
    fn one_plain_address_among_several_is_refused() {
        let error = transfer(
            &[
                ("http://127.0.0.1:1/a", Path::new("a")),
                ("https://example.com/b", Path::new("b")),
            ],
            "jacket test",
        )
        .unwrap_err();

        assert_eq!(
            error,
            "refusing to fetch http://127.0.0.1:1/a: only https URLs are used"
        );
    }

    fn args(curl: &Curl) -> Vec<String> {
        curl.arguments().unwrap().0
    }

    #[test]
    fn a_request_is_https_only_unless_allowed() {
        let error = Curl::get("http://example.com/a", "jacket test")
            .run()
            .unwrap_err();

        assert_eq!(
            error,
            "refusing to fetch http://example.com/a: only https URLs are used"
        );
        let plain = args(&Curl::get("http://127.0.0.1:1/a", "jacket test").allow_http());

        assert!(!plain.contains(&"--proto".to_string()), "{plain:?}");
        let secure = args(&Curl::get("https://example.com/a", "jacket test"));

        assert!(
            secure.windows(2).any(|w| w == ["--proto", "=https"]),
            "{secure:?}"
        );
        assert!(secure.contains(&"--fail".to_string()));
        assert!(secure.contains(&"--location".to_string()));
    }

    #[test]
    fn a_request_gives_up_on_a_server_that_stops_answering() {
        let args = args(&Curl::get("https://example.com/a", "jacket test"));

        for pair in [
            ["--connect-timeout", CONNECT_SECONDS],
            ["--speed-limit", "1"],
            ["--speed-time", STALLED_SECONDS],
        ] {
            assert!(args.windows(2).any(|w| w == pair), "{pair:?} in {args:?}");
        }
    }

    #[test]
    fn a_secret_goes_through_standard_input_never_the_command_line() {
        let curl = Curl::get("https://example.com/a", "jacket test")
            .secret_header("Authorization", "Bearer abc");
        let (args, config) = curl.arguments().unwrap();

        assert!(args.iter().all(|arg| !arg.contains("abc")), "{args:?}");
        assert!(args.windows(2).any(|w| w == ["--config", "-"]));
        assert_eq!(
            config.as_deref(),
            Some("header = \"Authorization: Bearer abc\"\n")
        );
        let bad = Curl::get("https://example.com/a", "jacket test")
            .secret_header("Authorization", "a\"b");

        assert!(bad.arguments().is_err());
    }

    #[test]
    fn the_options_become_curl_flags() {
        let path = Path::new("/tmp/out");
        let curl = Curl::get("https://example.com/a", "jacket test")
            .include()
            .retry(3)
            .max_time(30)
            .header("Accept: application/json")
            .post_json("{}")
            .output(path);
        let args = args(&curl);

        for pair in [
            ["--retry", "3"],
            ["--max-time", "30"],
            ["--header", "Accept: application/json"],
            ["--data-binary", "{}"],
            ["--output", "/tmp/out"],
            ["--user-agent", USER_AGENT],
        ] {
            assert!(args.windows(2).any(|w| w == pair), "{pair:?} in {args:?}");
        }

        assert!(args.contains(&"--include".to_string()));
        assert!(!args.contains(&"--fail".to_string()));
        assert!(!args.contains(&"--location".to_string()));
    }

    #[test]
    fn curl_output_loses_its_interim_headers() {
        let text = "HTTP/1.1 100 Continue\r\n\r\nHTTP/2 304\r\nETag: \"x\"\r\n\r\n";
        let (status, headers, body) = parse_response(text).unwrap();

        assert_eq!(status, 304);
        assert_eq!(headers, [("etag".to_string(), "\"x\"".to_string())]);
        assert!(body.is_empty());
    }

    #[test]
    fn the_windows_tar_comes_from_system_root_never_a_guess() {
        let error = system_tar(None).unwrap_err();

        assert!(error.starts_with("SystemRoot is not set"), "{error}");
        assert_eq!(
            system_tar(Some("/win".into())).unwrap(),
            Path::new("/win").join("System32").join("tar.exe")
        );
    }

    /// Another process downloading the same file writes its own bytes; they are not this one's.
    #[test]
    fn a_download_leaves_another_ones_partial_file_alone() {
        let url = format!("{}/mine", echo(1));
        let dir = test_support::TempDir::new("download-partial");
        let other = dir.write("f.part", "theirs");
        let dest = dir.join("f");

        download(&url, None, &dest, "jacket test").unwrap();

        assert_eq!(std::fs::read_to_string(dest).unwrap(), "/mine");
        assert_eq!(std::fs::read_to_string(other).unwrap(), "theirs");
    }
}
