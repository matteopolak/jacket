// test: only(.X64, reason = "x86-64 `#asm`")
// `syscall` with rax, rdi, rsi and rdx pinned: write(fd, data, count).
#program_export "machine_write"
machine_write :: (fd: s64, data: *u8, count: s64) -> s64 #c_call {
    result: s64 = ---;

    #asm SYSCALL_SYSRET {
        clobber_c:  gpr === c;
        clobber_11: gpr === 11;
        mov.q number: gpr === a, 1;
        mov.q third:  gpr === d, count;
        mov.q second: gpr === si, data;
        mov.q first:  gpr === di, fd;
        syscall clobber_c, clobber_11, number, third, first, second;
        mov result, number;
    }

    return result;
}

main :: () {}
// Ours: jaic's x86-64 machine instruction encoding
