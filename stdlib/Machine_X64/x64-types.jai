// The CPU manufacturer reported by `cpuid`; `UNKNOWN` covers any other vendor string.
// Sources: [@jblow-stream-2023-09-13-compiler-gun-ice-cream-cleaning, 2:58:10]
x86_Vendor :: enum u8 {
    UNKNOWN :: 0;
    INTEL :: 1;
    AMD :: 2;
}

// Names a `cpuid` leaf whose output register is stored as one 32-bit word of a feature array.
//
// The member value is the word's index in `Cpu_X86.feature_leaves`; `NUMBER` is the number of words. Names
// give the `cpuid` leaf, subleaf and register, e.g. `_07H_00H_EBX` is `ebx` of leaf 7, subleaf 0.
// Sources: [@valigo-2025-11-19-integrating-more-opengl-live-jai-programming, 0:53:18], [@jblow-stream-2022-05-05-late-night-apollo-time, 0:24:09], [@jblow-stream-2021-11-15-high-bitrate-pro-compiler-streamer, 0:39:35]
x86_Feature_Leaf :: enum u16 {
    _01H_EDX :: 0;
    _01H_ECX :: 1;
    _01H_EXT_EDX :: 3;
    _01H_EXT_ECX :: 4;
    _08H_EXT_EBX :: 5;
    _07H_00H_EBX :: 6;
    _07H_00H_ECX :: 7;
    _07H_00H_EDX :: 8;
    _07H_01H_EAX :: 9;
    _0DH_01H_EAX :: 10;
    _19H_EBX :: 2;
    NUMBER :: 11;
}

