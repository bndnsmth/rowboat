/* Linux-only test fixture. Built into the disposable native test directory.
 * Hold the app's state publication at rename, after the temporary file has
 * been flushed. SQL recovery and all unrelated renames continue normally. */
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/syscall.h>
#include <unistd.h>

int renameat(int from, const char *old, int to, const char *next) {
    const char *dir = getenv("ROWBOAT_DATA_DIR");
    char path[4096];
    if (dir && snprintf(path, sizeof path, "%s/state.json", dir) < (int)sizeof path &&
        strcmp(next, path) == 0) {
        int root = open(dir, O_RDONLY | O_DIRECTORY | O_CLOEXEC);
        if (root >= 0) {
            if (faccessat(root, "hold", F_OK, 0) == 0) {
                int marker = openat(root, "waiting", O_CREAT | O_EXCL | O_WRONLY | O_CLOEXEC, 0600);
                if (marker >= 0) {
                    close(marker);
                    for (int n = 0; n < 2000 && faccessat(root, "hold", F_OK, 0) == 0; ++n)
                        usleep(10000);
                }
            }
            if (faccessat(root, "reject", F_OK, 0) == 0) {
                close(root);
                errno = ENOSPC;
                return -1;
            }
            close(root);
        }
    }
    return (int)syscall(SYS_renameat, from, old, to, next);
}
