struct PlainBase {
    int first;
};
struct PlainDerived : PlainBase {
    int second;
    char third;
};
struct PlainLeaf : PlainDerived {
    short fourth;
};

// With a constructor the base is not plain data, so its tail padding can hold the derived fields.
struct TailBase {
    TailBase() {}
    int wide;
    char narrow;
};
struct TailDerived : TailBase {
    char inside;
};
