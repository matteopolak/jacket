main :: () {
    // This runner expects byte-exact LF output. The Windows backend must avoid
    // the CRT text mode's implicit newline translation.
    write_strings("o", "k", "\n");
}

// Cites: [@ivo-balbaert/the_way_to_jai, examples/05/5.8_write.jai:3]
//= exit 0
