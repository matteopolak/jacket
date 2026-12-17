// test: only(.WINDOWS)
// The Win32 values this extension relies on, from the Windows SDK headers (winuser.h, imm.h,
// commdlg.h, shlobj_core.h). The window procedure and file dialog use the numbers 0x0111, 0x800,
// 8, 0x80 and the OFN_* flags literally, so they must equal the named constants checked here.
#load "../module.jai";

main :: () {
    // winuser.h window messages.
    #assert(W.WM_QUIT == 0x0012);
    #assert(W.WM_NCDESTROY == 0x0082);
    #assert(W.WM_IME_ENDCOMPOSITION == 0x010E);
    #assert(W.WM_IME_COMPOSITION == 0x010F);
    #assert(W.WM_COMMAND == 0x0111);
    #assert(W.PM_REMOVE == 0x0001);

    // imm.h composition string flags (lParam of WM_IME_COMPOSITION, ImmGetCompositionString index).
    #assert(W.GCS_COMPSTR == 0x0008);
    #assert(W.GCS_COMPATTR == 0x0010);
    #assert(W.GCS_CURSORPOS == 0x0080);
    #assert(W.GCS_RESULTSTR == 0x0800);
    #assert(W.CFS_POINT == 0x0002);
    #assert(cast(s64) W.NI_COMPOSITIONSTR == 0x0015);
    #assert(cast(s64) W.CPS_CANCEL == 0x0004);

    // winuser.h accelerator and menu flags, and the window procedure slot of SetWindowLongPtr.
    #assert(W.FVIRTKEY == 0x01);
    #assert(W.FSHIFT == 0x04);
    #assert(W.FCONTROL == 0x08);
    #assert(W.MF_POPUP == 0x0010);
    #assert(cast(s64) W.GWLP_WNDPROC == -4);

    // shlobj_core.h.
    #assert(W.BIF_RETURNONLYFSDIRS == 0x00000001);
    #assert(W.BFFM_INITIALIZED == 1);
    #assert(W.BFFM_SETSELECTIONW == 0x0467);

    // The accelerator flags the menu builds for Ctrl+K and Ctrl+Shift+K stay distinct.
    #assert((W.FVIRTKEY | W.FCONTROL) == 0x09);
    #assert((W.FVIRTKEY | W.FCONTROL | W.FSHIFT) == 0x0D);
}

//= exit 0
