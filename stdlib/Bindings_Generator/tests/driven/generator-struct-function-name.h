struct statvfs {
    unsigned long f_bsize;
    unsigned long f_blocks;
};

int statvfs(const char *path, struct statvfs *buf);

struct flock {
    short l_type;
    long l_start;
};

int flock(int fd, int operation);
