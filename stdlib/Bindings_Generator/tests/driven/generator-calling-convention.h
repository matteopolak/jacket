int plain(int a);
int __attribute__((preserve_most)) special(int a);
typedef int(__attribute__((preserve_most)) * special_callback)(int a);

struct holder {
    special_callback callback;
    int after;
};

#ifdef __x86_64__
int __attribute__((ms_abi)) windows(int a);
#endif
