.section ".opd","aw"
.p2align 3
fiber_symbol jaic_fiber_switch
    .quad .jaic_fiber_switch, .TOC.@tocbase, 0
.p2align 3
fiber_symbol jaic_fiber_prepare
    .quad .jaic_fiber_prepare, .TOC.@tocbase, 0
.text
.p2align 4
fiber_symbol .jaic_fiber_switch
    mflr 0
    mfcr 5
    addi 1, 1, -320
    std 14, 0(1)
    std 15, 8(1)
    std 16, 16(1)
    std 17, 24(1)
    std 18, 32(1)
    std 19, 40(1)
    std 20, 48(1)
    std 21, 56(1)
    std 22, 64(1)
    std 23, 72(1)
    std 24, 80(1)
    std 25, 88(1)
    std 26, 96(1)
    std 27, 104(1)
    std 28, 112(1)
    std 29, 120(1)
    std 30, 128(1)
    std 31, 136(1)
    stfd 14, 144(1)
    stfd 15, 152(1)
    stfd 16, 160(1)
    stfd 17, 168(1)
    stfd 18, 176(1)
    stfd 19, 184(1)
    stfd 20, 192(1)
    stfd 21, 200(1)
    stfd 22, 208(1)
    stfd 23, 216(1)
    stfd 24, 224(1)
    stfd 25, 232(1)
    stfd 26, 240(1)
    stfd 27, 248(1)
    stfd 28, 256(1)
    stfd 29, 264(1)
    stfd 30, 272(1)
    stfd 31, 280(1)
    std 5, 288(1)
    std 0, 296(1)
    std 2, 304(1)
    std 1, 0(3)
    ld 1, 0(4)
    ld 14, 0(1)
    ld 15, 8(1)
    ld 16, 16(1)
    ld 17, 24(1)
    ld 18, 32(1)
    ld 19, 40(1)
    ld 20, 48(1)
    ld 21, 56(1)
    ld 22, 64(1)
    ld 23, 72(1)
    ld 24, 80(1)
    ld 25, 88(1)
    ld 26, 96(1)
    ld 27, 104(1)
    ld 28, 112(1)
    ld 29, 120(1)
    ld 30, 128(1)
    ld 31, 136(1)
    lfd 14, 144(1)
    lfd 15, 152(1)
    lfd 16, 160(1)
    lfd 17, 168(1)
    lfd 18, 176(1)
    lfd 19, 184(1)
    lfd 20, 192(1)
    lfd 21, 200(1)
    lfd 22, 208(1)
    lfd 23, 216(1)
    lfd 24, 224(1)
    lfd 25, 232(1)
    lfd 26, 240(1)
    lfd 27, 248(1)
    lfd 28, 256(1)
    lfd 29, 264(1)
    lfd 30, 272(1)
    lfd 31, 280(1)
    ld 5, 288(1)
    ld 0, 296(1)
    ld 2, 304(1)
    mtcr 5
    mtlr 0
    addi 1, 1, 320
    blr
.p2align 4
fiber_symbol .jaic_fiber_prepare
    rldicr 3, 3, 0, 59
    addi 3, 3, -432
    li 6, 0
    li 7, 54
    mtctr 7
    mr 8, 3
1:
    std 6, 0(8)
    addi 8, 8, 8
    bdnz 1b
    std 4, 0(3)
    std 5, 8(3)
    mflr 0
    bl 2f
2:
    mflr 9
    mtlr 0
    addi 9, 9, .Ljaic_fiber_trampoline - 2b
    std 9, 296(3)
    blr
.p2align 4
fiber_trampoline_label
    mr 3, 15
    ld 0, 0(14)
    ld 2, 8(14)
    ld 11, 16(14)
    mtctr 0
    bctrl
    trap
