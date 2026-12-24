#import <AppKit/AppKit.h>
#include <stdint.h>

// Read the application appearance. Each Rowboat window overrides its own
// appearance when the user picks a theme, independently of the system.
uint64_t rb_system_appearance(void) {
    if (![NSThread isMainThread] || !NSApp) return 0;
    @autoreleasepool {
        NSAppearanceName name = [NSApp.effectiveAppearance
            bestMatchFromAppearancesWithNames:@[NSAppearanceNameAqua, NSAppearanceNameDarkAqua]];
        if (!name) return 0;
        BOOL reduced = NSWorkspace.sharedWorkspace.accessibilityDisplayShouldReduceMotion;
        return 1u | ([name isEqualToString:NSAppearanceNameAqua] ? 2u : 0u) | (reduced ? 4u : 0u);
    }
}
