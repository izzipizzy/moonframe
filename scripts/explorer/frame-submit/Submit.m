// Opt-in benchmark for a single synthetic Metal window. No shader or app changes.
#import <QuartzCore/QuartzCore.h>
#import <Metal/Metal.h>
#import <objc/runtime.h>
#include <stdatomic.h>
#include <unistd.h>

typedef id<MTLCommandBuffer> Buffer;
typedef id<MTLTexture> Texture;
typedef id<CAMetalDrawable> Drawable;
static Drawable (*acquire)(CAMetalLayer *, SEL);
static void (*commit)(Buffer, SEL);
static void (*request)(Buffer, SEL, Drawable);
static void (*direct)(Drawable, SEL);
static id<MTLRenderCommandEncoder> (*encode)(Buffer, SEL, MTLRenderPassDescriptor *);
static char sequenceKey, outputKey;
static atomic_int counter;
static long long clockUs(void) { return (long long)(CACurrentMediaTime() * 1e6); }

static void logTime(const char *kind, int seq, long long at, long long a, long long b) {
    char line[160];
    int length = snprintf(line, sizeof line, "submit %s %d %lld %lld %lld\n", kind, seq, at, a, b);
    if (length > 0 && length < (int)sizeof line) write(STDERR_FILENO, line, (size_t)length);
}

static int number(id object) {
    return [objc_getAssociatedObject(object, &sequenceKey) intValue];
}

static void markOutput(Buffer cb, Texture tex) {
    if (number(tex)) objc_setAssociatedObject(cb, &outputKey, tex, OBJC_ASSOCIATION_RETAIN_NONATOMIC);
}

static id<MTLRenderCommandEncoder> render(Buffer cb, SEL sel, MTLRenderPassDescriptor *pass) {
    markOutput(cb, pass.colorAttachments[0].texture);
    markOutput(cb, pass.colorAttachments[0].resolveTexture);
    return encode(cb, sel, pass);
}

static void willPresent(Buffer cb, SEL sel, Drawable d) {
    int n = number(d);
    if (n) {
        markOutput(cb, d.texture);
        logTime("request", n, clockUs(), 0, 0);
    }
    request(cb, sel, d);
}

static void present(Drawable d, SEL sel) {
    int n = number(d);
    if (n) logTime("direct", n, clockUs(), 0, 0);
    direct(d, sel);
}

// Encode 0xD3, frame number and its complement outside the click grid.
// A single 192 x 16 physical pixel blit in this drawable's command buffer.
static id<MTLBuffer> stripe(Buffer cb, Texture tex, int n) {
    if (tex.width < 640 || tex.height < 64 || n > 255 || tex.framebufferOnly) return nil;
    NSUInteger bpp;
    switch (tex.pixelFormat) {
        case MTLPixelFormatBGRA8Unorm:
        case MTLPixelFormatBGRA8Unorm_sRGB:
        case MTLPixelFormatRGBA8Unorm:
        case MTLPixelFormatRGBA8Unorm_sRGB: bpp = 4; break;
        case MTLPixelFormatRGBA16Float: bpp = 8; break;
        default: return nil;
    }
    NSUInteger pitch = 192 * bpp;
    id<MTLBuffer> bytes = [tex.device newBufferWithLength:16*pitch options:MTLResourceStorageModeShared];
    if (!bytes) return nil;
    unsigned code = (0xd3u << 16) | ((unsigned)n << 8) | (255u - (unsigned)n);
    for (int x=0; x<192; ++x) {
        int white = (code >> (23 - x/8)) & 1;
        if (bpp == 4) ((uint32_t *)bytes.contents)[x] = white ? 0xffffffff : 0xff000000;
        else ((uint64_t *)bytes.contents)[x] = white ? 0x3c003c003c003c00 : 0x3c00000000000000;
    }
    for (int y=1; y<16; ++y) memcpy((char *)bytes.contents + y*pitch, bytes.contents, pitch);
    id<MTLBlitCommandEncoder> blit = [cb blitCommandEncoder];
    [blit copyFromBuffer:bytes sourceOffset:0 sourceBytesPerRow:pitch sourceBytesPerImage:16*pitch
              sourceSize:MTLSizeMake(192,16,1) toTexture:tex destinationSlice:0 destinationLevel:0
       destinationOrigin:MTLOriginMake(tex.width/2 + 128, tex.height/2, 0)];
    [blit endEncoding];
    return bytes;
}

static void submit(Buffer cb, SEL sel) {
    Texture tex = objc_getAssociatedObject(cb, &outputKey);
    int n = number(tex);
    if (!n) { commit(cb, sel); return; }
    long long entry = clockUs();
    id<MTLBuffer> bytes = stripe(cb, tex, n);
    [cb addCompletedHandler:^(Buffer done) {
        long long at = clockUs();
        logTime("complete", n, at, done.status, bytes.length);
    }];
    objc_setAssociatedObject(cb, &outputKey, nil, OBJC_ASSOCIATION_ASSIGN);
    long long before = clockUs();
    commit(cb, sel);
    logTime("commit", n, before, entry, clockUs());
}

static IMP hook(Class cls, SEL selector, IMP replacement) {
    Method method = class_getInstanceMethod(cls, selector);
    if (!method) _exit(92);
    return method_setImplementation(method, replacement);
}

static Drawable obtain(CAMetalLayer *layer, SEL sel) {
    if (layer.framebufferOnly) layer.framebufferOnly = NO;
    Drawable d = acquire(layer, sel);
    if (!d) return nil;
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        id<MTLCommandQueue> queue = [layer.device newCommandQueue];
        Class cls = object_getClass([queue commandBuffer]);
        encode = (void *)hook(cls, @selector(renderCommandEncoderWithDescriptor:), (IMP)render);
        request = (void *)hook(cls, @selector(presentDrawable:), (IMP)willPresent);
        commit = (void *)hook(cls, @selector(commit), (IMP)submit);
        direct = (void *)hook(object_getClass(d), @selector(present), (IMP)present);
    });
    int n = atomic_fetch_add(&counter, 1) + 1;
    objc_setAssociatedObject(d, &sequenceKey, @(n), OBJC_ASSOCIATION_RETAIN_NONATOMIC);
    objc_setAssociatedObject(d.texture, &sequenceKey, @(n), OBJC_ASSOCIATION_RETAIN_NONATOMIC);
    logTime("acquire", n, clockUs(), d.drawableID, d.texture.pixelFormat);
    [d addPresentedHandler:^(id<MTLDrawable> shown) {
        long long at = clockUs();
        logTime("shown", n, at, shown.drawableID, (long long)(shown.presentedTime * 1e6));
    }];
    return d;
}

__attribute__((constructor)) static void enable(void) {
    if (!getenv("MF_FIXTURE_STRIPE")) return;
    unsetenv("MF_FIXTURE_STRIPE");
    acquire = (void *)hook([CAMetalLayer class], @selector(nextDrawable), (IMP)obtain);
}
