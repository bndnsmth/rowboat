// cc -std=c23 -ffunction-sections -Wl,--gc-sections -Ipkg/ui/wgpu/include -Ipkg/ui/upstream/linux scripts/test-text-storage.c $(pkg-config --cflags --libs harfbuzz fontconfig freetype2) -lm -o .deps/test-text-storage
// To compare stdout, put -DBASELINE -I/path/to/pre-edit/linux first.
#define _POSIX_C_SOURCE 200809L
#include <assert.h>
#include <unistd.h>
#include <hb-ft.h>
#ifndef BASELINE
static int fail_memory;
static FT_Error memory_face(FT_Library l, const FT_Byte *data, FT_Long size, FT_Long ix, FT_Face *f) {
    return fail_memory ? 1 : FT_New_Memory_Face(l, data, size, ix, f);
}
#define FT_New_Memory_Face memory_face
#endif
#define srgb_to_lin gpu_srgb_to_lin
#define draw gpu_draw
#include "wgpu_linux.c"
#undef draw
#undef srgb_to_lin
#ifndef BASELINE
static int fail_growth;
#define realloc(p,n) (fail_growth ? NULL : realloc(p,n))
#endif
#include "text_linux.c"
#undef realloc

static uint64_t digest;
static void hash(const void *data, size_t n) {
    const uint8_t *p = data;
    while (n--) digest = (digest ^ *p++) * 1099511628211ULL;
}

static float draw(UiText *t, unsigned face, unsigned size, const char *s, int wrap) {
    TextRun r = { .rect = { 1.25f, 2, 154, wrap ? 155 : size * 1.8f },
                  .byte_len = strlen(s), .size_milli = size * 16, .face = face, .rgba = {180, 100, 212, 255} };
    GlyphInst out[256] = {0};
    ClipRect clip = {0};
    uint32_t clips = 0;
    const uint8_t *bytes = (const uint8_t *)s;
    ui_text_begin_frame(t);
    uint32_t n = ui_text_shape(t, &r, 1, bytes, strlen(s), false, out, 0, 256, &clip, &clips, 1, 0);
    assert(n && clips == 1);
    float w = ui_text_measure(t, t->scale, bytes, strlen(s), size, face, NULL, 0);
    assert(w > 0);
    hash(&w, sizeof(w));
    hash(&clip, sizeof(clip));
    hash(out, n * sizeof(*out));
    uint32_t y0, y1;
    if (ui_text_take_dirty(t, &y0, &y1)) {
        hash(&y0, sizeof(y0));
        hash(&y1, sizeof(y1));
        hash(t->atlas + y0 * UI_ATLAS_DIM, (y1 - y0) * UI_ATLAS_DIM);
    }
    return w;
}

static void footprint(void) {
    FILE *fp = fopen("/proc/self/smaps", "r");
    if (!fp) return;
    char line[4096];
    unsigned rss = 0, mappings = 0, kb;
    bool font = false;
    while (fgets(line, sizeof(line), fp)) {
        if (strchr(line, '/')) {
            font = strstr(line, ".ttf") || strstr(line, ".otf") || strstr(line, ".ttc");
            mappings += font;
        } else if (font && sscanf(line, "Rss: %u", &kb) == 1) {
            rss += kb;
            font = false;
        }
    }
    fclose(fp);
    fprintf(stderr, "%u font mappings, %u KiB RSS\n", mappings, rss);
}

#ifndef BASELINE
static void *worker(void *arg) {
    UiText *t = arg;
    const uint8_t s[] = "Worker 中";
    for (unsigned size = 10; size < 114; size++) {
        SizedFont *f = get_font(t, 0, size * 16);
        assert(f && raster(t, f, FT_Get_Char_Index(f->ft, 'X'), 0));
        assert(ui_text_measure(t, 1, s, sizeof(s)-1, size, 0, NULL, 0) > 0);
        if (size % 8 == 0) forget_glyphs(t);
    }
    ui_measure_forget_text(t);
    return NULL;
}

