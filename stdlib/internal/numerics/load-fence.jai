// Holds back every later instruction until all earlier loads have completed, so a timestamp read on either side of it is taken in program order. Only valid when compiling for x64.
fence_loads :: () #expand {
    #asm { lfence; }
}
