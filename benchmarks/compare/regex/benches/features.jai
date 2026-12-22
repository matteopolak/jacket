// What the other libraries here cannot run, over generated text with a fixed seed: Unicode scripts,
// `\b`, case-insensitive literals and typed captures. The other libraries' benchmarks don't run these, so each workload has
// `jacket_static` (Regex.Static) and `jacket` (Regex.compile); each benchmark checks its count
// against the one `jacket` finds. Patterns are compiled before the timer starts.
// Run it through tools/bench/library_compare.py with the other regex benchmarks.
#import "Basic";
#import "Extensions/Testing";
Feature :: #import "Extensions/Regex";

DATE_PATTERN :: "[0-9]{4}-[0-9]{2}-[0-9]{2}";
GREEK_PATTERN :: "\\p{Greek}+";
WORD_PATTERN :: "\\b\\w+\\b";
NOCASE_PATTERN :: "(?i)HELLO";
LITERAL_PATTERN :: "the";
TYPED_PATTERN :: "(?<year>[0-9]{4})-(?<month>[0-9]{2})-(?<day>[0-9]{2})";

Date_Static :: Feature.Static(DATE_PATTERN);
Greek_Static :: Feature.Static(GREEK_PATTERN);
Word_Static :: Feature.Static(WORD_PATTERN);
Nocase_Static :: Feature.Static(NOCASE_PATTERN);
Literal_Static :: Feature.Static(LITERAL_PATTERN);
Typed_Static :: Feature.Static(TYPED_PATTERN);

feature_patterns :: string.[DATE_PATTERN, GREEK_PATTERN, WORD_PATTERN, NOCASE_PATTERN, LITERAL_PATTERN, TYPED_PATTERN];
FEATURE_DATE :: 0;
FEATURE_GREEK :: 1;
FEATURE_WORD :: 2;
FEATURE_NOCASE :: 3;
FEATURE_LITERAL :: 4;
FEATURE_TYPED :: 5;

feature_re: [feature_patterns.count] Feature.Regex;
feature_expected: [feature_patterns.count] int;
feature_text: string;
feature_ready := false;
feature_seed: u64 = 20261217;

feature_next :: (range: int) -> int {
    feature_seed = feature_seed * 6364136223846793005 + 1442695040888963407;
    return cast(int) ((feature_seed >> 33) % cast(u64) range);
}

FEATURE_WORDS :: string.["the", "of", "and", "to", "in", "was", "that", "it", "with", "as", "for", "at", "on", "which", "have", "not", "from", "were", "there", "would", "running", "morning", "nothing", "Sherlock", "Holmes", "Watson", "καλημέρα", "ελληνικά", "κόσμος", "привет", "世界", "café"];

feature_prepare :: () {
    if feature_ready return;

    builder: String_Builder;

    while builder_string_length(*builder) < 1_000_000 {
        roll := feature_next(60);

        if roll == 0 {
            print(*builder, "%-%-% ", 1990 + feature_next(40), 10 + feature_next(3), 10 + feature_next(19));
        } else if roll == 1 {
            append(*builder, "Hello ");
        } else {
            append(*builder, FEATURE_WORDS[feature_next(FEATURE_WORDS.count)]);
            append(*builder, " ");
        }
    }

    feature_text = builder_to_string(*builder);

    for pattern, index: feature_patterns {
        re, error := Feature.compile(pattern);

        assert(error.kind == .NONE, "Jacket could not compile %", pattern);
        feature_re[index] = re;
        feature_expected[index] = feature_find_all(*feature_re[index], feature_text);
    }

    feature_ready = true;
}

feature_find_all :: (re: *Feature.Regex, text: string) -> int {
    matches := Feature.find_all(re, text);
    count := matches.count;
    array_free(matches);
    return count;
}

feature_static_find_all :: ($R: Type, text: string) -> int {
    matches := Feature.find_all(R, text);
    count := matches.count;
    array_free(matches);
    return count;
}

feature_require :: (got: int, want: int) {
    if got != want {
        print("the benchmark found % matches where the first run found %\n", got, want);
        exit(1);
    }
}

// ----------------------------------------------------------------------------- find all

search_dates__jacket_static :: (b: *Bench) {
    feature_prepare();
    set_bytes(b, feature_text.count);
    for b feature_require(feature_static_find_all(Date_Static, feature_text), feature_expected[FEATURE_DATE]);
} @bench

search_dates__jacket :: (b: *Bench) {
    feature_prepare();
    set_bytes(b, feature_text.count);
    for b feature_require(feature_find_all(*feature_re[FEATURE_DATE], feature_text), feature_expected[FEATURE_DATE]);
} @bench

search_greek__jacket_static :: (b: *Bench) {
    feature_prepare();
    set_bytes(b, feature_text.count);
    for b feature_require(feature_static_find_all(Greek_Static, feature_text), feature_expected[FEATURE_GREEK]);
} @bench

search_greek__jacket :: (b: *Bench) {
    feature_prepare();
    set_bytes(b, feature_text.count);
    for b feature_require(feature_find_all(*feature_re[FEATURE_GREEK], feature_text), feature_expected[FEATURE_GREEK]);
} @bench

search_words__jacket_static :: (b: *Bench) {
    feature_prepare();
    set_bytes(b, feature_text.count);
    for b feature_require(feature_static_find_all(Word_Static, feature_text), feature_expected[FEATURE_WORD]);
} @bench

search_words__jacket :: (b: *Bench) {
    feature_prepare();
    set_bytes(b, feature_text.count);
    for b feature_require(feature_find_all(*feature_re[FEATURE_WORD], feature_text), feature_expected[FEATURE_WORD]);
} @bench

search_nocase__jacket_static :: (b: *Bench) {
    feature_prepare();
    set_bytes(b, feature_text.count);
    for b feature_require(feature_static_find_all(Nocase_Static, feature_text), feature_expected[FEATURE_NOCASE]);
} @bench

search_nocase__jacket :: (b: *Bench) {
    feature_prepare();
    set_bytes(b, feature_text.count);
    for b feature_require(feature_find_all(*feature_re[FEATURE_NOCASE], feature_text), feature_expected[FEATURE_NOCASE]);
} @bench

search_literal__jacket_static :: (b: *Bench) {
    feature_prepare();
    set_bytes(b, feature_text.count);
    for b feature_require(feature_static_find_all(Literal_Static, feature_text), feature_expected[FEATURE_LITERAL]);
} @bench

search_literal__jacket :: (b: *Bench) {
    feature_prepare();
    set_bytes(b, feature_text.count);
    for b feature_require(feature_find_all(*feature_re[FEATURE_LITERAL], feature_text), feature_expected[FEATURE_LITERAL]);
} @bench

// ----------------------------------------------------------------------------- typed captures

capture_dates__jacket_static :: (b: *Bench) {
    feature_prepare();
    set_bytes(b, feature_text.count);

    for b {
        all := Feature.captures_all(Typed_Static, feature_text);
        sum := 0;

        for all sum += cast(int) it.year + cast(int) it.month + cast(int) it.day;

        black_box(sum);
        feature_require(all.count, feature_expected[FEATURE_TYPED]);
        array_free(all);
    }
} @bench

capture_dates__jacket :: (b: *Bench) {
    feature_prepare();
    set_bytes(b, feature_text.count);

    for b {
        all := Feature.captures_all(*feature_re[FEATURE_TYPED], feature_text);
        sum := 0;

        for all {
            year, _ := Feature.group(it, "year");
            sum += year.count;
        }

        black_box(sum);
        feature_require(all.count, feature_expected[FEATURE_TYPED]);
        array_free(all);
    }
} @bench
