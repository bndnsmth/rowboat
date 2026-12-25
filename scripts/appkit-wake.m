// Exercise the production queue, including static callbacks, in one process.
// Never order either test window on screen or activate the application.

static uint64_t first_host, second_host;
static bool probe(const char *name, uint32_t kind, int32_t value, void (^fire)(void)) {
    if (!async_wake_clear_inbox(first_host) || !async_wake_clear_inbox(second_host)) return false;
    __block bool fired = false;
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 35 * NSEC_PER_MSEC), dispatch_get_main_queue(), ^{
        fire();
        fired = true;
    });
    uint64_t start = mac_mono_ns();
    // Same order as Runner.poll_and_begin_route. Ignore unrelated startup events.
    for (;;) {
        HostEvent ev[64];
        uint64_t n = blood_ui_poll_live(first_host, 1000, ev, 64, async_wake_handled_live, 1);
        for (uint64_t i = 0; i < n; ++i) if (ev[i].kind == kind && ev[i].a == value) return false;
        uint64_t ms = (mac_mono_ns() - start) / NSEC_PER_MSEC;
        n = blood_ui_poll_live(second_host, 0, ev, 64, async_wake_handled_live, 1);
        for (uint64_t i = 0; fired && i < n; ++i) {
            if (ev[i].kind == kind && ev[i].a == value) {
                fprintf(stderr, "secondary %s: %llu ms\n", name, (unsigned long long)ms);
                return ms < 500;
            }
        }
        if (ms >= 500) { fprintf(stderr, "missing secondary %s\n", name); return false; }
    }
}

static bool run_probes(void) {
    BORROW_SHELL(s, second_host);
    if (!s || s->headless || !s->window || !s->metal_view || !s->delegate) return false;
    NSWindow *win = s->window;
    if ((win.styleMask & NSWindowStyleMaskFullSizeContentView) ||
        win.titleVisibility != NSWindowTitleVisible || win.titlebarAppearsTransparent ||
        !NSEqualSizes(win.contentView.bounds.size, NSMakeSize(240, 180))) return false;
    const NSWindowButton controls[] = { NSWindowCloseButton, NSWindowMiniaturizeButton, NSWindowZoomButton };
    for (size_t i = 0; i < sizeof(controls) / sizeof(controls[0]); ++i) {
        NSButton *button = [win standardWindowButton:controls[i]];
        if (!button) return false;
        NSRect frame = [button convertRect:button.bounds toView:win.contentView];
        if (NSIntersectsRect(frame, win.contentView.bounds)) return false;
    }
    blood_ui_set_logical_size(second_host, 300, 200);
    if (!NSEqualSizes(win.contentView.bounds.size, NSMakeSize(300, 200)) ||
        !NSEqualSizes(s->metal_view.bounds.size, NSMakeSize(300, 200))) return false;
    // As in ui_shell_test_occlusion: allow logical repaint on an ordered-out window.
    ui_shell_core_set_visible(&s->core, true);
    if (!async_wake_clear_inbox(first_host) || !async_wake_clear_inbox(second_host)) return false;
    // Pending before the wait, with no posted sentinel.
    if (!inbox_push(s, (HostEvent){ .kind = 7, .a = 65, .t_ns = shell_now_ns(s) })) return false;
    HostEvent ev[64];
    uint64_t t = mac_mono_ns();
    blood_ui_poll(first_host, 1000, ev, 64);
    if (mac_mono_ns() - t > 500 * NSEC_PER_MSEC || blood_ui_poll(second_host, 0, ev, 64) != 1 || ev[0].a != 65) return false;
    if (!probe("posted input", 7, 66, ^{ blood_ui_post_event(second_host, 7, 0, 66, 0); })) return false;
    if (!probe("resize", 2, 321 * 16, ^{ [s->metal_view setFrameSize:NSMakeSize(321, 203)]; })) return false;
    if (!probe("icon repaint", 2, 321 * 16, ^{ on_icon_ready(s); })) return false;
    if (!probe("uncover", 2, 321 * 16, ^{
        update_occlusion(s, 0); s->deferred_frame = true;
        update_occlusion(s, NSWindowOcclusionStateVisible);
    })) return false;
    if (!probe("accessibility", UI_EV_A11Y_ACTION, 42, ^{ on_a11y_action(s, 1, 42); })) return false;
    if (!probe("focus", UI_EV_FOCUS, 0, ^{ [s->delegate windowDidBecomeKey:[NSNotification notificationWithName:NSWindowDidBecomeKeyNotification object:s->window]]; })) return false;
    if (!probe("blur", UI_EV_BLUR, 0, ^{ [s->delegate windowDidResignKey:[NSNotification notificationWithName:NSWindowDidResignKeyNotification object:s->window]]; })) return false;
    if (!probe("display link", 1, 0, ^{
        s->link_running = true; [s->delegate onDisplayLink:nil]; s->link_running = false;
    })) return false;
    int fds[2];
    if (pipe(fds)) return false;
    int reader = fds[0], writer = fds[1];
    uint64_t watch = blood_ui_watch_fd(second_host, reader, 0x4001);
    bool ok = watch && probe("FD", 0x4001, reader, ^{ (void)write(writer, "x", 1); });
    if (watch) blood_ui_unwatch_fd(watch);
    close(reader); close(writer);
    return ok && probe("close", UI_INBOX_EV_QUIT, 0, ^{ [s->delegate windowShouldClose:s->window]; });
}

int main(void) {
    @autoreleasepool {
        [NSApplication sharedApplication];
        [NSApp setActivationPolicy:NSApplicationActivationPolicyProhibited];
        [NSApp finishLaunching];
        g_app_inited = true; // Skip regular launch policy and menu setup.
        uint64_t flags = UI_WINDOW_STANDARD | UI_WINDOW_START_HIDDEN | UI_WINDOW_IGNORES_MOUSE;
        first_host = blood_ui_open(240, 180, (const uint8_t *)"first", 5, flags);
        second_host = blood_ui_open(240, 180, (const uint8_t *)"second", 6, flags);
        bool ok = first_host && second_host && run_probes();
        if (second_host) blood_ui_close(second_host);
        if (first_host) blood_ui_close(first_host);
        return ok ? 0 : 1;
    }
}
