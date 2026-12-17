//! The text actions compile to the clipboard calls of the Linux backend; nothing is executed.
//!
//! Ours: how jaic targets, hosts and links platforms, and its native runtime
use std::path::PathBuf;
use std::sync::Arc;

use jaic::sema::{Compiler, NativeFs, Options};
use jaic::target::{TargetCpu, TargetOs};

#[test]
fn public_getrect_text_actions_reach_canonical_linux_clipboard_calls() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");

    for cpu in [TargetCpu::X64, TargetCpu::Arm64] {
        let mut options = Options::host();

        jaic::target::select_os_cpu(&mut options, Some(TargetOs::Linux), Some(cpu));
        options.preload = Some(root.join("stdlib/prelude/module.jai"));
        options.import_paths = vec![root.join("stdlib")];
        let mut compiler = Compiler::new(options, Arc::new(NativeFs));
        let input = root.join("stdlib/GetRect/tests/clipboard-text-actions-linux.jai");

        if let Err(error) = compiler.compile_program(&input) {
            panic!("{}", error.render(&compiler.src.sources));
        }

        for symbol in [
            "portable_clipboard_text",
            "portable_clipboard_read",
            "portable_clipboard_free",
        ] {
            assert!(
                compiler
                    .out
                    .program
                    .foreigns
                    .iter()
                    .any(|foreign| foreign.symbol == symbol),
                "public text action did not reach canonical {symbol} for {cpu:?}"
            );
        }
    }
}
