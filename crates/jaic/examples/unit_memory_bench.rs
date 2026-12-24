//! Compiles one program a number of times, from source or from the units a process keeps in
//! memory, so a counter run once and twice shows what one more compile costs:
//! `unit_memory_bench <source|memory|units> <times> <stdlib> <program>`. `units` keeps the
//! units but not the lowered bodies.
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicU64;

use jaic::sema::unit_cache::UnitCache;
use jaic::sema::{Compiler, FileSystem, NativeFs, Options, ProgramSource};

struct Epoch(AtomicU64);

impl FileSystem for Epoch {
    fn read(&self, path: &Path) -> Option<Vec<u8>> {
        NativeFs.read(path)
    }

    fn is_file(&self, path: &Path) -> bool {
        NativeFs.is_file(path)
    }

    fn is_dir(&self, path: &Path) -> bool {
        NativeFs.is_dir(path)
    }

    fn canonical(&self, path: &Path) -> PathBuf {
        NativeFs.canonical(path)
    }

    fn is_native(&self) -> bool {
        true
    }

    fn stdlib_epoch(&self) -> Option<u64> {
        Some(self.0.load(std::sync::atomic::Ordering::Relaxed))
    }
}

fn compile(fs: &Arc<Epoch>, cache: Option<&Arc<UnitCache>>, stdlib: &Path, program: &Path) {
    let mut options = Options::host();

    options.import_paths = vec![stdlib.to_path_buf()];
    options.set_stdlib(&NativeFs, stdlib);
    options.unit_cache = cache.cloned();

    let mut compiler = Compiler::new(options, fs.clone());

    compiler
        .begin_sources(&[ProgramSource::File(program.to_path_buf())])
        .and_then(|()| compiler.finish_program())
        .expect("the program compiles");

    if cache.is_some() {
        compiler.fill_unit_cache(&[]);
    }

    eprintln!("units: {:?}", compiler.unit_uses);

    // As `jaic` does at exit: a process that ends next does not free the syntax trees piece by
    // piece, which would be counted into every compile measured here.
    std::mem::forget(compiler);
}

fn main() {
    jaic::knobs::set(jaic::knobs::Knobs {
        threads: Some(1),
        serial_parse: true,
        ..Default::default()
    });

    let args: Vec<String> = std::env::args().collect();
    let (stdlib, program) = (PathBuf::from(&args[3]), PathBuf::from(&args[4]));
    let times: usize = args[2].parse().unwrap();
    let fs = Arc::new(Epoch(AtomicU64::new(1)));
    let cache = (args[1] != "source").then(|| Arc::new(UnitCache::default()));

    // The first compile of the memory runs fills the cache; the rest are what is measured.
    for _ in 0..times {
        compile(&fs, cache.as_ref(), &stdlib, &program);

        if args[1] == "units"
            && let Some(cache) = &cache
        {
            cache.forget_bodies();
        }
    }
}
