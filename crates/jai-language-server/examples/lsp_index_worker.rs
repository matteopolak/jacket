//! Measures what a language server's start costs on one project, in counts and not in time:
//! the compiles it starts, the blocks and bytes it asks the allocator for, and, once indexing
//! ends, the bytes it holds live against the bytes resident in RAM.
//!
//! `lsp_index_worker PROJECT_DIR OPEN_FILE STDLIB`; `-` opens no file, so no compile is kept for one. The project may be upstream code: run it
//! through `tools/lsp/index_sandbox.py`, which confines the process, never directly.
//!
//! It reads `/proc` for the resident sizes and counts the Unix server's allocator, so it runs on Unix only.

#[cfg(unix)]
mod unix {
    use std::path::PathBuf;

    use jai_language_server::large_alloc::LargeBlocksToOs;
    use jai_language_server::region::RegionAlloc;
    use jai_language_server::{JsonSession, Limits};
    use jaic::memory_limit::{CountingAllocator, arm, count_allocations, live, tally};
    use serde_json::json;

    /// The server's allocator (`main/unix.rs`), counted: every block of the process is in the counts.
    #[global_allocator]
    static ALLOCATOR: CountingAllocator<RegionAlloc<LargeBlocksToOs>> =
        CountingAllocator(RegionAlloc(LargeBlocksToOs));

    /// The resident bytes inside the regions' reserved range (from `/proc/self/smaps`), 0 where
    /// there is none.
    fn region_resident() -> u64 {
        let (from, to) = jai_language_server::region::reserved();
        let Ok(text) = std::fs::read_to_string("/proc/self/smaps") else {
            return 0;
        };
        let mut in_range = false;
        let mut total = 0;

        for line in text.lines() {
            let start = line
                .split_whitespace()
                .next()
                .and_then(|range| range.split_once('-'))
                .and_then(|(start, _)| usize::from_str_radix(start, 16).ok());

            if let Some(start) = start {
                in_range = (from..to).contains(&start);
            } else if in_range && let Some(rss) = line.strip_prefix("Rss:") {
                total += rss
                    .trim()
                    .trim_end_matches(" kB")
                    .parse::<u64>()
                    .unwrap_or(0)
                    * 1024;
            }
        }

        total
    }

    /// The resident bytes of the process (`/proc/self/statm`), 0 where there is none.
    fn resident() -> u64 {
        std::fs::read_to_string("/proc/self/statm")
            .ok()
            .and_then(|text| text.split_whitespace().nth(1)?.parse::<u64>().ok())
            .map_or(0, |pages| pages * 4096)
    }

    fn send(json: &mut JsonSession, message: &serde_json::Value) {
        json.handle_json(&message.to_string()).unwrap();
    }

    fn run() {
        let mut args = std::env::args_os().skip(1);
        let dir = PathBuf::from(args.next().expect("expected the project folder"));
        let open = args
            .next()
            .expect("expected the file to open, or - for none");
        let stdlib = PathBuf::from(args.next().expect("expected the stdlib"));
        let mut json = JsonSession::new(
            Limits::default(),
            test_support::lsp::environment_at(stdlib, None),
        );

        arm(usize::MAX / 2);
        count_allocations(true);
        let began = tally();

        json.record_compile_log(true);
        send(
            &mut json,
            &json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
                "capabilities": {},
                "initializationOptions": {"indexing": "all"},
                "workspaceFolders": [{
                    "uri": test_support::lsp::uri_of(&dir).as_str(), "name": "w"}]}}),
        );
        send(
            &mut json,
            &json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}),
        );

        if open != "-" {
            let open = PathBuf::from(open);

            send(
                &mut json,
                &json!({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {"textDocument": {
                    "uri": test_support::lsp::uri_of(&open).as_str(), "languageId": "jai",
                    "version": 1, "text": std::fs::read_to_string(&open).unwrap()}}}),
            );
        }

        for _ in 0..100_000 {
            if json.indexing_finished() && !json.has_background_work() {
                break;
            }

            if json.has_background_work() {
                json.background_work().unwrap();
            }
        }

        // As the server does when a compile ends: free pages go back to the system.
        jai_language_server::release_free_memory();
        std::thread::sleep(std::time::Duration::from_secs(2));

        let spent = tally().since(began);
        let programs = json
            .session()
            .compile_log()
            .iter()
            .map(|record| record.root.clone())
            .collect::<Vec<_>>();
        let mut distinct = programs.clone();

        distinct.sort();
        distinct.dedup();
        let (started, kept) = json.compile_counts();

        println!(
            "compiles started {started}, kept {kept}, programs compiled {}",
            distinct.len()
        );
        println!(
            "allocations {}, bytes requested {}",
            spent.allocations, spent.bytes
        );
        let held = jai_language_server::region::stats();

        println!(
            "live bytes {}, resident bytes {}, resident in regions {}",
            live(),
            resident(),
            region_resident()
        );
        println!(
            "regions {}, region blocks {}, region block bytes {}, region chunk bytes {}",
            held.regions, held.blocks, held.block_bytes, held.chunk_bytes
        );
    }

    pub(super) fn main() {
        std::thread::Builder::new()
            .stack_size(1 << 29)
            .spawn(run)
            .unwrap()
            .join()
            .expect("the worker failed");
    }
}

#[cfg(unix)]
fn main() {
    unix::main();
}

#[cfg(not(unix))]
fn main() {
    eprintln!("lsp_index_worker measures the Unix language server; run it on Linux");
    std::process::exit(2);
}
