// The meaning of every byte of Base64 text, as a table indexed by the byte.
//
// A value from 0 to 63 is the position of the symbol in its alphabet. The other values say what a byte that is not a symbol means.

// A line feed, which decoding skips.
SKIPPED_SYMBOL :: 64;

// The padding `=`, which ends the text.
PADDING_SYMBOL :: 65;

// Any other byte.
INVALID_SYMBOL :: 66;

// The 64 symbols of the standard alphabet in value order.
STANDARD_SYMBOLS :: "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

// The table for the standard alphabet.
STANDARD_SYMBOL_VALUES :: #run symbol_values("ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/");

// The table for the URL-safe alphabet.
URL_SYMBOL_VALUES :: #run symbol_values("ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_");

// Builds the table for the 64 symbols of `alphabet`, in value order.
symbol_values :: (alphabet: string) -> [256] u8 {
    values: [256] u8;

    for byte: 0..255 values[byte] = INVALID_SYMBOL;
    for symbol, index: alphabet values[symbol] = cast(u8) index;

    values[#char "\n"] = SKIPPED_SYMBOL;
    values[#char "="] = PADDING_SYMBOL;

    return values;
}
