/* Minimal zwp_input_method_v2 for scripts/ime-tests.py's isolated Sway seat.
 * Only accepts explicit test strings on stdin. No keyboard grab, surrounding
 * text request or input inspection. A roundtrip picks up every done serial. */
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <wayland-client.h>

static const struct wl_message requests[] = {
    {"commit_string", "s", NULL}, {"set_preedit_string", "sii", NULL},
    {"delete_surrounding_text", "uu", NULL}, {"commit", "u", NULL}
};
static const struct wl_message events[] = {
    {"activate", "", NULL}, {"deactivate", "", NULL},
    {"surrounding_text", "suu", NULL}, {"text_change_cause", "u", NULL},
    {"content_type", "uu", NULL}, {"done", "", NULL}, {"unavailable", "", NULL}
};
static const struct wl_interface method = {
    "zwp_input_method_v2", 1, 4, requests, 7, events
};
static const struct wl_interface *args[] = {&wl_seat_interface, &method};
static const struct wl_message methods[] = {{"get_input_method", "on", args}};
static const struct wl_interface manager = {
    "zwp_input_method_manager_v2", 1, 1, methods, 0, NULL
};
static struct wl_proxy *mgr;
static struct wl_seat *seat;
static uint32_t serial, activations;
static bool active, unavailable;

static int emit(const void *unused, void *proxy, uint32_t op,
                const struct wl_message *message, union wl_argument *values) {
    (void)unused; (void)proxy; (void)message; (void)values;
    switch (op) {
        case 0: active = true; ++activations; break;
        case 1: active = false; break;
        case 5: ++serial; break;
        case 6: unavailable = true; break;
    }
    return 0;
}
static void global(void *ctx, struct wl_registry *r, uint32_t name,
                   const char *id, uint32_t version) {
    (void)ctx; (void)version;
    if (!strcmp(id, manager.name)) mgr = wl_registry_bind(r, name, &manager, 1);
    if (!strcmp(id, "wl_seat") && !seat) seat = wl_registry_bind(r, name, &wl_seat_interface, 1);
}
static void remove_global(void *ctx, struct wl_registry *r, uint32_t name) {
    (void)ctx; (void)r; (void)name;
}

int main(void) {
    struct wl_display *d = wl_display_connect(NULL);
    if (!d) return 1;
    struct wl_registry *r = wl_display_get_registry(d);
    const struct wl_registry_listener listener = {global, remove_global};
    wl_registry_add_listener(r, &listener, NULL);
    if (wl_display_roundtrip(d) < 0 || !mgr || !seat) return 2;
    struct wl_proxy *ime = wl_proxy_marshal_flags(mgr, 0, &method, 1, 0, seat, NULL);
    if (!ime || wl_proxy_add_dispatcher(ime, emit, NULL, NULL) < 0) return 3;
    char line[2048];
    while (fgets(line, sizeof line, stdin)) {
        if (wl_display_roundtrip(d) < 0 || unavailable) return 4;
        line[strcspn(line, "\n")] = 0;
        if (line[0] != '?') {
            if (!active) return 5;
            const char *text = line + 1;
            int32_t caret = (int32_t)strlen(text);
            if (line[0] == 'm') wl_proxy_marshal(ime, 1, text, caret, caret);
            else if (line[0] == 'c') wl_proxy_marshal(ime, 0, text);
            else return 6;
            wl_proxy_marshal(ime, 3, serial);
            if (wl_display_roundtrip(d) < 0) return 7;
        }
        printf("%u %u %u\n", active, activations, serial);
        fflush(stdout);
    }
    wl_display_disconnect(d);
    return 0;
}
