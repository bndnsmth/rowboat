// Security.framework owns the returned CFData. Copy bytes into the caller's
// bounded buffer, never a NUL-terminated or implicitly normalized string.
#include <stdint.h>
#include <stddef.h>
#ifdef __APPLE__
#include <CoreFoundation/CoreFoundation.h>
#include <Security/Security.h>
#include <dlfcn.h>
#include <pthread.h>

// dlsym returns the address of each export. A CF reference constant needs
// one more dereference; a callback table is already a struct at that address.
#define CF_SYMBOLS(X, REF) \
    X(CFStringCreateWithCString) X(CFRelease) X(CFGetTypeID) \
    X(CFDictionaryCreateMutable) X(CFDictionaryCreate) \
    X(CFDictionarySetValue) X(CFDictionaryRemoveValue) \
    X(CFDataCreate) X(CFDataGetTypeID) X(CFDataGetLength) X(CFDataGetBytes) \
    X(kCFTypeDictionaryKeyCallBacks) X(kCFTypeDictionaryValueCallBacks) \
    REF(kCFBooleanFalse) REF(kCFBooleanTrue)
#define SEC_SYMBOLS(X, REF) \
    X(SecItemCopyMatching) X(SecItemAdd) X(SecItemUpdate) X(SecItemDelete) \
    REF(kSecClass) REF(kSecClassGenericPassword) REF(kSecAttrService) \
    REF(kSecAttrAccount) REF(kSecAttrSynchronizable) REF(kSecMatchLimit) \
    REF(kSecMatchLimitOne) REF(kSecReturnData) REF(kSecValueData)

#define DECLARE(sym) __typeof__(&sym) sym;
static struct {
    CF_SYMBOLS(DECLARE, DECLARE)
    SEC_SYMBOLS(DECLARE, DECLARE)
} api;
#undef DECLARE

static pthread_once_t once = PTHREAD_ONCE_INIT;
static int ready;

// Keep the frameworks loaded for the lifetime of the function pointers.
static void load_keychain(void) {
    void *handle = dlopen("/System/Library/Frameworks/CoreFoundation.framework/CoreFoundation",
                          RTLD_LOCAL | RTLD_NOW);
    if (!handle) return;
#define LOAD(sym) api.sym = (__typeof__(&sym))dlsym(handle, #sym); if (!api.sym) return;
#define LOAD_REF(sym) LOAD(sym) if (!*api.sym) return;
    CF_SYMBOLS(LOAD, LOAD_REF)
    handle = dlopen("/System/Library/Frameworks/Security.framework/Security",
                    RTLD_LOCAL | RTLD_NOW);
    if (!handle) return;
    SEC_SYMBOLS(LOAD, LOAD_REF)
#undef LOAD_REF
#undef LOAD
    ready = 1;
}
#undef CF_SYMBOLS
#undef SEC_SYMBOLS

static CFMutableDictionaryRef keychain_item(const char *id) {
    if (!id || !*id) return NULL;
    if (pthread_once(&once, load_keychain) != 0 || !ready) return NULL;
    CFStringRef name = api.CFStringCreateWithCString(NULL, id, kCFStringEncodingUTF8);
    if (!name) return NULL;
    // CFSTR would introduce a link-time reference to CoreFoundation.
    CFStringRef service = api.CFStringCreateWithCString(NULL, "dev.bndnsmth.rowboat",
                                                       kCFStringEncodingUTF8);
    if (!service) { api.CFRelease(name); return NULL; }
    CFMutableDictionaryRef q = api.CFDictionaryCreateMutable(NULL, 0,
        api.kCFTypeDictionaryKeyCallBacks, api.kCFTypeDictionaryValueCallBacks);
    if (q) {
        api.CFDictionarySetValue(q, *api.kSecClass, *api.kSecClassGenericPassword);
        api.CFDictionarySetValue(q, *api.kSecAttrService, service);
        api.CFDictionarySetValue(q, *api.kSecAttrAccount, name);
        api.CFDictionarySetValue(q, *api.kSecAttrSynchronizable, *api.kCFBooleanFalse);
    }
    api.CFRelease(service);
    api.CFRelease(name);
    return q;
}

int64_t rb_keychain_read(const char *id, uint8_t *out, size_t capacity) {
    CFMutableDictionaryRef q = keychain_item(id);
    if (!q) return -1;
    api.CFDictionarySetValue(q, *api.kSecMatchLimit, *api.kSecMatchLimitOne);
    api.CFDictionarySetValue(q, *api.kSecReturnData, *api.kCFBooleanTrue);
    CFTypeRef value = NULL;
    OSStatus status = api.SecItemCopyMatching(q, &value);
    api.CFRelease(q);
    int64_t result = status == errSecItemNotFound ? -2 : -1;
    if (status == errSecSuccess && value && api.CFGetTypeID(value) == api.CFDataGetTypeID()) {
        CFIndex n = api.CFDataGetLength(value);
        if (n >= 0 && (size_t)n <= capacity) {
            if (n) api.CFDataGetBytes(value, CFRangeMake(0, n), out);
            result = n;
        }
    }
    if (value) api.CFRelease(value);
    return result;
}

int rb_keychain_set(const char *id, const uint8_t *data, size_t size) {
    if (size >= 8192) return -1;
    CFMutableDictionaryRef q = keychain_item(id);
    if (!q) return -1;
    CFDataRef bytes = api.CFDataCreate(NULL, size ? data : (const uint8_t *)"", (CFIndex)size);
    if (!bytes) { api.CFRelease(q); return -1; }
    api.CFDictionarySetValue(q, *api.kSecValueData, bytes);
    OSStatus status = api.SecItemAdd(q, NULL);
    if (status == errSecDuplicateItem) {
        // Update in place so the original access controls remain in effect.
        api.CFDictionaryRemoveValue(q, *api.kSecValueData);
        const void *keys[] = { *api.kSecValueData }, *values[] = { bytes };
        CFDictionaryRef update = api.CFDictionaryCreate(NULL, keys, values, 1,
            api.kCFTypeDictionaryKeyCallBacks, api.kCFTypeDictionaryValueCallBacks);
        if (update) { status = api.SecItemUpdate(q, update); api.CFRelease(update); }
    }
    api.CFRelease(bytes);
    api.CFRelease(q);
    return status == errSecSuccess ? 0 : -1;
}

int rb_keychain_remove(const char *id) {
    CFMutableDictionaryRef q = keychain_item(id);
    if (!q) return -1;
    OSStatus status = api.SecItemDelete(q);
    api.CFRelease(q);
    return status == errSecSuccess || status == errSecItemNotFound ? 0 : -1;
}
#else
int64_t rb_keychain_read(const char *id, uint8_t *out, size_t capacity) {
    (void)id; (void)out; (void)capacity; return -1;
}
int rb_keychain_set(const char *id, const uint8_t *data, size_t size) {
    (void)id; (void)data; (void)size; return -1;
}
int rb_keychain_remove(const char *id) { (void)id; return -1; }
#endif
