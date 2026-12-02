// test: only(.MACOS)
// FSEventStreamContext keeps its declared member order, which differs from the SDK's (`version` first,
// `copyDescription` last); FSEventStreamCreate passes the SDK its own layout.
#import "Basic";
N :: #import "macOS";

main :: () {
    info := type_info(N.FSEventStreamContext);

    print("size %\n", info.runtime_size);
    for info.members print("% %\n", it.name, it.offset_in_bytes);
}
