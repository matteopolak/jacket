//! Standard modules that moved. `jacket migrate` rewrites their imports from this
//! table, and the "module not found" error of an import it lists says the same.

/// A module that is imported by a new name.
pub struct MovedModule {
    /// The name `#import` took.
    pub from: &'static str,
    /// The module that has its declarations now.
    pub to: &'static str,
    /// Declarations that are called something else in `to`.
    pub renamed: &'static [Renamed],
}

/// A declaration with a new name.
pub struct Renamed {
    pub from: &'static str,
    pub to: &'static str,
    /// An argument the new procedure takes before the old one's. A use that is not a call has
    /// no rewrite then.
    pub first_argument: Option<&'static str>,
}

const fn rename(from: &'static str, to: &'static str) -> Renamed {
    Renamed {
        from,
        to,
        first_argument: None,
    }
}

const fn moved(from: &'static str, to: &'static str) -> MovedModule {
    MovedModule {
        from,
        to,
        renamed: &[],
    }
}

/// Every moved module. A module that moves needs one row here.
pub static MOVED_MODULES: &[MovedModule] = &[
    moved("Extensions/SDL3", "Extensions/Bindings/SDL3"),
    moved("Extensions/Raylib", "Extensions/Bindings/Raylib"),
    moved("Extensions/Environment", "Extensions/System"),
    moved("Extensions/Utf8", "Extensions/Text"),
    moved("Extensions/Byte_Search", "Extensions/Text"),
    MovedModule {
        renamed: &[
            rename("Session", "Child"),
            rename("open_session", "open_child"),
            rename("read_session", "read_child"),
            rename("write_session", "write_child"),
            rename("resize_session", "resize_child"),
            rename("close_session", "close_child"),
        ],
        ..moved("Extensions/Pty", "Extensions/Terminal")
    },
    moved("Extensions/Audio_Stream", "Extensions/Audio"),
    moved("Extensions/Simple_Package", "Extensions/Archive"),
    moved("Extensions/Build_Settings", "Extensions/Build_Profile"),
    MovedModule {
        renamed: &[
            rename("Unicode_Text_Error", "Unicode_Error"),
            rename("Unicode_Text_Error_Kind", "Unicode_Error_Kind"),
            rename("Unicode_Text_Options", "Unicode_Options"),
        ],
        ..moved("Extensions/Unicode_Text", "Extensions/Unicode")
    },
    MovedModule {
        renamed: &[rename("fini", "free")],
        ..moved("Extensions/Frame_Arena", "Extensions/Allocators")
    },
    MovedModule {
        renamed: &[rename("fini", "free"), rename("release", "free")],
        ..moved("Extensions/Stack_Allocator", "Extensions/Allocators")
    },
    MovedModule {
        renamed: &[rename("fini", "free"), rename("release", "free")],
        ..moved("Extensions/Tlsf", "Extensions/Allocators")
    },
    MovedModule {
        renamed: &[rename("release_heap", "free")],
        ..moved("Extensions/Mimalloc", "Extensions/Allocators")
    },
    MovedModule {
        renamed: &[Renamed {
            from: "crc64",
            to: "checksum",
            first_argument: Some(".CRC64"),
        }],
        ..moved("Crc", "Extensions/Digest")
    },
];

/// A declaration that moved to another module, while the module it left is still there.
pub struct MovedDeclaration {
    pub name: &'static str,
    /// The module that had it.
    pub from: &'static str,
    /// The module that has it now.
    pub to: &'static str,
}

/// Every declaration that moved on its own. A declaration that moves needs one row here.
pub static MOVED_DECLARATIONS: &[MovedDeclaration] = &[MovedDeclaration {
    name: "free_package",
    from: "Extensions/Assets",
    to: "Extensions/Archive",
}];

/// The row of the module once imported as `name`.
///
/// ```
/// let row = jaic::moved_modules::moved_module("Extensions/SDL3").unwrap();
///
/// assert_eq!(row.to, "Extensions/Bindings/SDL3");
/// assert!(jaic::moved_modules::moved_module("Basic").is_none());
/// ```
pub fn moved_module(name: &str) -> Option<&'static MovedModule> {
    MOVED_MODULES.iter().find(|m| m.from == name)
}
