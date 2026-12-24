// C ABI glue for pointer lifetimes, async-signal-safe interruption and drivers'
// synchronous callbacks. Statement ownership, decoding, budgets and routing
// live in Blood. No allocator-owned C pointer is returned as a Blood string.
#define _POSIX_C_SOURCE 200809L
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <signal.h>
#include <sqlite3.h>
#include <stdatomic.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <strings.h>
#include <sys/stat.h>
#include <time.h>
#include <unistd.h>
#if __has_include(<libpq-fe.h>)
#include <libpq-fe.h>
#else
#include <postgresql/libpq-fe.h>
#endif

// This callback is process-wide. Install it once, before creating workers.
// Without it, OpenSSL can prompt on a terminal or consume MCP protocol bytes.
void rb_no_pem_prompt(void) {
    PQsetSSLKeyPassHook_OpenSSL(PQdefaultSSLKeyPassHook_OpenSSL);
}

// libpq's default notice processor writes arbitrary server-supplied text to
// stderr, bypassing the client's error handling and privacy rules.
static void discard_notice(void *arg, const char *message) {
    (void)arg;
    (void)message;
}
void rb_private_notices(PGconn *db) {
    PQsetNoticeProcessor(db, discard_notice, NULL);
}

// Stock libpq can wait for a full chunk and discard it on ErrorResponse.
// Its single-row contract is the portable equivalent of an eager chunk.
int rb_pg_rows(PGconn *db, int limit) {
#ifdef LIBPQ_HAS_EAGER_CHUNKS
    if (limit > 1) return PQsetChunkedRowsMode(db, limit);
#else
    (void)limit;
#endif
    return PQsetSingleRowMode(db);
}

size_t rb_length(const char *s) { return s ? strlen(s) : 0; }
int rb_single_file(const char *path) {
    struct stat st;
    return lstat(path, &st) == 0 && S_ISREG(st.st_mode) && st.st_nlink == 1;
}
void rb_copy(const void *p, void *dst, size_t len) {
    if (p && len) memcpy(dst, p, len);
}

static volatile sig_atomic_t stopped;
static void interrupt(int sig) { stopped = sig; }

int rb_watch_signals(void) {
    struct sigaction sa = {0};
    sa.sa_handler = interrupt;
    sigemptyset(&sa.sa_mask);
    if (sigaction(SIGINT, &sa, NULL) || sigaction(SIGTERM, &sa, NULL)) return -1;
    sa.sa_handler = SIG_IGN;
    return sigaction(SIGPIPE, &sa, NULL);
}

typedef struct {
    _Atomic int cancelled;
    uint64_t end, next_probe;
    int watch_pipe;
} rb_ticket;

static uint64_t now_ns(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return (uint64_t)t.tv_sec * 1000000000 + t.tv_nsec;
}
rb_ticket *rb_new_ticket(int watch_pipe) {
    rb_ticket *t = calloc(1, sizeof *t);
    if (t) { atomic_init(&t->cancelled, 0); t->watch_pipe = watch_pipe; }
    return t;
}
void rb_free(void *p) { free(p); }
void rb_cancel(rb_ticket *t) { atomic_store(&t->cancelled, 1); }
void rb_deadline(rb_ticket *t, uint64_t ms) { t->end = ms ? now_ns() + ms * 1000000 : 0; }
int rb_stopped(rb_ticket *t) {
    if (stopped && (!t || t->watch_pipe >= 0)) return stopped;
    if (!t) return 0;
    if (atomic_load(&t->cancelled)) return SIGINT;
    if (!t->end && !t->watch_pipe) return 0;
    uint64_t n = now_ns();
    if (t->end && n >= t->end) return 124;
    if (t->watch_pipe > 0 && n >= t->next_probe) {
        // Darwin registers no filter for events=0, missing a dead pipe or
        // socket. It can also report POLLNVAL for a valid character device
        // (notably /dev/null) which cannot be watched by its poll backend.
        struct pollfd p = {STDOUT_FILENO, POLLOUT, 0};
        if (poll(&p, 1, 0) > 0) {
            if (p.revents & (POLLHUP | POLLERR)) return 1;
            if ((p.revents & POLLNVAL) && fcntl(p.fd, F_GETFD) < 0 && errno == EBADF) return 1;
        }
        t->next_probe = n + 10000000;
    }
    return 0;
}

