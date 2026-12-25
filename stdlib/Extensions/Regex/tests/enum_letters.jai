// A group of words becomes an enum only if the enum can name every text the group matches. A class
// with a letter outside ASCII is not one letter in either case, so its group stays a string.

// Ours: a typed group keeps every text its pattern matches
#import "Basic";
Regex :: #import "Extensions/Regex";

Answer :: Regex.Static("(?<word>[yYé]es|no)");
Cased :: Regex.Static("(?i)(?<word>sky|no)");

main :: () {
    answer, ok := Regex.parse(Answer, "ées");

    assert(ok && answer.word == "ées");

    // `(?i)s` and `(?i)k` also match U+017F and U+212A, and the words are still an enum.
    cased, cased_ok := Regex.parse(Cased, "SkY");

    assert(cased_ok && cased.word == .SKY);
}

//= exit 0
