// Private Xwayland selection owner. Each PropertyDelete acknowledges one
// INCR write. Resume the stalled first transfer during the second paste.
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <xcb/xcb.h>

static xcb_atom_t atom(xcb_connection_t *c, const char *name) {
    xcb_intern_atom_reply_t *r = xcb_intern_atom_reply(
        c, xcb_intern_atom(c, 0, strlen(name), name), NULL);
    if (!r) exit(1);
    xcb_atom_t a = r->atom;
    free(r);
    return a;
}

typedef xcb_selection_request_event_t Request;

static void deleted(xcb_connection_t *c, Request q) {
    xcb_flush(c);
    xcb_generic_event_t *ev;
    while ((ev = xcb_wait_for_event(c))) {
        xcb_property_notify_event_t *p = (void *)ev;
        int ack = ev->response_type == XCB_PROPERTY_NOTIFY && p->window == q.requestor &&
                  p->atom == q.property && p->state == XCB_PROPERTY_DELETE;
        free(ev);
        if (ack) return;
    }
    exit(1);
}

static void chunk(xcb_connection_t *c, Request q, const char *s) {
    xcb_change_property(c, 0, q.requestor, q.property, q.target, 8, strlen(s), s);
    deleted(c, q);
}

static Request begin(xcb_connection_t *c) {
    xcb_atom_t targets = atom(c, "TARGETS"), text = atom(c, "UTF8_STRING"), incr = atom(c, "INCR");
    xcb_generic_event_t *ev;
    while ((ev = xcb_wait_for_event(c))) {
        if (ev->response_type != XCB_SELECTION_REQUEST) { free(ev); continue; }
        Request q = *(Request *)ev;
        free(ev);
        // SendEvent always reads 32 bytes, including padding.
        union { xcb_selection_notify_event_t notify; char bytes[32]; } reply = {.notify = {
            .response_type = XCB_SELECTION_NOTIFY, .time = q.time, .requestor = q.requestor,
            .selection = q.selection, .target = q.target, .property = q.property
        }};
        if (q.target == targets) {
            xcb_change_property(c, 0, q.requestor, q.property, XCB_ATOM_ATOM, 32, 1, &text);
        } else if (q.target == text) {
            uint32_t mask = XCB_EVENT_MASK_PROPERTY_CHANGE, minimum = 1;
            xcb_change_window_attributes(c, q.requestor, XCB_CW_EVENT_MASK, &mask);
            xcb_change_property(c, 0, q.requestor, q.property, incr, 32, 1, &minimum);
        } else reply.notify.property = XCB_NONE;
        xcb_send_event(c, 0, q.requestor, 0, reply.bytes);
        xcb_flush(c);
        if (q.target == text) {
            deleted(c, q);
            return q;
        }
    }
    exit(1);
}

int main(void) {
    alarm(10);
    xcb_connection_t *c = xcb_connect(NULL, NULL);
    if (xcb_connection_has_error(c)) return 1;
    xcb_window_t root = xcb_setup_roots_iterator(xcb_get_setup(c)).data->root;
    xcb_window_t owner = xcb_generate_id(c);
    xcb_create_window(c, 0, owner, root, 0, 0, 1, 1, 0, XCB_WINDOW_CLASS_INPUT_ONLY, 0, 0, NULL);
    xcb_atom_t clip = atom(c, "CLIPBOARD");
    xcb_set_selection_owner(c, owner, clip, XCB_CURRENT_TIME);
    xcb_get_selection_owner_reply_t *r = xcb_get_selection_owner_reply(
        c, xcb_get_selection_owner(c, clip), NULL);
    if (!r || r->owner != owner) return 1;
    free(r);
    puts("ready");
    fflush(stdout);

    Request old = begin(c);
    chunk(c, old, "partial"); // No terminator. Let the receiver time out.
    Request next = begin(c);
    // The second INCR header is acknowledged. The old XID must be gone.
    xcb_generic_error_t *err = xcb_request_check(c, xcb_change_property_checked(
        c, 0, old.requestor, old.property, old.target, 8, 5, "late-"));
    int isolated = old.requestor != next.requestor && err && err->error_code == XCB_WINDOW;
    if (!isolated)
        fprintf(stderr, "INCR requestors %#x -> %#x, late write error %d\n",
                old.requestor, next.requestor, err ? err->error_code : 0);
    if (!err && old.requestor == next.requestor && old.property == next.property)
        deleted(c, old);
    free(err);
    chunk(c, next, "fresh");
    chunk(c, next, "-value");
    chunk(c, next, "");
    xcb_disconnect(c);
    return !isolated;
}
