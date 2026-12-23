// Each SHA extension instruction in a block that names `SHA`, and the same instruction in a
// block that does not. Operands are 16-byte values in memory.
#program_export "sha1rnds4_hw"
sha1rnds4_hw :: (abcd: *u32, we: *u32) #c_call {
    #asm SHA {
        movdqu.x s:, [abcd];
        movdqu.x w:, [we];
        sha1rnds4 s, w, 2;
        movdqu.x [abcd], s;
    }
}

#program_export "sha1nexte_hw"
sha1nexte_hw :: (e0: *u32, msg: *u32) #c_call {
    #asm SHA {
        movdqu.x s:, [e0];
        movdqu.x w:, [msg];
        sha1nexte s, w;
        movdqu.x [e0], s;
    }
}

#program_export "sha1msg1_hw"
sha1msg1_hw :: (a: *u32, b: *u32) #c_call {
    #asm SHA {
        movdqu.x s:, [a];
        movdqu.x w:, [b];
        sha1msg1 s, w;
        movdqu.x [a], s;
    }
}

#program_export "sha1msg2_hw"
sha1msg2_hw :: (a: *u32, b: *u32) #c_call {
    #asm SHA {
        movdqu.x s:, [a];
        movdqu.x w:, [b];
        sha1msg2 s, w;
        movdqu.x [a], s;
    }
}

#program_export "sha256rnds2_hw"
sha256rnds2_hw :: (cdgh: *u32, abef: *u32, wk: *u32) #c_call {
    #asm SHA {
        movdqu.x cd:, [cdgh];
        movdqu.x ab:, [abef];
        movdqu.x k:, [wk];
        sha256rnds2 cd, ab, k;
        movdqu.x [cdgh], cd;
    }
}

#program_export "sha256msg1_hw"
sha256msg1_hw :: (a: *u32, b: *u32) #c_call {
    #asm SHA {
        movdqu.x s:, [a];
        movdqu.x w:, [b];
        sha256msg1 s, w;
        movdqu.x [a], s;
    }
}

#program_export "sha256msg2_hw"
sha256msg2_hw :: (a: *u32, b: *u32) #c_call {
    #asm SHA {
        movdqu.x s:, [a];
        movdqu.x w:, [b];
        sha256msg2 s, w;
        movdqu.x [a], s;
    }
}

// A macro whose block names `SHA`, in a procedure whose own block does not: only the macro's
// instruction is the instruction.
sha_step :: (a: *u32, b: *u32) #expand {
    #asm SHA {
        movdqu.x s:, [a];
        movdqu.x w:, [b];
        sha256msg1 s, w;
        movdqu.x [a], s;
    }
}

#program_export "sha_macro_caller"
sha_macro_caller :: (a: *u32, b: *u32) #c_call {
    sha_step(a, b);

    #asm {
        movdqu.x s:, [a];
        movdqu.x w:, [b];
        sha256msg2 s, w;
        movdqu.x [a], s;
    }
}

// Without `SHA` the instruction is computed with ordinary operations.
#program_export "sha256msg1_plain"
sha256msg1_plain :: (a: *u32, b: *u32) #c_call {
    #asm {
        movdqu.x s:, [a];
        movdqu.x w:, [b];
        sha256msg1 s, w;
        movdqu.x [a], s;
    }
}
// Ours: jaic's x86-64 machine instruction encoding
