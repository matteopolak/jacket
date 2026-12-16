struct Canvas {
    int width;
    void Text(const char* begin, const char* end = 0);
    void Mark(const Canvas& at, const char* label = 0);
};

void Bar(float fraction, const char* overlay = 0);
