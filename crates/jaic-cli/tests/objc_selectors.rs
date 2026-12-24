//! Objective-C selectors in the stdlib name methods that exist and take the arguments they are
//! called with.
//!
//! A selector is a string, so the type-checker cannot see a wrong one: `convertPointToScreen`
//! called with an argument (the method is `convertPointToScreen:`) or a method the class does not
//! have both type-check and then stop the program with "unrecognized selector sent to instance".
//! These tests read every `sel_registerName("...")` in `stdlib/` and in the generated `Metal`:
//!
//! - every selector passed to a call must have one `:` per argument after it, and every selector
//!   table entry (`_sel.setTitle_ = sel_registerName("setTitle:")`) must be named after its
//!   selector, on every host;
//! - on macOS, every class or protocol a binding in `stdlib/` calls a selector on must have that
//!   method in the Objective-C runtime, except the gaps listed in
//!   `tests/compiler/objc-selectors.txt`. The selectors of `Metal` come from the macros of Apple's
//!   headers, which name methods of every macOS up to the newest.
use std::collections::BTreeSet;
use std::io::Read;
use std::path::{Path, PathBuf};

use test_support::TempDir;

fn stdlib() -> PathBuf {
    test_support::repo::stdlib().canonicalize().unwrap()
}

/// The generated declarations of `Metal`, which a checkout fills.
fn metal() -> PathBuf {
    let dir = test_support::repo::root().join("bindings/macos-arm64/Extensions/Bindings/Metal");

    assert!(
        dir.is_dir(),
        "{} is missing; write it with `jacket dep fill metal --out bindings`",
        dir.display()
    );
    dir
}

fn jai_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();

    entries.sort();

    for path in entries {
        if path.is_dir() {
            jai_files(&path, out);
        } else if path.extension().is_some_and(|x| x == "jai") && !is_appledouble_metadata(&path) {
            out.push(path);
        }
    }
}

/// Exclude only a named sidecar with a structurally valid `AppleDouble` v2 header.
/// Ordinary and malformed ._* Jai files still enter strict UTF-8 validation.
fn is_appledouble_metadata(path: &Path) -> bool {
    if !path
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.starts_with("._"))
    {
        return false;
    }

    let mut file = std::fs::File::open(path)
        .unwrap_or_else(|error| panic!("cannot read source candidate {}: {error}", path.display()));
    let size = file.metadata().unwrap().len();
    let mut header = [0; 26];

    if let Err(error) = file.read_exact(&mut header) {
        if error.kind() == std::io::ErrorKind::UnexpectedEof {
            return false;
        }

        panic!("cannot read source candidate {}: {error}", path.display());
    }

    // RFC1740 appendices A/B: big-endian magic, version, filler and entry count.
    if header[..8] != [0, 5, 0x16, 7, 0, 2, 0, 0] {
        return false;
    }

    let count = u16::from_be_bytes([header[24], header[25]]);
    let table_end = 26 + u64::from(count) * 12;

    if table_end > size {
        return false;
    }

    for _ in 0..count {
        let mut entry = [0; 12];

        file.read_exact(&mut entry).unwrap();
        let offset = u64::from(u32::from_be_bytes(entry[4..8].try_into().unwrap()));
        let length = u64::from(u32::from_be_bytes(entry[8..12].try_into().unwrap()));

        if length > 0 && (offset < table_end || offset + length > size) {
            return false;
        }
    }

    true
}

