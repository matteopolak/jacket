#if OS == .WINDOWS {
    // The page size and allocation granularity fields of the Windows `SYSTEM_INFO` record, with
    // the rest as padding.
    // Sources: [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 1:54:26], [@jblow-stream-2021-03-29-compiler-thread-stuff, 2:59:09]
    SYSTEM_INFO :: struct {
        _pad0: u32;
        dwPageSize: u32;
        _pad1: [8] u32;
        dwAllocationGranularity: u32;
        _pad2: u32;
    }
}
