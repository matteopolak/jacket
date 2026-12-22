// What SDL's headers write as macros that only a C preprocessor can express.

// Zeroes the interface structure `iface` and sets its `version` to its size, as SDL's `SDL_INIT_INTERFACE` does. SDL
// checks the version to tell which fields a caller knows.
//
// ```jai,only(linux, macos, windows) no_run
// storage: SDL_StorageInterface;
// SDL_INIT_INTERFACE(*storage);
// assert(storage.version == size_of(SDL_StorageInterface));
// ```
SDL_INIT_INTERFACE :: (iface: *$T) {
    iface.* = .{};
    iface.version = xx size_of(T);
}
