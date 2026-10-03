struct Counter {
    int value;
    static int total;
    static char scratch[1];
    void bump();
};
