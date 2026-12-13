/* rusage_launcher REPORT COMMAND [ARGS...]
 *
 * Runs COMMAND and writes its peak resident set (KiB) and its user and system CPU seconds to REPORT, then exits
 * as COMMAND did. On Linux a process starts with the peak of the process it was forked from, so a program forked
 * by the Python harness reports at least the harness's size; forked from this small launcher, it reports its own.
 * tools/bench/measure.py builds and uses it on Linux.
 */
#include <errno.h>
#include <signal.h>
#include <stdio.h>
#include <sys/resource.h>
#include <sys/wait.h>
#include <unistd.h>

int main(int argc, char **argv) {
    if (argc < 3) {
        fprintf(stderr, "usage: rusage_launcher REPORT COMMAND [ARGS...]\n");
        return 125;
    }
    pid_t child = fork();
    if (child < 0) {
        perror("rusage_launcher: fork");
        return 125;
    }
    if (child == 0) {
        execvp(argv[2], argv + 2);
        perror("rusage_launcher: exec");
        _exit(127);
    }
    int status;
    struct rusage usage;
    while (wait4(child, &status, 0, &usage) < 0) {
        if (errno != EINTR) {
            perror("rusage_launcher: wait4");
            return 125;
        }
    }
    FILE *report = fopen(argv[1], "w");
    if (report) {
        fprintf(report, "%ld %ld.%06ld %ld.%06ld\n", usage.ru_maxrss, (long)usage.ru_utime.tv_sec,
                (long)usage.ru_utime.tv_usec, (long)usage.ru_stime.tv_sec, (long)usage.ru_stime.tv_usec);
        fclose(report);
    }
    if (WIFSIGNALED(status)) {
        signal(WTERMSIG(status), SIG_DFL);
        raise(WTERMSIG(status));
        return 128 + WTERMSIG(status);
    }
    return WEXITSTATUS(status);
}
