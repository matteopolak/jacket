//! The reader `-interp` uses for Windows import libraries (`.lib` archives of COFF import
//! objects, crates/jaic/src/interp/native/windows_imports.rs), on arbitrary bytes.
//!
//! The first byte picks the CPU the interpreter runs as; the rest is the archive. Every input
//! reads or is an error. What a read archive gives is safe to act on: each provider is a bare
//! file name (the interpreter loads it by that name, so a path would load another file), each
//! import names a provider the archive lists, and choosing an import by its symbol never panics.
use crate::coff_imports::{ImportTarget, archive};

/// The CPUs `-interp` runs on Windows: x86, x64, ARM64 and ARM64EC.
const MACHINES: [u16; 4] = [0x14c, 0x8664, 0xaa64, 0xa641];

pub fn windows_imports(data: &[u8]) {
    let Some((&pick, bytes)) = data.split_first() else {
        return;
    };
    let machine = MACHINES[usize::from(pick) % MACHINES.len()];
    let Ok(read) = archive(bytes, machine) else {
        return;
    };

    for provider in &read.providers {
        assert!(
            !provider.is_empty()
                && !provider.contains(['/', '\\', ':'])
                && provider != "."
                && provider != "..",
            "provider `{provider}` is not a bare file name"
        );
    }

    for import in &read.imports {
        assert!(
            read.providers
                .iter()
                .any(|p| p.eq_ignore_ascii_case(&import.provider)),
            "import `{}` names provider `{}`, which the archive does not list",
            import.symbol,
            import.provider
        );

        if let ImportTarget::Name(name) = &import.target {
            assert!(
                !name.is_empty(),
                "import `{}` has no export name",
                import.symbol
            );
        }

        let _ = read.select(&import.symbol);
    }
}
