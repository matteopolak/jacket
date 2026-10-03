struct Pair {
    float x;
    float y;
    float &operator[](int index);
    void reset();
};

int after(Pair pair);
