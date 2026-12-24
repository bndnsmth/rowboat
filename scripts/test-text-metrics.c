// From the project root, after upstream.sh:
// cc -std=c11 scripts/test-text-metrics.c $(pkg-config --cflags --libs harfbuzz fontconfig freetype2) -lm -o .deps/test-text-metrics
#define _POSIX_C_SOURCE 200809L
#define UI_LINUX_HAS_WGPU 0
#include <assert.h>
#include <fontconfig/fontconfig.h>
#include <hb-ft.h>

static int fail, buffers, libraries;
static hb_buffer_t *make_buf(void) { buffers++; return hb_buffer_create(); }
static void drop_buf(hb_buffer_t *b) { buffers--; hb_buffer_destroy(b); }
static FT_Error init_ft(FT_Library *l) {
    if (fail == 1) return 1;
    libraries++;
    return FT_Init_FreeType(l);
}
static FT_Error done_ft(FT_Library l) { libraries--; return FT_Done_FreeType(l); }
static FcPattern *match(FcConfig *c, FcPattern *p, FcResult *r) {
    if (fail == 3) { *r = FcResultNoMatch; return NULL; }
    return FcFontMatch(c, p, r);
}
#define hb_buffer_create make_buf
#define hb_buffer_destroy drop_buf
#define FT_Init_FreeType init_ft
#define FT_Done_FreeType done_ft
#define FcInit() (fail != 2 && FcInit())
#define FcFontMatch match
#include "../pkg/ui/upstream/linux/wgpu_linux.c"
#include "../pkg/ui/upstream/linux/text_linux.c"

static float check(UiText *t, const char *s, float scale) {
    const uint8_t *bytes = (const uint8_t *)s;
    ui_text_set_scale(t, scale);
    t->run_size = ui_linux_size_milli(12);
    t->resolved = 0;
    SizedFont *f = get_font(t, 0, t->run_size);
    assert(f);
    float px;
    unsigned n = shape(t, f, bytes, strlen(s), &px);
    float pt = ui_text_measure(t, scale, bytes, strlen(s), 12, 0, NULL, 0);
    printf("%s @ %.6f: %.6f pt, %.6f px; glyph@byte", s, scale, pt, px);
    for (unsigned i = 0; i < n; ++i) printf(" %u@%u", t->shaped[i].gid, t->shaped[i].cluster);
    puts("");
    assert(fabsf(pt * scale - px) < .001f && px > 0);
    return px;
}

int main(int argc, char **argv) {
    setbuf(stdout, NULL);
    if (argc == 1 || !strcmp(argv[1], "init")) {
        for (fail = 3; fail >= 1; --fail) {
            assert(!ui_measure_ensure_init_locked());
            printf("failure %d: buffers=%d libraries=%d\n", fail, buffers, libraries);
            assert(!buffers && !libraries && !g_measure.buf && !g_measure.ft);
        }
        assert(ui_measure_ensure_init_locked());
    }
    UiText *t = ui_text_create(1);
    assert(t);
    if (argc == 1 || !strcmp(argv[1], "scale")) {
        float a = 150.f / 120, b = 151.f / 120;
        assert(ui_linux_px_q4(192, a) == ui_linux_px_q4(192, b));
        float px = check(t, "Metrics", a);
        assert(check(t, "Metrics", b) == px);
        assert(check(t, "Metrics", a) == px);
    }
    if (argc == 1 || !strcmp(argv[1], "marks")) {
        float base = check(t, "A", 1);
        assert(check(t, "A\uFE0F", 1) == base);
        check(t, "A\u1ABF", 1);
        assert(t->shaped[1].cluster == 1);
        check(t, "e\u0301", 1);
        float wide = check(t, "中", 1);
        assert(check(t, "中\uFE0F", 1) == wide);
    }
    ui_text_destroy(t);
    assert(buffers == 1 && libraries == 1);
}