static void check_cache(UiText *t) {
    SizedFont *f = get_font(t, 0, 192);
    assert(f);
    forget_glyphs(t);
    // Invalid glyphs cache empty bitmaps. Force 65 keys to the same home bucket.
    unsigned found = 0;
    for (uint32_t gid = 0xffffff; gid > 0x10000 && found < 65; --gid) {
        uint64_t key = ((uint64_t)f->key << 26) | ((uint64_t)gid << 2);
        if ((key * 0x9E3779B97F4A7C15ULL >> (64 - GLYPH_BITS)) != GLYPH_CAP - 2) continue;
        const GlyphEntry *e = raster(t, f, gid, 0);
        if (++found <= 64) {
            assert(e && !e->w && e->key == key && raster(t, f, gid, 0) == e);
        } else assert(!e && t->atlas_full);
    }
    assert(found == 65 && t->glyph_count == 64);
    ui_text_begin_frame(t);
    assert(!t->glyph_count && !t->atlas_full);
    t->shelf_y = UI_ATLAS_DIM - 1;
    unsigned gid = FT_Get_Char_Index(f->ft, 'A');
    assert(!raster(t, f, gid, 0) && !t->glyph_count && t->atlas_full);
    ui_text_begin_frame(t);
    assert(raster(t, f, gid, 0)->w && t->glyph_count == 1);
}

static void replace_font(UiText *t) {
    char dir[] = ".text-XXXXXX";
    assert(mkdtemp(dir));
    char path[128];
    snprintf(path, sizeof(path), "%s/font.ttf", dir);
    for (int i = 0; i < 2; i++) {
        const char *src = t->faces[i ? UI_FACE_MONO : 0].path;
        assert(!symlink(src, path));
        const uint8_t *name = (const uint8_t *)path;
        assert(ui_text_register_face(t, UI_FACE_USER, name, strlen(path), 0));
        ui_measure_note_face(t, UI_FACE_USER, name, strlen(path), 0, true);
        draw(t, UI_FACE_USER, 13, "Rebinding", 0);
        SizedFont *f = get_font(t, UI_FACE_USER, 13 * 16);
        assert(f && ui_font_file_current(f->file, src));
        unsigned matches = 0;
        for (unsigned j = 0; j < MEASURE_FONT_CAP; j++) {
            MeasureSizedFont *m = &g_measure.fonts[j];
            if (m->used && !strcmp(m->path, path)) {
                assert(m->file == f->file && m->ft != f->ft && m->hb != f->hb);
                matches++;
            }
        }
        assert(matches == 1 && !unlink(path));
    }
    assert(!rmdir(dir));
}
#endif

int main(void) {
    UiText *t = ui_text_create(1);
    assert(t);
    for (unsigned i = 10; i < 22; i++) draw(t, 0, i, "Plain ASCII text", 0);
    footprint();
#ifndef BASELINE
    assert(!t->resolved && files && !files->next && files->refs == 24);
    assert(t->glyph_count > 128);
    fprintf(stderr, "glyph storage: %zu bytes (%u live)\n",
            sizeof(t->glyph_index) + t->glyph_capacity * sizeof(GlyphEntry), t->glyph_count);
#endif
    for (unsigned i = 0; i < 180; i++) {
        if (i == 160) ui_text_set_scale(t, 1.5f);
        draw(t, i % 5, 10 + i % 31, "A\u1abf e\u0301 中 \U0010ffff\nwide line with ellipsis", i % 2);
    }
    printf("widths, clips, glyphs, dirty rows: %016llx\n", (unsigned long long)digest);
#ifndef BASELINE
    assert(t->resolved == 7);
    check_cache(t);
    replace_font(t);
    UiText *other = ui_text_create(1);
    assert(other);
    SizedFont *primary = get_font(other, 0, 192);
    assert(primary);
    fail_growth = 1;
    assert(!raster(other, primary, 1, 0) && !other->glyph_count);
    fail_growth = 0;
    pthread_t thread;
    assert(!pthread_create(&thread, NULL, worker, other));
    worker(t);
    assert(!pthread_join(thread, NULL));
    ui_text_destroy(other);
    fail_memory = 1;
    ui_text_set_scale(t, 2);
    SizedFont *f = get_font(t, 0, 192);
    assert(f && !f->file && f->ft);
    for (unsigned i = 0; i < MEASURE_FONT_CAP; i++) ui_measure_drop_locked(&g_measure.fonts[i]);
    hb_buffer_destroy(g_measure.buf);
    FT_Done_FreeType(g_measure.ft);
#endif
    ui_text_destroy(t);
#ifndef BASELINE
    assert(!files);
#endif
    FcFini();
}
