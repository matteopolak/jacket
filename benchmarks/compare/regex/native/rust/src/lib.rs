// The Rust `regex` crate and regex-automata's dense DFA behind the C ABI of native/README.md (docs/maintainers/tools/library-comparisons.md).
// `shim_rust_*` is `regex`, `shim_rust_dfa_*` is the DFA: unanchored forward search, leftmost-first, match ends only,
// so it has no capture groups and no Unicode `\b`.
use regex::bytes::Regex;
use regex_automata::{
    dfa::{dense, Automaton, StartKind},
    util::syntax,
    Input, MatchKind,
};
use std::os::raw::{c_char, c_int, c_void};

unsafe fn bytes<'a>(text: *const c_char, len: usize) -> &'a [u8] {
    std::slice::from_raw_parts(text as *const u8, len)
}

#[no_mangle]
pub unsafe extern "C" fn shim_rust_compile(_id: c_int, pattern: *const c_char, len: usize) -> *mut c_void {
    let Ok(pattern) = std::str::from_utf8(bytes(pattern, len)) else { return std::ptr::null_mut() };
    match Regex::new(pattern) {
        Ok(re) => Box::into_raw(Box::new(re)) as *mut c_void,
        Err(_) => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn shim_rust_free(re: *mut c_void) {
    if !re.is_null() {
        drop(Box::from_raw(re as *mut Regex));
    }
}

#[no_mangle]
pub unsafe extern "C" fn shim_rust_count_all(re: *mut c_void, text: *const c_char, len: usize) -> i64 {
    (*(re as *const Regex)).find_iter(bytes(text, len)).count() as i64
}

/// 1 when `text` has a match; `captures` also reads the capture groups, as a program that uses them does.
#[no_mangle]
pub unsafe extern "C" fn shim_rust_match(re: *mut c_void, text: *const c_char, len: usize, captures: c_int) -> c_int {
    let re = &*(re as *const Regex);
    let text = bytes(text, len);
    (if captures != 0 { re.captures(text).is_some() } else { re.is_match(text) }) as c_int
}

type Dfa = dense::DFA<Vec<u32>>;

#[no_mangle]
pub unsafe extern "C" fn shim_rust_dfa_compile(_id: c_int, pattern: *const c_char, len: usize) -> *mut c_void {
    let Ok(pattern) = std::str::from_utf8(bytes(pattern, len)) else { return std::ptr::null_mut() };
    let built = dense::Builder::new()
        .configure(dense::Config::new().match_kind(MatchKind::LeftmostFirst).start_kind(StartKind::Unanchored))
        .syntax(syntax::Config::new())
        .build(pattern);
    match built {
        Ok(dfa) => Box::into_raw(Box::new(dfa)) as *mut c_void,
        Err(_) => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn shim_rust_dfa_free(re: *mut c_void) {
    if !re.is_null() {
        drop(Box::from_raw(re as *mut Dfa));
    }
}

#[no_mangle]
pub unsafe extern "C" fn shim_rust_dfa_count_all(re: *mut c_void, text: *const c_char, len: usize) -> i64 {
    let dfa = &*(re as *const Dfa);
    let text = bytes(text, len);
    let (mut count, mut pos) = (0i64, 0usize);
    while pos <= text.len() {
        match dfa.try_search_fwd(&Input::new(text).range(pos..)).unwrap() {
            Some(m) => {
                count += 1;
                pos = m.offset().max(pos + 1);
            }
            None => break,
        }
    }
    count
}

#[no_mangle]
pub unsafe extern "C" fn shim_rust_dfa_match(re: *mut c_void, text: *const c_char, len: usize, _captures: c_int) -> c_int {
    let dfa = &*(re as *const Dfa);
    dfa.try_search_fwd(&Input::new(bytes(text, len))).unwrap().is_some() as c_int
}
