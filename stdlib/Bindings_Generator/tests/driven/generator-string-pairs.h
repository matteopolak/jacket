void st_draw(int x, const char* text_begin, const char* text_end);
void st_measure(const char* text, const char* text_end, float* width);
void st_label(int x, const char* text_begin, const char* text_end, int flags);
void st_single(const char* text_begin);
void st_other(const char* name, const char* value);
void st_mutable(char* text_begin, char* text_end);
