// test: only(.MACOS)
// A CFArray built from CFString values keeps count and order, and CF type IDs tell arrays and strings apart.
#import "Basic";
M :: #import "macOS";

make_cfstring :: (text: string) -> M.CFStringRef {
    return M.CFStringCreateWithBytes(null, text.data, text.count, M.kCFStringEncodingUTF8, 0);
}

main :: () {
    values: [3] *void;
    values[0] = make_cfstring("one");
    values[1] = make_cfstring("two");
    values[2] = make_cfstring("three");

    array := M.CFArrayCreate(null, *values[0], 3, *M.kCFTypeArrayCallBacks);

    assert(array != null);
    print("count: %\n", M.CFArrayGetCount(array));

    second := cast(M.CFStringRef) M.CFArrayGetValueAtIndex(array, 1);

    print("second length: %\n", M.CFStringGetLength(second));

    print("array type: %\n", M.CFGetTypeID(array) == M.CFArrayGetTypeID());
    print("string type: %\n", M.CFGetTypeID(second) == M.CFStringGetTypeID());
    print("array is not string: %\n", M.CFGetTypeID(array) != M.CFStringGetTypeID());
    print("retain count: %\n", M.CFGetRetainCount(array));

    M.CFRelease(array);
    for i: 0..2 M.CFRelease(values[i]);
}

// Ours: macOS framework binding generated from the headers
//= stdout
//| count: 3
//| second length: 3
//| array type: true
//| string type: true
//| array is not string: true
//| retain count: 1
