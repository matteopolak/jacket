#scope_export
// Reads a lane of a hash register and loads the seed, written on `#asm` vector registers.
//
// Parameters `h0` to `h7` are the eight state registers.

// Reads 64-bit lane `INDEX` (0 or 1) of a 128-bit register.
//
// ```jai,ignore
// low := MeowU64From(hash, 0);
// ```
// Sources: [@gufnz/jaimodules-jai_parser, service/digest.jai:42], [@gmoshkin/dotfiles, jai/pageview.jai:8929], [@fda0/treasure, src/shared/base_hash.jai:9]
MeowU64From :: (value: Lanes.Lane, $INDEX: s64) -> u64 #expand {
    result: u64;
    #assert INDEX >= 0 && INDEX < 2;
    #asm { pextrq result, value, INDEX; }
    return result;
}

// Loads the seed into the eight state registers.
// Sources: [@gufnz/jaimodules-jai_parser, service/digest.jai:48], [@gmoshkin/dotfiles, jai/pageview.jai:8914], [@fda0/treasure, src/shared/base_hash.jai:19]
MeowBegin :: (Seed: [128] u8, h0: Lanes.Lane, h1: Lanes.Lane, h2: Lanes.Lane, h3: Lanes.Lane, h4: Lanes.Lane, h5: Lanes.Lane, h6: Lanes.Lane, h7: Lanes.Lane) #expand {
    seed := Seed.data;

    #asm {
        movdqu.x h0, [seed];
        movdqu.x h1, [seed + 16];
        movdqu.x h2, [seed + 32];
        movdqu.x h3, [seed + 48];
        movdqu.x h4, [seed + 64];
        movdqu.x h5, [seed + 80];
        movdqu.x h6, [seed + 96];
        movdqu.x h7, [seed + 112];
    }
}
