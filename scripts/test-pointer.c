/* Give the private headless Sway test seat a persistent pointer. Sway's
 * seat cursor commands alone do not announce a pointer to Wayland clients. */
#include <wayland-client.h>
#include <stdio.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

static const struct wl_message pointer_methods[] = {
    {"motion", "uff", NULL}, {"motion_absolute", "uuuuu", NULL},
    {"button", "uuu", NULL}, {"axis", "uuf", NULL}, {"frame", "", NULL}
};

static const struct wl_interface pointer = {
    "zwlr_virtual_pointer_v1", 1, 5, pointer_methods, 0, NULL
};
static const struct wl_interface *args[] = {&wl_seat_interface, &pointer};
static const struct wl_message methods[] = {{"create_virtual_pointer", "?on", args}};
static const struct wl_interface manager = {
    "zwlr_virtual_pointer_manager_v1", 1, 1, methods, 0, NULL
};
static struct wl_proxy *mouse;

static void global(void *ctx, struct wl_registry *registry, uint32_t name,
                   const char *id, uint32_t version) {
    if (strcmp(id, manager.name)) return;
    struct wl_proxy *m = wl_registry_bind(registry, name, &manager, 1);
    mouse = wl_proxy_marshal_flags(m, 0, &pointer, 1, 0, NULL, NULL);
}
static void remove_global(void *ctx, struct wl_registry *registry, uint32_t name) {}

static uint32_t millis(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return ts.tv_sec * 1000 + ts.tv_nsec / 1000000;
}

int main(int argc, char **argv) {
    struct wl_display *d = wl_display_connect(NULL);
    if (!d) return 1;
    struct wl_registry *registry = wl_display_get_registry(d);
    const struct wl_registry_listener listener = {global, remove_global};
    wl_registry_add_listener(registry, &listener, NULL);
    if (wl_display_roundtrip(d) < 0 || !mouse || wl_display_roundtrip(d) < 0) return 2;
    if (argc == 2 && !strcmp(argv[1], "drag")) {
        /* Sway's IPC `cursor set` warps a cursor during pointer grab but
         * suppresses client motion until release. Send genuine input. */
        unsigned x1, y1, x2, y2, hold_ms, w, h;
        if (scanf("%u %u %u %u %u %u %u", &x1, &y1, &x2, &y2, &hold_ms, &w, &h) != 7 ||
            hold_ms > 3000 || !w || !h) return 3;
        for (unsigned i = 0; i <= 6; i++) {
            unsigned x = (x1*(6-i)+x2*i)/6, y = (y1*(6-i)+y2*i)/6;
            wl_proxy_marshal(mouse, 1, millis(), x, y, w, h);
            wl_proxy_marshal(mouse, 4);
            if (!i) {
                wl_proxy_marshal(mouse, 2, millis(), 272u, 1u);
                wl_proxy_marshal(mouse, 4);
            }
            if (wl_display_roundtrip(d) < 0) return 4;
            usleep(45000);
        }
        if (hold_ms) usleep(hold_ms * 1000);
        wl_proxy_marshal(mouse, 2, millis(), 272u, 0u);
        wl_proxy_marshal(mouse, 4);
        if (wl_display_roundtrip(d) < 0) return 5;
    } else if (argc == 2 && !strcmp(argv[1], "move")) {
        unsigned x, y, w, h;
        if (scanf("%u %u %u %u", &x, &y, &w, &h) != 4 || !w || !h) return 3;
        wl_proxy_marshal(mouse, 1, millis(), x, y, w, h);
        wl_proxy_marshal(mouse, 4);
        if (wl_display_roundtrip(d) < 0) return 5;
    } else if (argc == 2 && (!strcmp(argv[1], "scroll") || !strcmp(argv[1], "horizontal"))) {
        int distance;
        if (scanf("%d", &distance) != 1) return 3;
        uint32_t axis = !strcmp(argv[1], "horizontal") ? WL_POINTER_AXIS_HORIZONTAL_SCROLL
                                                       : WL_POINTER_AXIS_VERTICAL_SCROLL;
        wl_proxy_marshal(mouse, 3, millis(), axis, wl_fixed_from_int(distance));
        wl_proxy_marshal(mouse, 4);
        if (wl_display_roundtrip(d) < 0) return 5;
    } else {
        while (wl_display_dispatch(d) >= 0) {}
    }
    wl_display_disconnect(d);
    return 0;
}
