// Blood's Runner serves every host on one thread, with a separate display
// connection for each window. During a paste, the source window must still
// be able to answer the compositor's request. Always use the current offer.
// A clipboard manager or another client may have replaced the selection.
static bool wl_clip_peer(void *ptr, void *receiver) {
    LinuxShell *s = ptr;
    if (s == receiver || s->kind != UI_SURFACE_WAYLAND || s->dead) return false;
    const WlClipState *cs = wl_clip_find(s);
    return cs && cs->owns_sel;
}

static int wl_clip_poll(LinuxShell *s, struct pollfd *pipe, int ms) {
    UiHostBorrow held __attribute__((cleanup(ui_host_borrow_end))) = { .table = &g_shells };
    held.ptr = ui_host_table_borrow_matching(&g_shells, wl_clip_peer, s, &held.handle);
    LinuxShell *peer = held.ptr;
    if (!peer) return poll(pipe, 1, ms);
    wayland_dispatch_pending(peer);
    if (peer->dead) return poll(pipe, 1, ms);
    struct pollfd fds[] = { *pipe, { .fd = wl_display_get_fd(peer->wl_dpy), .events = POLLIN } };
    int ready = poll(fds, 2, ms);
    if (ready > 0 && fds[1].revents) {
        if (wayland_wait(peer, 0)) wayland_dispatch_pending(peer);
        else shell_die(peer);
    }
    pipe->revents = fds[0].revents;
    return ready;
}

// A reader may be much slower than the UI, or be another window in this
// process. Never wait on a full pipe on the window thread. The transfer owns
// just its fd and an immutable snapshot, independent of the source window.
// At most four large sends can be in flight across all windows.
typedef struct {
    int fd;
    size_t len;
    uint8_t bytes[];
} WlClipTransfer;

static atomic_uint wl_clip_senders;

static void *wl_clip_transfer(void *arg) {
    WlClipTransfer *t = arg;
    wl_clip_write_fd(t->fd, t->bytes, t->len);
    close(t->fd);
    ui_linux_scrub(t->bytes, t->len);
    free(t);
    atomic_fetch_sub(&wl_clip_senders, 1u);
    return NULL;
}

static bool wl_clip_send_large(int fd, const WlClipState *cs) {
    if (atomic_fetch_add(&wl_clip_senders, 1u) < 4u) {
        WlClipTransfer *t = malloc(sizeof(*t) + cs->len);
        if (t) {
            t->fd = fd;
            t->len = cs->len;
            memcpy(t->bytes, cs->buf, cs->len);
            pthread_t thread;
            if (pthread_create(&thread, NULL, wl_clip_transfer, t) == 0) {
                pthread_detach(thread);
                return true;
            }
            ui_linux_scrub(t->bytes, t->len);
            free(t);
        }
    }
    atomic_fetch_sub(&wl_clip_senders, 1u);
    return false;
}
