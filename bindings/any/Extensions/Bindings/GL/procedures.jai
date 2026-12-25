#if #exists(All_Procedures) {
    // The functions a program looks up, those of every extension among them, and which versions and extensions there are.
    GL_Procedures :: All_Procedures;
} else {
    // The functions of the core versions that a program looks up, and which versions there are.
    GL_Procedures :: Core_Procedures;
}
