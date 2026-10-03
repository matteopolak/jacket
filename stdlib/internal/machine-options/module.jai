// The x64 view of the `machine_options` bytes of a build-options struct: the words of CPU feature bits.
Words :: struct {
    features: struct {
        leaves: [11] u32;
    };
}
