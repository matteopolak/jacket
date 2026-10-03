struct pair {
    long first;
    long second;
};

int use_pair(int fd, const struct pair values[_Nullable 2]);
int use_numbers(unsigned short seed[_Nonnull 3]);
int use_plain(const struct pair values[2]);
int use_pointer(const struct pair *_Nullable values);
int use_two(int fd, const struct pair *_Nonnull values);
