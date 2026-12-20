# Library comparison benchmarks

Benchmarks that run a Jacket library next to the community libraries it replaces, on the same inputs, with [`jacket bench`](../../tools/jacket-bench.md). Programs live in `benchmarks/compare/<name>/`; `tools/bench/library_compare.py` runs them, and `tools/bench/http_compare.py` runs the HTTP servers. Each module's page opens with a features table and the latest results: [Json](../../extensions/json.md#compared-with-other-libraries), [Regex](../../extensions/regex.md#compared-with-other-libraries), [Postgres](../../extensions/postgres.md#compared-with-other-libraries), [Hash_Map](../../extensions/hash-map.md#compared-with-other-libraries), [Protobuf](../../extensions/protobuf.md#compared-with-other-libraries), [Csv](../../extensions/csv.md#compared-with-other-libraries) and [Http server](../../extensions/http-server.md#compared-with-other-servers).

## Updating the results on a page

The results table on each page sits between two markers, named after the comparison:

```md
<!-- bench-results:json -->
...generated table and caption...
<!-- /bench-results:json -->
```

`--update-docs` rewrites what is between them after a run in which every benchmark succeeded, and leaves the rest of the page byte-identical. A run without it touches no docs. The runner finds the page by its opening marker and stops with an error when the marker is missing, appears twice, or the closing marker is missing or comes first. The caption under the table gives the units, the machine and OS, the date, the jacket commit (`+changes` when files outside `docs/` had uncommitted edits) and the command. The docs table leaves out the 95% intervals that `--out` keeps.

The commands that fill every page:

```sh
python3 tools/bench/library_compare.py json --libraries jacket,borrow,jaison,contiguous --update-docs
python3 tools/bench/library_compare.py regex --libraries jacket_static,jacket,uniform,rematch,rust,rust_dfa,re2,pcre2,ctre,hyperscan --update-docs
python3 tools/bench/library_compare.py hash-map --libraries hash_map,hash_table --per-item --update-docs
python3 tools/bench/library_compare.py csv --libraries jacket,jacket_borrow,jaicsv --update-docs
python3 tools/bench/library_compare.py protobuf --libraries jacket,borrow,unchecked,jai_protobuf --update-docs
python3 tools/bench/library_compare.py postgres --libraries jacket,libpq --update-docs
python3 tools/bench/http_compare.py --servers jacket,hyperserve,simplehttp --update-docs
```

Commit the pages with the change that moved the numbers. Run on a machine without builds or other benchmarks.

## Sandbox, naming and databases

- **Sandbox.** The community sources are third-party and unreviewed, so every build and run goes inside `bench.sandbox.Sandbox`: no network, limited reads, writes to a scratch folder. Postgres and HTTP use the `loopback` setting. Libraries are imported from `corpus/upstream` through `-import_dir`, never copied.
- **Native libraries.** A comparison with engines written in C, C++ or Rust keeps a `native/` folder (not copied into the project) with a `build.py` that builds one `libregexshim_<engine>` per engine and `benches/native-<library>.jai` files that bind them. The runner builds the shims for the `--libraries` it was given, removes the other `native-*.jai` files, and links the shims with `-link_arg`. They are our code and are built outside the sandbox, because the Rust crates and the pinned CTRE, RE2, Abseil, PCRE2 and Hyperscan sources need the network (RE2, PCRE2 and Hyperscan are built from the commits in `tools/test-data.toml`, never linked from what is installed); the benchmark process that loads them still runs inside it. A missing compiler, tool or library stops the build with the command that installs it.
- **Naming.** Benchmarks are called `WORKLOAD__LIBRARY` (`decode_api__jaison`). The driver makes one row per workload and one column per library, with ratios to the first `--libraries` entry. `--per-item` divides by `set_items`.
- **The loop.** Input is prepared before the timer, then a `for b` loop with input and result through `black_box`. Allocation is the same for every library, and a benchmark exits when a library rejects the input or returns a different count, so a failure path is never timed.
- **Database.** Postgres needs a server on `127.0.0.1:54329` (`PG_BENCH_URL` changes it) with a `bench` database loaded from `benchmarks/compare/postgres/setup.sql`, and `LIBPQ_DIR` naming the folder that holds `libpq` (nothing else is searched). The `point_select_tls` case needs TLS on, so the setup below makes a self-signed certificate. On macOS, `pg_ctl` stops with "postmaster became multithreaded" unless `LC_ALL` names a valid locale.

```sh
export LC_ALL=en_US.UTF-8
initdb -D "$DATA" -U postgres
openssl req -new -x509 -days 30 -nodes -subj /CN=localhost -keyout "$DATA/server.key" -out "$DATA/server.crt"
chmod 600 "$DATA/server.key" && echo "ssl = on" >> "$DATA/postgresql.conf"
pg_ctl -D "$DATA" -o "-h 127.0.0.1 -p 54329" -w start
createdb -h 127.0.0.1 -p 54329 -U postgres bench
psql -h 127.0.0.1 -p 54329 -U postgres bench -f benchmarks/compare/postgres/setup.sql
```

## Adding a comparison

- Add `benchmarks/compare/<name>/benches/<name>.jai` with `WORKLOAD__LIBRARY` benchmarks. List a library in `LOOPBACK` only when it talks to a local server. A shim only the scratch copy needs goes through `write_shims`.
- Check that every library gives the same answer before trusting a number.
- Put a features table and the `bench-results:<name>` markers at the top of the module's page, then run with `--update-docs`.

## Options and environment

- `--jacket` (default `target/release/jacket`), `--upstream` (default `corpus/upstream`), `--libraries`, `--per-item`, `--throughput`, `--bench-arguments`, `--compiler-flags`, `--json`, `--out`, `--update-docs`.
- `PG_BENCH_URL`, `LIBPQ_DIR` for the Postgres comparison.

## Requirements

`tools/bench/sandbox.py`, `jacket bench`, `Extensions/Testing`, the [upstream corpus](upstream-corpus.md), and for Postgres a local server and `libpq`. The regex comparison builds its engines, so it needs `git`, `cmake`, a C++ compiler, `pkg-config`, `cargo` and, for Hyperscan, `ragel` and the Boost headers.
