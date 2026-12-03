// The GL types keep the C header's definitions: GLsizei is a signed 32-bit count, GLsizeiptr a signed
// 64-bit size, GLsync a pointer to an opaque sync object and GLboolean a one-byte boolean.

#import "Basic";

#if OS == .WINDOWS || OS == .LINUX || OS == .MACOS {
    #import "GL";
}

main :: () {
    #if OS == .WINDOWS || OS == .LINUX || OS == .MACOS {
        count: GLsizei = -1;
        size: GLsizeiptr = -1;
        sync: GLsync = null;
        flag: GLboolean = true;

        print("% % % % %\n", count, size, sync, flag, type_info(GLsync).type);
        assert(count < 0);
        assert(size < 0);
        assert(sync == null);
        assert(flag);
        assert(type_info(GLsync).type == .POINTER);
    }

    print("ok\n");
}
