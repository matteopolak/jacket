// test: only(.MACOS)
// FSEventStreamContext has the SDK's member order, `version` first and `copyDescription` last.
#import "Basic";
N :: #import "macOS";

main :: () {
    info := type_info(N.FSEventStreamContext);

    print("size %\n", info.runtime_size);
    for info.members print("% %\n", it.name, it.offset_in_bytes);
}

// Ours: macOS framework binding generated from the headers
//= stdout
//| size 40
//| version 0
//| info 8
//| retain 16
//| release 24
//| copyDescription 32
