// test: only(.MACOS)
// FSEventStreamContext has the SDK's member order, `version` first and `copyDescription` last.
#import "Basic";
N :: #import "macOS";

main :: () {
    info := type_info(N.FSEventStreamContext);

    print("size %\n", info.runtime_size);
    for info.members print("% %\n", it.name, it.offset_in_bytes);
}
