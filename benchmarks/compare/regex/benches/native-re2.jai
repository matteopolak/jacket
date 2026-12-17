// RE2 on UTF-8 input; its `\w` and `\b` are ASCII only.
// A C-ABI shim (native/cpp or native/rust, built by native/build.py) bound with #foreign; see native-common.jai.
#import "Basic";
#import "Extensions/Testing";

re2_shim :: #library,system "regexshim_re2";

re2_compile :: (pattern: s32, text: *u8, length: u64) -> *void #foreign re2_shim "shim_re2_compile";
re2_free :: (re: *void) #foreign re2_shim "shim_re2_free";
re2_count_all :: (re: *void, text: *u8, length: u64) -> s64 #foreign re2_shim "shim_re2_count_all";
re2_match :: (re: *void, text: *u8, length: u64, captures: s32) -> s32 #foreign re2_shim "shim_re2_match";

re2_engine :: Engine.{
    compile = (pattern: int) -> *void {
        text := PATTERNS[pattern];
        return re2_compile(cast(s32) pattern, text.data, cast(u64) text.count);
    },
    free = (re: *void) {
        re2_free(re);
    },
    count_all = (re: *void, text: string) -> int {
        return cast(int) re2_count_all(re, text.data, cast(u64) text.count);
    },
    match = (re: *void, text: string, captures: bool) -> bool {
        return re2_match(re, text.data, cast(u64) text.count, cast(s32) captures) != 0;
    },
};

re2_patterns: Native_Patterns;

log_parse__re2 :: (b: *Bench) {
    native_log_parse(b, *re2_engine, *re2_patterns);
} @bench

log_filter__re2 :: (b: *Bench) {
    native_log_filter(b, *re2_engine, *re2_patterns);
} @bench

extract_emails__re2 :: (b: *Bench) {
    native_find(b, *re2_engine, *re2_patterns, EMAIL);
} @bench

extract_urls__re2 :: (b: *Bench) {
    native_find(b, *re2_engine, *re2_patterns, URL);
} @bench

search_names__re2 :: (b: *Bench) {
    native_find(b, *re2_engine, *re2_patterns, NAMES);
} @bench

search_ing__re2 :: (b: *Bench) {
    native_find(b, *re2_engine, *re2_patterns, ING);
} @bench

compile_email__re2 :: (b: *Bench) {
    native_compile(b, *re2_engine);
} @bench
