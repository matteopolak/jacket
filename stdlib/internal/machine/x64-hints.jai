// Tells the CPU this is a spin-wait loop. Does nothing on targets other than x64.
// Sources: [@code-400, lock.jai:139], [@code-111, kernel/nvme.jai:570]
pause :: () #expand {
    #if CPU == .X64 {
        #asm { pause; }
    }
}

// Hints the CPU to load the cache line at `pointer` into the cache level `hint` names.
//
// The pointer is never dereferenced, so it may be invalid. Does nothing on non-x64 targets.
// Sources: [@code-79, search.jai:1209]
prefetch :: (pointer: *void, $hint: Prefetch_Hint) #expand {
    #if CPU == .X64 {
        #if hint == .NTA #asm { prefetchnta [pointer]; } else #if hint == .T2 #asm { prefetcht2 [pointer]; } else #if hint == .T1 #asm { prefetcht1 [pointer]; } else #if hint == .T0 #asm { prefetcht0 [pointer]; } else #assert false, "invalid prefetch hint";
    }
}

// These are real architectural fences, with compiler memory effects supplied
// by the general assembler lowering. No private C shim or timed delay is used.
sfence :: () #expand {
    #asm { sfence; }
}

// Executes `lfence`: no later instruction starts executing until all earlier loads have completed.
lfence :: () #expand {
    #asm { lfence; }
}

// Executes `mfence`: all earlier loads and stores become globally visible before any later load or store.
// Sources: [@code-96, module.jai:574], [@code-111, kernel/kernel.jai:2176]
mfence :: () #expand {
    #asm { mfence; }
}
