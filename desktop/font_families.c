// CoreText's family collection is process-local. Return whole UTF-8 names,
// without requiring Fontconfig or linking CoreText into rowboatctl.
#include <stdint.h>
#include <stddef.h>
#ifdef __APPLE__
#include <CoreText/CoreText.h>
#include <string.h>
uint64_t rb_font_families(uint8_t *out, size_t capacity) {
    CFArrayRef names = CTFontManagerCopyAvailableFontFamilyNames();
    if (!names) return 0;
    size_t used = 0;
    for (CFIndex i = 0; i < CFArrayGetCount(names); i++) {
        CFStringRef name = CFArrayGetValueAtIndex(names, i);
        if (!name || CFStringGetLength(name) > 256) continue;
        uint8_t bytes[256];
        CFIndex n = 0;
        CFRange all = CFRangeMake(0, CFStringGetLength(name));
        if (CFStringGetBytes(name, all, kCFStringEncodingUTF8, 0, false,
                bytes, sizeof bytes, &n) != all.length || n <= 0) continue;
        if (memchr(bytes, '\n', n) || memchr(bytes, 0, n)) continue;
        if (capacity - used <= (size_t)n) break;
        memcpy(out + used, bytes, n);
        used += n;
        out[used++] = '\n';
    }
    CFRelease(names);
    return used;
}
#else
uint64_t rb_system_appearance(void) { return 0; }
uint64_t rb_font_families(uint8_t *out, size_t capacity) {
    (void)out; (void)capacity; return 0;
}
#endif
