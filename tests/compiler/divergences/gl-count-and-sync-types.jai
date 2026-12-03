// GLsizeiptr is a signed 64-bit size, GLsync a pointer to an opaque sync object and GLboolean a
// one-byte boolean. GLsizei is a 32-bit count that stays unsigned, so programs can pass `u32` counts.

#import "Basic";

#if OS == .WINDOWS || OS == .LINUX || OS == .MACOS {
    #import "GL";
}

main :: () {
    #if OS == .WINDOWS || OS == .LINUX || OS == .MACOS {
        count: GLsizei = 0xffffffff;
        size: GLsizeiptr = -1;
        sync: GLsync = null;
        flag: GLboolean = true;

        print("% % % % % %\n", count, size, sync, flag, type_info(GLsync).type, (cast(*Type_Info_Integer) type_info(GLsizei)).signed);
        assert(count > 0);
        assert(type_info(GLsizei).type == .INTEGER);
        assert(!(cast(*Type_Info_Integer) type_info(GLsizei)).signed);
        assert(size < 0);
        assert(sync == null);
        assert(flag);
        assert(type_info(GLsync).type == .POINTER);
    }

    print("ok\n");
}
