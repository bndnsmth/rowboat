// Linux, after make deps. Run with a software Vulkan ICD for CPU-only testing.
// clang -std=c23 -Ipkg/ui/{wgpu/include,upstream/linux,upstream/mac} \
//   scripts/test-pipelines.c pkg/ui/upstream/linux/text_linux.c \
//   pkg/ui/wgpu/lib/libwgpu_native.a $(pkg-config --cflags --libs harfbuzz fontconfig freetype2) \
//   -lm -ldl -pthread -o .deps/test-pipelines
#define _POSIX_C_SOURCE 200809L
#include <assert.h>
#include <webgpu/webgpu.h>

static unsigned creations, releases;
static bool break_next;
static WGPURenderPipeline create_pipeline(WGPUDevice device, const WGPURenderPipelineDescriptor *desc) {
    ++creations;
    if (!break_next) return wgpuDeviceCreateRenderPipeline(device, desc);
    break_next = false;
    WGPURenderPipelineDescriptor bad = *desc;
    bad.vertex.entryPoint = (WGPUStringView){ "missing", 7 };
    WGPURenderPipeline invalid = wgpuDeviceCreateRenderPipeline(device, &bad);
    assert(invalid); // The pinned library returns a handle despite the validation error.
    return invalid;
}

static void release_pipeline(WGPURenderPipeline pipeline) {
    ++releases;
    wgpuRenderPipelineRelease(pipeline);
}

#define wgpuDeviceCreateRenderPipeline create_pipeline
#define wgpuRenderPipelineRelease release_pipeline
#include "../pkg/ui/upstream/linux/wgpu_linux.c"

static uint64_t frame(UiGpu *g, unsigned stage, uint32_t image) {
    ClipRect clip = { .rect = {0, 0, 16, 16} };
    QuadInst quad = { .rect = clip.rect, .clip = clip.rect, .fill = {1, 0, 0, 1} };
    TriInst tri = {0};
    StrokeInst stroke = {0};
    ImageInst img = { .rect = clip.rect, .clip = clip.rect, .uv = {0, 0, 1, 1},
                      .tint = {1, 1, 1, 1}, .image = image };
    return ui_gpu_render_scene(g, &tri, stage >= 1, &quad, 1, NULL, 0, NULL, 0,
                               &stroke, stage >= 2, &img, stage >= 3, &clip, 1, 0);
}

int main(void) {
    printf("wgpu-native: %#x\n", wgpuGetVersion());
    UiGpu *g = ui_gpu_create(NULL, 16, 16, 1);
    assert(g && !g->tri_pso && !g->stroke_pso && !g->image_pso);
    uint32_t image = ui_gpu_upload_image(g, 0, (uint8_t[]){0, 255, 0, 255}, 4, 1, 1);
    assert(image && frame(g, 0, image));
    uint8_t pixels[16 * 16 * 4];
    assert(ui_gpu_read_pixels(g, pixels, sizeof pixels) == sizeof pixels);
    assert(pixels[2] == 255 && pixels[1] == 0);
    WGPURenderPipeline *slots[] = { &g->tri_pso, &g->stroke_pso, &g->image_pso };
    for (unsigned i = 0; i < 3; ++i) {
        unsigned before = creations;
        break_next = true;
        assert(!frame(g, i + 1, image));
        assert(!*slots[i] && releases == i + 1 && creations == before + 1);
        assert(frame(g, i + 1, image) && *slots[i]);
        assert(frame(g, i + 1, image) && creations == before + 2);
    }
    assert(ui_gpu_read_pixels(g, pixels, sizeof pixels) == sizeof pixels);
    assert(pixels[2] == 0 && pixels[1] == 255);
    ui_gpu_destroy(g);
    assert(creations == releases);
    printf("OK: %u created, %u released, 3 retries, red then green\n", creations, releases);
}
