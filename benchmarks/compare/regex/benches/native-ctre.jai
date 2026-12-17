// CTRE, a C++20 header library that compiles each pattern with the program; the shim only picks one, so there is no compile benchmark. `\w` and `\b` are ASCII only.
// A C-ABI shim (native/cpp or native/rust, built by native/build.py) bound with #foreign; see native-common.jai.
#import "Basic";
#import "Extensions/Testing";

ctre_shim :: #library,system "regexshim_ctre";

ctre_compile :: (pattern: s32, text: *u8, length: u64) -> *void #foreign ctre_shim "shim_ctre_compile";
ctre_free :: (re: *void) #foreign ctre_shim "shim_ctre_free";
ctre_count_all :: (re: *void, text: *u8, length: u64) -> s64 #foreign ctre_shim "shim_ctre_count_all";
ctre_match :: (re: *void, text: *u8, length: u64, captures: s32) -> s32 #foreign ctre_shim "shim_ctre_match";

ctre_engine :: Engine.{
    compile = (pattern: int) -> *void {
        text := PATTERNS[pattern];
        return ctre_compile(cast(s32) pattern, text.data, cast(u64) text.count);
    },
    free = (re: *void) {
        ctre_free(re);
    },
    count_all = (re: *void, text: string) -> int {
        return cast(int) ctre_count_all(re, text.data, cast(u64) text.count);
    },
    match = (re: *void, text: string, captures: bool) -> bool {
        return ctre_match(re, text.data, cast(u64) text.count, cast(s32) captures) != 0;
    },
};

ctre_patterns: Native_Patterns;

log_parse__ctre :: (b: *Bench) {
    native_log_parse(b, *ctre_engine, *ctre_patterns);
} @bench

log_filter__ctre :: (b: *Bench) {
    native_log_filter(b, *ctre_engine, *ctre_patterns);
} @bench

extract_emails__ctre :: (b: *Bench) {
    native_find(b, *ctre_engine, *ctre_patterns, EMAIL);
} @bench

extract_urls__ctre :: (b: *Bench) {
    native_find(b, *ctre_engine, *ctre_patterns, URL);
} @bench

search_names__ctre :: (b: *Bench) {
    native_find(b, *ctre_engine, *ctre_patterns, NAMES);
} @bench

search_ing__ctre :: (b: *Bench) {
    native_find(b, *ctre_engine, *ctre_patterns, ING);
} @bench
