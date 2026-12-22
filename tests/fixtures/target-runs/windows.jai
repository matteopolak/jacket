#import "Basic";
#import "Windows";

check :: () -> bool {
    assert(GetCurrentProcessId() != 0);
    size: u32 = 0x10000;

    assert(SetThreadStackGuarantee(*size) != 0);
    info: CONSOLE_SCREEN_BUFFER_INFO;

    GetConsoleScreenBufferInfo(GetStdHandle(STD_OUTPUT_HANDLE), *info);
    buffer: [512] u16;
    short: [2] u16 = .[#char ".", 0];
    n := GetLongPathNameW(short.data, buffer.data, buffer.count);

    assert(n == 1, "%", n);
    sleep_milliseconds(1);
    print("windows ok %\n", OS);

    return true;
}

#run check();
main :: () {}
