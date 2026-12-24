// SDK and dynamic binding smoke test. Inspect a query dictionary in memory
// without ever calling a SecItem operation or enumerating local credentials.
#include "../native/keychain.c"
#include <assert.h>
#include <stdio.h>

int main(void) {
#ifdef __APPLE__
    assert(!ready);
    assert(!keychain_item("") && !ready);
    CFMutableDictionaryRef item = keychain_item("rowboat-test-only");
    assert(ready && item);
    api.CFRelease(item);
    puts("Apple Keychain symbols and dictionary creation passed.");
#endif
    return 0;
}
