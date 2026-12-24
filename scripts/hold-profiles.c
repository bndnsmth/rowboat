/* Linux fixture for the native profile tests. Hold one real file read or
 * exclusive publication, leaving rendering and unrelated storage alone. */
#define _GNU_SOURCE
#include <fcntl.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/syscall.h>
#include <unistd.h>

static void hold(const char *path, const char *name) {
    const char *dir = getenv("ROWBOAT_DATA_DIR");
    char expected[4096];
    if (!dir || snprintf(expected, sizeof expected, "%s/%s", dir, name) >= (int)sizeof expected ||
        strcmp(path, expected)) return;
    int root = (int)syscall(SYS_openat, AT_FDCWD, dir, O_RDONLY | O_DIRECTORY | O_CLOEXEC, 0);
    if (root < 0) return;
    if (faccessat(root, "hold", F_OK, 0) == 0) {
        int marker = (int)syscall(SYS_openat, root, "waiting", O_CREAT | O_EXCL | O_WRONLY | O_CLOEXEC, 0600);
        if (marker >= 0) {
            close(marker);
            for (int i = 0; i < 2000 && faccessat(root, "hold", F_OK, 0) == 0; ++i)
                usleep(10000);
        }
    }
    close(root);
}

int open(const char *path, int flags, ...) {
    mode_t mode = 0;
    if ((flags & O_CREAT) || (flags & O_TMPFILE) == O_TMPFILE) {
        va_list args;
        va_start(args, flags);
        mode = va_arg(args, mode_t);
        va_end(args);
    }
    if ((flags & O_ACCMODE) == O_RDONLY) hold(path, "incoming.json");
    return (int)syscall(SYS_openat, AT_FDCWD, path, flags, mode);
}

int linkat(int from, const char *old, int to, const char *next, int flags) {
    hold(next, "outgoing.json");
    return (int)syscall(SYS_linkat, from, old, to, next, flags);
}