// Identifies one CPU feature bit.
//
// A member's value is `32 * leaf + bit`, where `leaf` is the [x86_Feature_Leaf] word index and `bit` the
// position in that word. Pass it to [check_feature], [enable_feature] and [disable_feature].
// Sources: [@ivo-balbaert/the_way_to_jai, examples/28/28.5_get_cpu_info_feature_flags.jai:8], [@danieltan1517/orange-xiangqi, build.jai:86], [@onelivesleft/jai-string, Strings/Strings.jai:91]
x86_Feature_Flag :: enum u16 {
    // Feature group _01H_EDX.
    ACPI :: 22;
    APIC :: 9;
    CLFLUSH :: 19;
    CMOV :: 15;
    CX8 :: 8;
    DE :: 2;
    DS :: 21;
    FPU :: 0;
    FXSR :: 24;
    HTT :: 28;
    IA64 :: 30;
    MCA :: 14;
    MCE :: 7;
    MMX :: 23;
    MSR :: 5;
    MTRR :: 12;
    PAE :: 6;
    PAT :: 16;
    PBE :: 31;
    PGE :: 13;
    PSE :: 3;
    PSE_36 :: 17;
    PSN :: 18;
    SEP :: 11;
    SS :: 27;
    SSE :: 25;
    SSE2 :: 26;
    TM :: 29;
    TSC :: 4;
    VME :: 1;
    // Feature group _01H_ECX.
    AES :: 57;
    AVX :: 60;
    CNXT_ID :: 42;
    CX16 :: 45;
    DCA :: 50;
    DS_CPL :: 36;
    DTEST64 :: 34;
    EIST :: 39;
    F16C :: 61;
    FMA :: 44;
    HYPERVISOR :: 63;
    MONITOR :: 35;
    MOVBE :: 54;
    OSXSAVE :: 59;
    PCID :: 49;
    PCLMULQDQ :: 33;
    PDCM :: 47;
    POPCNT :: 55;
    RDRAND :: 62;
    SDBG :: 43;
    SMX :: 38;
    SSE3 :: 32;
    SSE4_1 :: 51;
    SSE4_2 :: 52;
    SSSE3 :: 41;
    TM2 :: 40;
    TSC_DEADLINE :: 56;
    VMX :: 37;
    X2APIC :: 53;
    XSAVE :: 58;
    XTPR :: 46;
    // Feature group _01H_EXT_EDX.
    FXSR_OPT :: 121;
    MMX_EXT :: 118;
    MP :: 115;
    NX :: 116;
    PDPE1GB :: 122;
    RDTSCP :: 123;
    SYSCALL_SYSRET :: 107;
    _3DNOW :: 127;
    _3DNOW_EXT :: 126;
    _64BIT_MODE :: 125;
    // Feature group _01H_EXT_ECX.
    ABM :: 133;
    CMP_LEGACY :: 129;
    CR8_LEGACY :: 132;
    DBX :: 154;
    EXTAPIC :: 131;
    FMA4 :: 144;
    IBS :: 138;
    LAHF_SAHF :: 128;
    LWP :: 143;
    MISALIGNED_SSE :: 135;
    NODE_ID :: 147;
    OSVW :: 137;
    PCX_L2I :: 156;
    PERFCTR_CORE :: 151;
    PERFCTR_NB :: 152;
    PERFTSC :: 155;
    SKINIT :: 140;
    SSE4A :: 134;
    SVM :: 130;
    TBM :: 149;
    TCE :: 145;
    TOPOLOGY_EXTENSIONS :: 150;
    WDT :: 141;
    XOP :: 139;
    _3DNOW_PREFETCH :: 136;
    // Feature group _08H_EXT_EBX.
    CLZERO :: 160;
    INVLPGB :: 163;
    MCOMMIT :: 168;
    RDPRU :: 164;
    WBNOINVD :: 169;
    // Feature group _07H_00H_EBX.
    ADX :: 211;
    AVX2 :: 197;
    AVX512BW :: 222;
    AVX512CD :: 220;
    AVX512DQ :: 209;
    AVX512ER :: 219;
    AVX512F :: 208;
    AVX512PF :: 218;
    AVX512VL :: 223;
    AVX512_IFMA :: 213;
    BMI1 :: 195;
    BMI2 :: 200;
    CLFLUSHOPT :: 215;
    CLWB :: 216;
    DEP_FPU_CS_DS :: 205;
    ENHANCED_REP :: 201;
    FDP_EXCPTN_ONLY :: 198;
    FSGSBASE :: 192;
    HLE :: 196;
    INTEL_PT :: 217;
    INVPCID :: 202;
    MPX :: 206;
    PCOMMIT :: 214;
    RDSEED :: 210;
    RDT_A :: 207;
    RDT_M :: 204;
    RTM :: 203;
    SGX :: 194;
    SHA :: 221;
    SMAP :: 212;
    SMEP :: 199;
    TSC_ADJUST :: 193;
    // Feature group _07H_00H_ECX.
    AVX512_BITALG :: 236;
    AVX512_VBMI :: 225;
    AVX512_VBMI2 :: 230;
    AVX512_VNNI :: 235;
    AVX512_VPOPCNTDQ :: 238;
    CET_SS :: 231;
    CLDEMOTE :: 249;
    ENQCMD :: 253;
    FIVE_LEVEL_PAGING :: 240;
    GFNI :: 232;
    KL :: 247;
    MAWAU_0 :: 241;
    MAWAU_1 :: 242;
    MAWAU_2 :: 243;
    MAWAU_3 :: 244;
    MAWAU_4 :: 245;
    MOVDIR64B :: 252;
    MOVDIRI :: 251;
    OSPKE :: 228;
    PKS :: 255;
    PKU :: 227;
    PREFETCHWT1 :: 224;
    RDPID :: 246;
    SGX_LC :: 254;
    TME_EN :: 237;
    UMIP :: 226;
    VAES :: 233;
    VPCLMULQDQ :: 234;
    WAITPKG :: 229;
    // Feature group _07H_00H_EDX.
    AMX_BF16 :: 278;
    AMX_INT8 :: 281;
    AMX_TILE :: 280;
    ARCH_CAPABILITIES :: 285;
    AVX512_4FMAPS :: 259;
    AVX512_4VNNIW :: 258;
    AVX512_FP16 :: 279;
    AVX512_VP2INTERSECT :: 264;
    CET_IBT :: 276;
    CORE_CAPABILITIES :: 286;
    FSRM :: 260;
    HYBRID :: 271;
    L1D_FLUSH :: 284;
    LBR :: 275;
    MD_CLEAR :: 266;
    PCONFIG :: 274;
    SERIALIZE :: 270;
    SPEC_CTRL :: 282;
    SRBDS_CTRL :: 265;
    SSBD :: 287;
    STIBP :: 283;
    TSXLDTRK :: 272;
    TSX_FORCE_ABORT :: 269;
    // Feature group _07H_01H_EAX.
    AVX512_BF16 :: 293;
    AVX_VNNI :: 292;
    FSRCS :: 300;
    FSRS :: 299;
    FZRM :: 298;
    HRESET :: 310;
    LAM :: 314;
    // Feature group _0DH_01H_EAX.
    XFD :: 324;
    XGETBV_ECX1 :: 322;
    XSAVEC :: 321;
    XSAVEOPT :: 320;
    XSAVES_XRSTORS :: 323;
    // Feature group _19H_EBX.
    AESKLE :: 64;
    AESKLE_WIDE :: 66;
    KEY_LOCKER_MSR :: 68;
}

// Selects the cache level for [prefetch].
// Sources: [@danieltan1517/chess-jai, search.jai:1209]
Prefetch_Hint :: enum {
    T0 :: 0; // All cache levels.
    T1 :: 1; // Level 2 and outward.
    T2 :: 2; // Level 3 and outward.
    NTA :: 3; // Non-temporal: minimise cache pollution.
}
