// The function-like macros of the SDL headers, which have no symbol in the library.

// Loads the BMP file at `file`: `SDL_LoadBMP_RW` on `SDL_RWFromFile(file, "rb")`, closing the stream.
// Sources: [@mimhufford/jaidoku, jaidoku.jai:157]
SDL_LoadBMP :: (file: *u8) -> *SDL_Surface {
    return SDL_LoadBMP_RW(SDL_RWFromFile(file, "rb"), 1);
}

// Fills `version` with the version of the headers the bindings were made from.
SDL_VERSION :: (version: *SDL_version) {
    version.major = SDL_MAJOR_VERSION;
    version.minor = SDL_MINOR_VERSION;
    version.patch = SDL_PATCHLEVEL;
}

// The mask of mouse button `x`, counting from 1.
SDL_BUTTON :: (x: s32) -> u32 {
    return cast(u32) (1 << (x - 1));
}
