struct __attribute__((packed)) natural { unsigned long long address; unsigned int count; unsigned int size; };
struct __attribute__((packed)) moved { unsigned char tag; unsigned int count; };
struct __attribute__((packed)) shorter { unsigned int count; unsigned char tag; };
