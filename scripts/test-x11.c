// Xwayland does not inherit wtype's transient Wayland keymap. Send chords
// directly to the independent test X server using its own keyboard layout.
#include <X11/Xlib.h>
#include <X11/extensions/XTest.h>
#include <stdio.h>

int main(int argc, char **argv) {
    if (argc < 2 || argc > 6) return 2;
    Display *d = XOpenDisplay(NULL);
    if (!d) return 1;
    KeyCode key[6];
    for (int i = 1; i < argc; ++i) {
        key[i] = XKeysymToKeycode(d, XStringToKeysym(argv[i]));
        if (!key[i]) {
            fprintf(stderr, "Missing keysym %s\n", argv[i]);
            return 1;
        }
    }
    for (int i = 1; i < argc; ++i) {
        XTestFakeKeyEvent(d, key[i], True, 20);
        XSync(d, False);
    }
    for (int i = argc - 1; i > 0; --i) XTestFakeKeyEvent(d, key[i], False, 15);
    XSync(d, False);
    XCloseDisplay(d);
    return 0;
}
