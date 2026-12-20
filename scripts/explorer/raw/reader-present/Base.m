// Opt-in, single CAMetalLayer fixture. No readback, stripe, texture changes or input.
#import <QuartzCore/QuartzCore.h>
#import <Metal/Metal.h>
#import <CoreVideo/CoreVideo.h>
#import <objc/runtime.h>
#include <mach/mach_time.h>
#include <stdatomic.h>
#include <unistd.h>
#include <math.h>

typedef id<MTLCommandBuffer> Buffer;
typedef id<CAMetalDrawable> Drawable;
typedef unsigned long long Stamp;
static Drawable (*next)(CAMetalLayer *, SEL);
static void (*request)(Buffer, SEL, Drawable);
static void (*commit)(Buffer, SEL);
static id<MTLRenderCommandEncoder> (*encode)(Buffer, SEL, MTLRenderPassDescriptor *);
static void (*direct)(Drawable, SEL);
static char sequenceKey, bufferKey;
static atomic_uint count;
static mach_timebase_info_data_t clockBase;
static __weak CAMetalLayer *owner;

static Stamp ns(double seconds) { return llround(seconds * 1e9); }
static Stamp now(void) {
    return (Stamp)(((__uint128_t)mach_absolute_time() * clockBase.numer) / clockBase.denom);
}
static void event(const char *name, unsigned seq, Stamp tick, Stamp a, Stamp b) {
    char line[160];
    int n = snprintf(line, sizeof line, "hardware %s %u %llu %llu %llu\n", name, seq, tick, a, b);
    if (n > 0 && n < (int)sizeof line) write(STDERR_FILENO, line, (size_t)n);
}
static void calibrate(void) {
    Stamp lo = now(), media = ns(CACurrentMediaTime());
    event("calibrate", 0, lo, media, now());
}

static void mark(Buffer command, NSNumber *number) {
    if (!number) return;
    NSNumber *prior = objc_getAssociatedObject(command, &bufferKey);
    if (prior && ![prior isEqual:number]) _exit(95);
    objc_setAssociatedObject(command, &bufferKey, number, OBJC_ASSOCIATION_RETAIN_NONATOMIC);
}

// GPUI's first drawable can use present on the drawable itself after committing.
static id<MTLRenderCommandEncoder> render(Buffer command, SEL method, MTLRenderPassDescriptor *pass) {
    mark(command, objc_getAssociatedObject(pass.colorAttachments[0].texture, &sequenceKey));
    mark(command, objc_getAssociatedObject(pass.colorAttachments[0].resolveTexture, &sequenceKey));
    return encode(command, method, pass);
}

static void present(Drawable d, SEL method) {
    NSNumber *number = objc_getAssociatedObject(d, &sequenceKey);
    if (number) event("direct", number.unsignedIntValue, now(), d.drawableID, 0);
    direct(d, method);
}

static void enqueue(Buffer command, SEL method, Drawable d) {
    NSNumber *number = objc_getAssociatedObject(d, &sequenceKey);
    if (number) {
        mark(command, number);
        event("request", number.unsignedIntValue, now(), d.drawableID, 0);
    }
    request(command, method, d);
}

static void forward(Buffer command, SEL method) {
    NSNumber *number = objc_getAssociatedObject(command, &bufferKey);
    if (!number) { commit(command, method); return; }
    unsigned seq = number.unsignedIntValue;
    objc_setAssociatedObject(command, &bufferKey, nil, OBJC_ASSOCIATION_ASSIGN);
    [command addCompletedHandler:^(Buffer done) {
        Stamp tick = now();
        event("complete", seq, tick, done.status, ns(done.GPUEndTime));
    }];
    Stamp before = now();
    commit(command, method);
    event("commit", seq, before, now(), 0);
}

static IMP replace(Class cls, SEL sel, IMP imp) {
    Method method = class_getInstanceMethod(cls, sel);
    if (!method) _exit(96);
    return method_setImplementation(method, imp);
}

// A CV reference uses the main display. Never use the prediction as a drawable deadline.
// CVDisplayLink exposes host ticks without creating an AppKit application.
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wdeprecated-declarations"
static CVDisplayLinkRef reference;
static void observeRefresh(void) {
    if (CVDisplayLinkCreateWithCGDisplay(CGMainDisplayID(), &reference) != kCVReturnSuccess) _exit(91);
    CVReturn status = CVDisplayLinkSetOutputHandler(reference, ^CVReturn(
        CVDisplayLinkRef link, const CVTimeStamp *current, const CVTimeStamp *target,
        CVOptionFlags inFlags, CVOptionFlags *outFlags) {
        (void)link; (void)inFlags; (void)outFlags;
        Stamp tick = now();
        if (!(current->flags & target->flags & kCVTimeStampHostTimeValid)) {
            event("invalid", 0, tick, current->flags, target->flags);
        } else {
            event("refresh", 0, tick, current->hostTime, target->hostTime);
        }
        return kCVReturnSuccess;
    });
    if (status || CVDisplayLinkStart(reference)) _exit(92);
}
#pragma clang diagnostic pop

// CAMetalDisplayLink can supply a drawable without calling public nextDrawable.
void registerHardwareDrawable(Drawable d) {
    CAMetalLayer *layer = d.layer;
    if (objc_getAssociatedObject(d, &sequenceKey)) _exit(97);
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        owner = layer;
        id<MTLCommandQueue> queue = [layer.device newCommandQueue];
        Class cls = object_getClass([queue commandBuffer]);
        encode = (void *)replace(cls, @selector(renderCommandEncoderWithDescriptor:), (IMP)render);
        direct = (void *)replace(object_getClass(d), @selector(present), (IMP)present);
        request = (void *)replace(cls, @selector(presentDrawable:), (IMP)enqueue);
        commit = (void *)replace(cls, @selector(commit), (IMP)forward);
    });
    if (owner != layer || d.layer != owner) _exit(94);
    unsigned seq = atomic_fetch_add(&count, 1)+1;
    objc_setAssociatedObject(d, &sequenceKey, @(seq), OBJC_ASSOCIATION_RETAIN_NONATOMIC);
    objc_setAssociatedObject(d.texture, &sequenceKey, @(seq), OBJC_ASSOCIATION_RETAIN_NONATOMIC);
    calibrate();
    event("acquire", seq, now(), d.drawableID, d.texture.pixelFormat);
    [d addPresentedHandler:^(id<MTLDrawable> shown) {
        Stamp at = now();
        event("shown", seq, at, shown.drawableID, ns(shown.presentedTime));
    }];
}

static Drawable obtain(CAMetalLayer *layer, SEL sel) {
    Drawable d = next(layer, sel);
    if (d) registerHardwareDrawable(d);
    else event("empty", 0, now(), 0, 0);
    return d;
}

__attribute__((constructor)) static void start(void) {
    if (!getenv("MF_HARDWARE_PROBE")) return;
    unsetenv("MF_HARDWARE_PROBE");
    unsetenv("DYLD_INSERT_LIBRARIES");
    if (mach_timebase_info(&clockBase) != KERN_SUCCESS) _exit(93);
    event("clock", 0, now(), clockBase.numer, clockBase.denom);
    calibrate();
    next = (void *)replace([CAMetalLayer class], @selector(nextDrawable), (IMP)obtain);
    dispatch_async(dispatch_get_main_queue(), ^{ observeRefresh(); });
}