// 1 ready, 0 retry, -1 fatal. Never block a cancellation check for long.
int rb_ready(int fd, int writing, int ms) {
    struct pollfd p = {fd, writing ? POLLOUT : POLLIN, 0};
    int n = poll(&p, 1, ms);
    return n < 0 && errno == EINTR ? 0 : n;
}
int rb_nonblocking(int fd) {
    int old = fcntl(fd, F_GETFL);
    if (old < 0 || fcntl(fd, F_SETFL, old | O_NONBLOCK) < 0) return -1;
    return old;
}
void rb_restore_flags(int fd, int flags) {
    if (flags >= 0) fcntl(fd, F_SETFL, flags);
}
int64_t rb_write(int fd, const void *data, size_t n) {
    ssize_t sent = write(fd, data, n);
    if (sent < 0 && (errno == EINTR || errno == EAGAIN || errno == EWOULDBLOCK)) return 0;
    return sent;
}

typedef struct {
    int readonly, planning, exporting, rollback_to;
    uint64_t epoch;
    rb_ticket *ticket;
} rb_guard;

static int progress(void *arg) { return rb_stopped(((rb_guard *)arg)->ticket) != 0; }
static int busy(void *arg, int tries) {
    if (tries >= 500 || progress(arg)) return 0;
    sqlite3_sleep(10);
    return !progress(arg);
}
static int named(const char *a, const char *b) { return a && !strcasecmp(a, b); }
static int authorize(void *arg, int op, const char *a, const char *b,
                     const char *database, const char *source) {
    (void)database; (void)source;
    rb_guard *g = arg;
    if (op == SQLITE_FUNCTION && named(b, "load_extension")) return SQLITE_DENY;
    if (op == SQLITE_PRAGMA && b && (named(a,"schema_version") || named(a,"writable_schema")))
        return SQLITE_DENY;
    if (op == SQLITE_ATTACH || op == SQLITE_DETACH) g->epoch++;
    if (op == SQLITE_SAVEPOINT && named(a, "ROLLBACK")) g->rollback_to = 1;
    if (!g->readonly && !g->exporting) return SQLITE_OK;
    switch (op) {
    case SQLITE_SELECT: case SQLITE_READ: case SQLITE_FUNCTION: case SQLITE_RECURSIVE:
    case SQLITE_TRANSACTION: case SQLITE_SAVEPOINT: return SQLITE_OK;
    case SQLITE_INSERT: case SQLITE_UPDATE: case SQLITE_DELETE:
        // Prepare may inspect a DML plan. Blood checks stmt_readonly/stmt_isexplain
        // before step. An automatic reprepare outside this scope remains denied.
        return g->planning && !g->exporting ? SQLITE_OK : SQLITE_DENY;
    case SQLITE_PRAGMA:
        if (named(a,"table_info") || named(a,"table_xinfo") || named(a,"index_list") ||
            named(a,"index_info") || named(a,"index_xinfo") || named(a,"foreign_key_list") ||
            named(a,"database_list") || named(a,"table_list")) return SQLITE_OK;
        if (!b && (named(a,"query_only") || named(a,"schema_version") ||
                   named(a,"data_version") || named(a,"compile_options") ||
                   named(a,"integrity_check") || named(a,"quick_check"))) return SQLITE_OK;
    }
    return SQLITE_DENY;
}
rb_guard *rb_guard_install(sqlite3 *db, int readonly) {
    rb_guard *g = calloc(1, sizeof *g);
    if (!g) return NULL;
    g->readonly = readonly;
    if (sqlite3_set_authorizer(db, authorize, g) != SQLITE_OK) { free(g); return NULL; }
    sqlite3_progress_handler(db, 1000, progress, g);
    sqlite3_busy_handler(db, busy, g);
    return g;
}
void rb_guard_use(rb_guard *g, rb_ticket *t, int exporting) {
    g->ticket = t; g->exporting = exporting;
}
uint64_t rb_epoch(rb_guard *g) { return g->epoch; }
int rb_prepare(sqlite3 *db, rb_guard *g, const char *sql, size_t n,
               sqlite3_stmt **stmt, uint64_t *used, uint64_t *rollback_to) {
    const char *tail = NULL;
    g->rollback_to = 0;
    g->planning = 1;
    int rc = sqlite3_prepare_v3(db, sql, (int)n, 0, stmt, &tail);
    g->planning = 0;
    *used = tail ? (uint64_t)(tail - sql) : 0;
    *rollback_to = g->rollback_to;
    return rc;
}
int rb_bind(sqlite3_stmt *st, int i, int blob, const void *bytes, size_t n) {
    if (!n) bytes = "";
    return blob ? sqlite3_bind_blob64(st, i, bytes, n, SQLITE_TRANSIENT)
                : sqlite3_bind_text64(st, i, bytes, n, SQLITE_TRANSIENT, SQLITE_UTF8);
}
