// Drives `coverage.c` the way a test runner on several threads does: every thread marks its own
// tests at once. Built with the thread sanitizer by `link::coverage_runtime_tests`, which then checks
// the report names each test once.
#include <pthread.h>
#include <stdint.h>
#include <stdio.h>

void jaic_coverage_mark(const char *name, long count);
void __sanitizer_cov_trace_pc_guard_init(uint32_t *start, uint32_t *stop);
void __sanitizer_cov_pcs_init(const uintptr_t *beg, const uintptr_t *end);
void __sanitizer_cov_trace_pc_guard(uint32_t *guard);

#define THREADS 8
#define MARKS 200

static uint32_t guards[4];
static const uintptr_t pcs[8] = {0x10, 1, 0x20, 0, 0x30, 0, 0x40, 0};

static void *mark_tests(void *thread) {
    char name[32];
    for (int i = 0; i < MARKS; i++) {
        int count = snprintf(name, sizeof name, "t%ld-%d", (long)thread, i);
        jaic_coverage_mark(name, count);
    }
    return 0;
}

int main(void) {
    // One module of four blocks, so the report has rows to attribute to the tests.
    __sanitizer_cov_trace_pc_guard_init(guards, guards + 4);
    __sanitizer_cov_pcs_init(pcs, pcs + 8);
    __sanitizer_cov_trace_pc_guard(&guards[0]);
    pthread_t threads[THREADS];
    for (long t = 0; t < THREADS; t++)
        if (pthread_create(&threads[t], 0, mark_tests, (void *)t)) return 2;
    for (int t = 0; t < THREADS; t++) pthread_join(threads[t], 0);
    return 0;
}