#[test]
fn source_discovery_preserves_source_and_excludes_appledouble_metadata() {
    let root = TempDir::new(&format!(
        "objc-source-discovery-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let source = root.join("module.jai");
    let named_source = root.join("._legitimate.jai");
    let invalid_source = root.join("invalid.jai");
    let metadata = root.join("._module.jai");

    std::fs::write(&source, "main :: () {}").unwrap();
    std::fs::write(&named_source, "value :: 17;").unwrap();
    std::fs::write(&invalid_source, [0xff]).unwrap();
    // RFC1740 AppleDouble v2 header with one opaque binary resource-fork entry.
    let mut header = vec![0; 26];

    header[..8].copy_from_slice(&[0, 5, 0x16, 7, 0, 2, 0, 0]);
    header[24..].copy_from_slice(&[0, 1]);
    header.extend_from_slice(&2_u32.to_be_bytes());
    header.extend_from_slice(&38_u32.to_be_bytes());
    header.extend_from_slice(&1_u32.to_be_bytes());
    header.push(0xff);
    std::fs::write(&metadata, header).unwrap();
    assert_eq!(
        std::fs::read_to_string(&metadata).unwrap_err().kind(),
        std::io::ErrorKind::InvalidData
    );
    let mut found = Vec::new();

    jai_files(&root, &mut found);
    assert!(found.contains(&source) && found.contains(&named_source));
    assert!(
        found.contains(&invalid_source),
        "invalid source must remain visible"
    );
    assert!(
        !found.contains(&metadata),
        "binary metadata is not a Jai source"
    );
    assert_eq!(
        std::fs::read_to_string(&invalid_source).unwrap_err().kind(),
        std::io::ErrorKind::InvalidData
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn source_discovery_retains_invalid_sidecar_named_sources() {
    let root = TempDir::new(&format!(
        "objc-invalid-discovery-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let invalid = root.join("._invalid.jai");
    let truncated = root.join("._truncated.jai");

    std::fs::write(&invalid, [0xff, 0xfe, 0xfd]).unwrap();
    std::fs::write(&truncated, [0, 5, 0x16, 7, 0, 2, 0, 0]).unwrap();
    let mut found = Vec::new();

    jai_files(&root, &mut found);
    assert_eq!(found.len(), 2);
    assert!(found.contains(&invalid) && found.contains(&truncated));
    assert!(std::fs::read_to_string(invalid).is_err());
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn source_discovery_does_not_hide_invalid_metadata_headers_or_plain_sources() {
    let root = TempDir::new(&format!(
        "objc-header-discovery-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let mut header = vec![0; 26];

    header[..8].copy_from_slice(&[0, 5, 0x16, 7, 0, 2, 0, 0]);
    header[24..].copy_from_slice(&[0, 1]);
    std::fs::write(root.join("._missing-table.jai"), &header).unwrap();
    header.extend_from_slice(&2_u32.to_be_bytes());
    header.extend_from_slice(&0_u32.to_be_bytes()); // Data must follow the entry table.
    header.extend_from_slice(&1_u32.to_be_bytes());
    std::fs::write(root.join("._bad-extent.jai"), &header).unwrap();
    std::fs::write(root.join("ordinary.jai"), &header).unwrap();
    let mut found = Vec::new();

    jai_files(&root, &mut found);
    assert_eq!(
        found.len(),
        3,
        "none of these candidates is known sidecar metadata"
    );
    std::fs::remove_dir_all(root).unwrap();
}

/// The end of the string literal that starts at `start` (just past its closing quote).
fn skip_string(s: &[u8], start: usize) -> usize {
    let mut i = start + 1;

    while i < s.len() && s[i] != b'"' {
        i += if s[i] == b'\\' {
            2
        } else {
            1
        };
    }

    i + 1
}

/// A literal selector: `sel_registerName(cast(*u8) "name\0")` or `sel_registerName("name")`.
struct Selector {
    name: String,
    /// Offset of `sel_registerName`.
    start: usize,
}

fn selectors(text: &str) -> Vec<Selector> {
    let s = text.as_bytes();
    let mut out = Vec::new();

    for alias in foreign_aliases(text, "sel_registerName") {
        let call = format!("{alias}(");
        let mut from = 0;

        while let Some(found) = text[from..].find(&call) {
            let start = from + found;

            from = start + call.len();

            let line = text[..start].rfind('\n').map_or(0, |at| at + 1);

            if text[line..start].trim_start().starts_with("//") {
                continue; // An example in a comment sends nothing.
            }

            let mut i = from;
            let skip_space = |i: &mut usize| {
                while *i < s.len() && s[*i].is_ascii_whitespace() {
                    *i += 1;
                }
            };

            skip_space(&mut i);

            if text[i..].starts_with("cast(*u8)") {
                i += "cast(*u8)".len();
                skip_space(&mut i);
            }

            if s.get(i) != Some(&b'"') {
                continue; // Not a literal: a selector built at run time.
            }

            let close = skip_string(s, i);
            let name = text[i + 1..close - 1].trim_end_matches("\\0").to_string();
            let mut j = close;

            skip_space(&mut j);

            if s.get(j) != Some(&b')') {
                continue;
            }

            out.push(Selector {
                name,
                start,
            });
        }
    }

    out.sort_by_key(|selector| selector.start);
    out
}

/// Foreign procedure spelling is independent of its native symbol. Follow
/// explicit aliases instead of depending on the generator's private names.
fn foreign_aliases(text: &str, symbol: &str) -> BTreeSet<String> {
    let mut names = BTreeSet::from([symbol.to_string()]);

    for line in text.lines() {
        let Some((declaration, foreign)) = line.split_once("#foreign") else {
            continue;
        };

        if !foreign
            .trim_end_matches(';')
            .trim()
            .ends_with(&format!("\"{symbol}\""))
        {
            continue;
        }

        if let Some((name, _)) = declaration.split_once("::") {
            let name = name.trim();

            if !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_') {
                names.insert(name.to_string());
            }
        }
    }

    names
}

/// The `(` of the call whose arguments contain `pos`, if `pos` is an argument of a call.
fn enclosing_call(s: &[u8], pos: usize) -> Option<usize> {
    let mut depth = 0;
    let mut i = pos;

    while i > 0 {
        i -= 1;

        match s[i] {
            b')' => depth += 1,
            b'(' if depth == 0 => return Some(i),
            b'(' => depth -= 1,
            b';' | b'{' | b'}' if depth == 0 => return None,
            _ => {}
        }
    }

    None
}

/// The top-level arguments of the call whose `(` is at `open`, and where each one starts.
fn call_arguments(text: &str, open: usize) -> Vec<(usize, String)> {
    let s = text.as_bytes();
    let mut args = Vec::new();
    let mut depth = 0;
    let mut start = open + 1;
    let mut i = open + 1;

    while i < s.len() {
        match s[i] {
            b'"' => {
                i = skip_string(s, i);
                continue;
            }
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' if depth == 0 => {
                args.push((start, text[start..i].trim().to_string()));
                break;
            }
            b')' | b']' | b'}' => depth -= 1,
            b',' if depth == 0 => {
                args.push((start, text[start..i].trim().to_string()));
                start = i + 1;
            }
            _ => {}
        }

        i += 1;
    }

    args
}

fn line_of(text: &str, pos: usize) -> usize {
    text[..pos].matches('\n').count() + 1
}

/// Who receives a selector: the methods of a class (`objc_getClass("X")` as the receiver) or of
/// its instances (`self` in a binding).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Receiver {
    class: String,
    instance: bool,
}

/// The struct whose body contains `pos`, if any.
fn enclosing_struct(text: &str, pos: usize) -> Option<String> {
    let s = text.as_bytes();
    let mut depth = 0;
    let mut i = pos;

    while i > 0 {
        i -= 1;

        match s[i] {
            b'}' => depth += 1,
            b'{' if depth > 0 => depth -= 1,
            b'{' => {
                let line_start = jaic::source::line_start(text, i);
                let head = &text[line_start..i];

                if let Some(at) = head.find(":: struct") {
                    return head[..at].split_whitespace().last().map(str::to_string);
                }
            }
            _ => {}
        }
    }

    None
}

/// The type of the `self` parameter of the procedure that contains `pos`.
fn self_type(text: &str, pos: usize) -> Option<String> {
    let header = text[..pos].rfind(":: (")?;
    let params_end = text[header..].find(')')? + header;
    let params = &text[header + 4..params_end];
    let ty = params
        .split(',')
        .find_map(|p| p.trim().strip_prefix("self:"))?
        .trim();

    Some(ty.to_string())
}

/// The Objective-C class `Objective_C.class` uses for a binding struct.
fn runtime_class(name: &str) -> &str {
    match name {
        "LightweightOpenGLView" => "NSOpenGLView",
        "LightweightRenderingView" | "LightweightMetalView" => "NSView",
        other => other,
    }
}

fn receiver(text: &str, call_pos: usize, receiver_arg: &str) -> Option<Receiver> {
    for alias in foreign_aliases(text, "objc_getClass") {
        if let Some(at) = receiver_arg.find(&format!("{alias}(")) {
            let rest = &receiver_arg[at..];
            let quote = rest.find('"')?;
            let name = rest[quote + 1..].split(['"', '\\']).next()?;

            return Some(Receiver {
                class: runtime_class(name).to_string(),
                instance: false,
            });
        }
    }

    if receiver_arg.trim_start_matches("cast(*void)").trim() != "self" {
        return None; // A local object: only its arity is checked.
    }

    let declared = self_type(text, call_pos).unwrap_or_default();
    let named = declared
        .strip_prefix('*')
        .map(str::trim)
        .filter(|t| !t.starts_with('$') && *t != "void")
        .map(|t| {
            let t = t.split('(').next().unwrap_or(t);
            t.rsplit('.').next().unwrap_or(t).to_string()
        });
    let class = match named {
        Some(class) => class,
        // `self: id`, `self: *void` or a polymorphic `self`: the struct the method is declared
        // in, else a method every object has.
        None => enclosing_struct(text, call_pos).unwrap_or_else(|| "NSObject".to_string()),
    };

    Some(Receiver {
        class: runtime_class(&class).to_string(),
        instance: true,
    })
}

/// A table entry `x.field = cast(T) sel_registerName("...")`: the field name. The selector must be
/// the value assigned, not an argument of a call on the right.
fn table_field(text: &str, sel_start: usize) -> Option<&str> {
    let line_start = jaic::source::line_start(text, sel_start);
    let head = &text[line_start..sel_start];
    let (target, value) = head.split_once('=')?;
    let target = target.trim();

    if target.ends_with(':') || value.starts_with('=') {
        return None; // A declaration (`x := ...`) or a comparison.
    }

    // What may stand between `=` and the selector: casts and a module prefix.
    let mut rest = value.trim();

    while let Some(after) = rest.strip_prefix("cast(") {
        rest = after.split_once(')')?.1.trim();
    }

    if !rest
        .chars()
        .all(|c| c.is_alphanumeric() || c == '_' || c == '.')
    {
        return None;
    }

    target.rsplit('.').next().filter(|f| !f.is_empty())
}

struct Uses {
    problems: Vec<String>,
    receivers: BTreeSet<(Receiver, String)>,
    calls: usize,
    tables: usize,
    literals: usize,
}

fn scan(root: &Path) -> Uses {
    let mut files = Vec::new();

    jai_files(root, &mut files);
    let mut uses = Uses {
        problems: Vec::new(),
        receivers: BTreeSet::new(),
        calls: 0,
        tables: 0,
        literals: 0,
    };

    for file in files {
        let text = std::fs::read_to_string(&file).unwrap_or_else(|error| {
            panic!(
                "cannot read Jai source {} as UTF-8: {error}",
                file.display()
            )
        });
        let s = text.as_bytes();
        let shown = file
            .strip_prefix(root.parent().unwrap())
            .unwrap()
            .display()
            .to_string();

        for sel in selectors(&text) {
            uses.literals += 1;
            let colons = sel.name.matches(':').count();
            let at = format!("{shown}:{}", line_of(&text, sel.start));

            if let Some(field) = table_field(&text, sel.start) {
                uses.tables += 1;

                if field != sel.name.replace(':', "_") {
                    uses.problems.push(format!(
                        "{at}: table entry `{field}` holds selector `{}`",
                        sel.name
                    ));
                }

                continue;
            }

            let Some(open) = enclosing_call(s, sel.start) else {
                uses.problems
                    .push(format!("{at}: `{}` is not in a call or a table", sel.name));
                continue;
            };

            uses.calls += 1;
            let args = call_arguments(&text, open);
            // The argument the selector is in: the last one that starts before it.
            let Some(index) = args.iter().rposition(|(start, _)| *start <= sel.start) else {
                continue;
            };
            let after = args.len() - index - 1;

            if after != colons {
                uses.problems.push(format!(
                    "{at}: `{}` takes {colons} argument(s) but is sent with {after}",
                    sel.name
                ));
            }

            if index > 0
                && let Some(r) = receiver(&text, sel.start, &args[index - 1].1)
            {
                uses.receivers.insert((r, sel.name.clone()));
            }
        }
    }

    uses
}

#[test]
fn selectors_take_the_arguments_they_are_sent_with() {
    for root in [stdlib(), metal()] {
        let uses = scan(&root);

        // Every discovered literal must be checked. Counts from another private
        // declaration/table organization are not a public ABI requirement.
        assert!(
            uses.literals > 0,
            "no selector was found in {}",
            root.display()
        );
        assert!(
            uses.problems.is_empty(),
            "{} selector(s) do not match their use:\n{}",
            uses.problems.len(),
            uses.problems.join("\n")
        );
    }
}

#[test]
fn a_selector_in_a_comment_is_not_a_use() {
    let text = "// `sel_registerName(\"length\")` names a selector.\n";

    assert!(selectors(text).is_empty());
}

#[test]
fn native_aliases_keep_selector_and_class_checks() {
    let text = "choose :: (name: *u8) -> *void #foreign runtime \"sel_registerName\";\nclass_lookup :: (name: *u8) -> *void #foreign runtime \"objc_getClass\";\nmain :: () { send(class_lookup(\"NSString\"), choose(\"stringWithBytes:length:encoding:\"), bytes, count, encoding); }";
    let found = selectors(text);

    assert_eq!(found.len(), 1);
    assert_eq!(found[0].name, "stringWithBytes:length:encoding:");
    let open = enclosing_call(text.as_bytes(), found[0].start).unwrap();
    let arguments = call_arguments(text, open);

    assert_eq!(arguments.len(), 5);
    assert_eq!(
        receiver(text, found[0].start, &arguments[0].1),
        Some(Receiver {
            class: "NSString".into(),
            instance: false
        })
    );
}

/// A Jai program that prints `missing <class> <instance|class> <selector>` for each method the
/// runtime lacks, and `unknown <class>` for names that are neither a class nor a protocol.
fn check_program(receivers: &BTreeSet<(Receiver, String)>) -> String {
    let mut entries = String::new();

    for (r, selector) in receivers {
        entries.push_str(&format!(
            "    .{{ \"{}\", \"{selector}\", {} }},\n",
            r.class, r.instance
        ));
    }

    format!(
        r#"#import "Basic";
#import "String";
libc :: #system_library "libc";
libobjc :: #system_library "libobjc";
dlopen :: (path: *u8, mode: s32) -> *void #foreign libc;
objc_getClass :: (name: *u8) -> *void #foreign libobjc;
objc_getProtocol :: (name: *u8) -> *void #foreign libobjc;
sel_registerName :: (name: *u8) -> *void #foreign libobjc;
class_getInstanceMethod :: (cls: *void, sel: *void) -> *void #foreign libobjc;
class_getClassMethod :: (cls: *void, sel: *void) -> *void #foreign libobjc;
Method_Description :: struct {{ name: *void; types: *u8; }}
protocol_getMethodDescription :: (p: *void, sel: *void, required: bool, instance: bool) -> Method_Description #foreign libobjc;
protocol_copyProtocolList :: (p: *void, count: *u32) -> **void #foreign libobjc;
c_free :: (p: *void) #foreign libc "free";
class_getSuperclass :: (cls: *void) -> *void #foreign libobjc;
class_copyPropertyList :: (cls: *void, count: *u32) -> **void #foreign libobjc;
property_getName :: (property: *void) -> *u8 #foreign libobjc;
property_getAttributes :: (property: *void) -> *u8 #foreign libobjc;
object_getClass :: (object: *void) -> *void #foreign libobjc;
class_respondsToSelector :: (cls: *void, sel: *void) -> bool #foreign libobjc;
objc_msgSend :: () #foreign libobjc;

Entry :: struct {{ class: string; selector: string; instance: bool; }}
ENTRIES :: Entry.[
{entries}];
FRAMEWORKS :: string.["Foundation", "AppKit", "QuartzCore", "Metal", "GameController"];

protocol_has :: (p: *void, sel: *void, instance: bool) -> bool {{
    for required: bool.[true, false] {{
        if protocol_getMethodDescription(p, sel, required, instance).name return true;
    }}
    count: u32;
    inherited := protocol_copyProtocolList(p, *count);
    defer c_free(inherited);
    for 0..cast(s64) count - 1 if protocol_has(inherited[it], sel, instance) return true;
    return false;
}}

// A declared property of `cls` or a superclass whose getter or setter is `selector`. Classes that
// implement their properties in a hidden subclass (Metal's descriptors) declare them here only.
// Class properties are declared on the metaclass.
property_declares :: (cls: *void, selector: string) -> bool {{
    c := cls;
    while c {{
        count: u32;
        properties := class_copyPropertyList(c, *count);
        defer c_free(properties);
        for 0..cast(s64) count - 1 {{
            name := to_string(property_getName(properties[it]));
            getter := name;
            capitalized := copy_temporary_string(name);
            capitalized[0] = to_upper(capitalized[0]);
            setter := tprint("set%:", capitalized);
            for attribute: split(to_string(property_getAttributes(properties[it])), ",") {{
                if attribute.count == 0 continue;
                if attribute[0] == #char "G" getter = slice(attribute, 1, attribute.count - 1);
                if attribute[0] == #char "S" setter = slice(attribute, 1, attribute.count - 1);
                if attribute == "R" setter = "";
            }}
            if selector == getter || selector == setter return true;
        }}
        c = class_getSuperclass(c);
    }}
    return false;
}}

// Class clusters (`NSString`) answer for the subclass `alloc` returns. The object is not
// initialized and not released, so no code of the class runs but `alloc`.
allocated_responds :: (cls: *void, sel: *void) -> bool {{
    send: (receiver: *void, selector: *void) -> *void #c_call;
    send = cast(type_of(send)) objc_msgSend;
    object := send(cls, sel_registerName("alloc"));
    return object && class_respondsToSelector(object_getClass(object), sel);
}}

main :: () {{
    for FRAMEWORKS {{
        path := tprint("/System/Library/Frameworks/%1.framework/%1\0", it);
        if !dlopen(path.data, 2) print("cannot load %\n", it);
    }}
    for ENTRIES {{
        class_name := tprint("%\0", it.class);
        sel := sel_registerName(tprint("%\0", it.selector).data);
        cls := objc_getClass(class_name.data);
        if cls {{
            method := ifx it.instance then class_getInstanceMethod(cls, sel) else class_getClassMethod(cls, sel);
            if method continue;
            if property_declares(ifx it.instance then cls else object_getClass(cls), it.selector) continue;
            if it.instance && allocated_responds(cls, sel) continue;
        }} else {{
            protocol := objc_getProtocol(class_name.data);
            if !protocol {{
                print("unknown %\n", it.class);
                continue;
            }}
            if protocol_has(protocol, sel, it.instance) continue;
        }}
        print("missing % % %\n", it.class, ifx it.instance then "instance" else "class", it.selector);
    }}
}}
"#
    )
}

/// The entry of a line of `tests/compiler/objc-selectors.txt` when the runtime of macOS `host`
/// lacks it: every entry, except one whose reason starts `since macOS <version>`, which that
/// version and newer ones have.
fn gap_on(line: &str, host: (u32, u32)) -> Option<String> {
    let (entry, reason) = line.split_once(" #").unwrap_or((line, ""));
    let entry = entry.trim();

    if entry.is_empty() || entry.starts_with('#') {
        return None;
    }

    if let Some(since) = reason.trim().strip_prefix("since macOS ") {
        let version = since.split([':', ' ', ',']).next().unwrap_or("");

        if parse_version(version).is_some_and(|since| host >= since) {
            return None;
        }
    }

    Some(entry.to_string())
}

/// `26` or `26.4` as `(major, minor)`.
fn parse_version(text: &str) -> Option<(u32, u32)> {
    let mut parts = text.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().map_or(Some(0), |m| m.parse().ok())?;

    Some((major, minor))
}

/// The version of macOS this test runs on.
fn host_macos_version() -> (u32, u32) {
    let output = std::process::Command::new("sw_vers")
        .arg("-productVersion")
        .output()
        .expect("sw_vers runs on macOS");

    parse_version(String::from_utf8_lossy(&output.stdout).trim()).expect("sw_vers prints a version")
}

#[test]
fn gaps_since_a_version_apply_to_older_systems_only() {
    let line = "unknown MTL4CommandQueue # since macOS 26: Metal 4";

    assert_eq!(
        gap_on(line, (15, 7)).as_deref(),
        Some("unknown MTL4CommandQueue")
    );
    assert_eq!(gap_on(line, (26, 0)), None);
    assert_eq!(
        gap_on("missing A class b # since macOS 26.4", (26, 1)).as_deref(),
        Some("missing A class b")
    );
    assert_eq!(
        gap_on("missing A class b # a scan limit", (27, 0)).as_deref(),
        Some("missing A class b")
    );
    assert_eq!(gap_on("# a comment", (27, 0)), None);
}

#[test]
fn selectors_exist_in_the_objective_c_runtime() {
    let uses = scan(&stdlib());
    let program = check_program(&uses.receivers);
    let dir = TempDir::new("objc-selectors");
    let source = dir.join("check.jai");

    std::fs::write(&source, program).unwrap();

    if !cfg!(target_os = "macos") {
        // Elsewhere there is no Objective-C runtime to ask; the program must still type-check.
        let output = test_support::jaic!()
            .arg("-check")
            .arg(&source)
            .args(["-os", "macos"])
            .output()
            .unwrap();

        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );

        return;
    }

    let output = test_support::jaic!()
        .arg("-interp")
        .arg(&source)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);

    assert!(
        output.status.success(),
        "{stdout}{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let listed_path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/compiler/objc-selectors.txt");
    let host = host_macos_version();
    let listed: BTreeSet<String> = std::fs::read_to_string(&listed_path)
        .unwrap()
        .lines()
        .filter_map(|line| gap_on(line, host))
        .collect();
    let found: BTreeSet<String> = stdout.lines().map(str::to_string).collect();
    let mut problems = Vec::new();

    for line in found.difference(&listed) {
        problems.push(format!("not in the runtime: {line}"));
    }

    for line in listed.difference(&found) {
        problems.push(format!(
            "found now, remove from tests/compiler/objc-selectors.txt: {line}"
        ));
    }

    assert!(
        problems.is_empty(),
        "{} of {} selector uses differ from tests/compiler/objc-selectors.txt:\n{}",
        problems.len(),
        uses.receivers.len(),
        problems.join("\n")
    );
}
