// Included by Blood's Linux host alongside its Wayland and XCB backends.
// Each window has its own wl_display. The single-use token is the only thing
// transferable between connections. Keep a generation-checked destination
// handle while waiting for the compositor; never wait in the UI thread.
static void activation_ready(void *data, struct xdg_activation_token_v1 *request, const char *token) {
    LinuxShell *from = data;
    if (from->activation_pending != request) return;
    from->activation_pending = NULL;
    BORROW_SHELL(to, from->activation_destination);
    if (token && *token && to && !to->dead && to->activation && to->wl_surf) {
        xdg_activation_v1_activate(to->activation, token, to->wl_surf);
        wl_display_flush(to->wl_dpy);
    }
    xdg_activation_token_v1_destroy(request);
}

static const struct xdg_activation_token_v1_listener activation_listener = { .done = activation_ready };

uint64_t blood_ui_activate(uint64_t source, uint64_t destination) {
    BORROW_SHELL(from, source);
    BORROW_SHELL(to, destination);
    if (!from || !to || from->dead || to->dead || from->kind != to->kind || to->no_key) return 0;
    if (from == to) return 1;
    if (from->kind == UI_SURFACE_WAYLAND) {
        if (!from->activation || !from->wl_surf || !to->activation || !to->wl_surf) return 0;
        if (from->activation_pending) xdg_activation_token_v1_destroy(from->activation_pending);
        struct xdg_activation_token_v1 *request = xdg_activation_v1_get_activation_token(from->activation);
        from->activation_pending = request;
        from->activation_destination = destination;
        if (!request) return 0;
        xdg_activation_token_v1_add_listener(request, &activation_listener, from);
        xdg_activation_token_v1_set_surface(request, from->wl_surf);
        if (from->wl_seat && from->input_serial)
            xdg_activation_token_v1_set_serial(request, from->input_serial, from->wl_seat);
        xdg_activation_token_v1_commit(request);
        return wl_display_flush(from->wl_dpy) >= 0 || errno == EAGAIN;
    }
    if (from->kind == UI_SURFACE_XCB && from->xroot == to->xroot) {
        xcb_client_message_event_t e = {
            .response_type = XCB_CLIENT_MESSAGE, .format = 32, .window = to->xwin,
            .type = intern(from->xcb, "_NET_ACTIVE_WINDOW"),
            .data.data32 = { 1, from->input_serial, from->xwin, 0, 0 },
        };
        if (!e.type) return 0;
        xcb_send_event(from->xcb, 0, from->xroot,
                       XCB_EVENT_MASK_SUBSTRUCTURE_REDIRECT | XCB_EVENT_MASK_SUBSTRUCTURE_NOTIFY,
                       (const char *)&e);
        return xcb_flush(from->xcb) > 0;
    }
    return 0;
}
