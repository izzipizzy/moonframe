// Private one-window VM probe. Interpose only calls from the pinned executable.
#import <AppKit/AppKit.h>
#import <QuartzCore/QuartzCore.h>
#import <CoreVideo/CoreVideo.h>
#import <objc/runtime.h>
#import <mach-o/dyld.h>
#include <dlfcn.h>
#include <pthread.h>
#include <stdatomic.h>
#include <unistd.h>

typedef long long Stamp;
static Stamp now(void) { return (Stamp)(CACurrentMediaTime() * 1000000); }
static atomic_llong start;
static BOOL hold, armed;
static const void *image;

static void mark(const char *name, Stamp t, Stamp a, Stamp b) {
    char buf[128];
    int n = snprintf(buf, sizeof buf, "route %s %lld %lld %lld\n", name, t, a, b);
    if (n > 0 && n < (int)sizeof buf) write(STDERR_FILENO, buf, n);
}
static BOOL active(void) {
    Stamp t = atomic_load(&start);
    return t && now() - t < 140000;
}

static NSEvent *(*next)(id, SEL, NSEventMask, NSDate *, NSRunLoopMode, BOOL);
static NSEvent *pollEvent(id app, SEL sel, NSEventMask mask, NSDate *date, NSRunLoopMode mode, BOOL dequeue) {
    Stamp in = now();
    NSEvent *e = next(app, sel, mask, date, mode, dequeue);
    Stamp out = now();
    if (dequeue && (e.type == NSEventTypeLeftMouseDown || e.type == NSEventTypeLeftMouseUp)) {
        if (e.type == NSEventTypeLeftMouseDown) atomic_store(&start, out);
        mark(e.type == NSEventTypeLeftMouseDown ? "down" : "up", out, in, e.eventNumber);
    } else if (active()) mark("other", out, in, e.type);
    return e;
}
static void (*sendWindow)(id, SEL, NSEvent *);
static void deliver(id window, SEL sel, NSEvent *e) {
    if (e.type == NSEventTypeLeftMouseDown && !atomic_load(&start)) atomic_store(&start, now());
    sendWindow(window, sel, e);
    if (e.type == NSEventTypeLeftMouseUp) armed = YES;
}
static void observe(CFRunLoopObserverRef obs, CFRunLoopActivity phase, void *context) {
    (void)obs;
    if (!active()) return;
    Stamp t = now();
    if (!context && phase == kCFRunLoopBeforeWaiting && armed) {
        armed = NO;
        if (hold) usleep(20000);
        mark("gate", t, now(), hold);
    }
    mark(context ? "late" : "early", now(), phase, 0);
}

static NSWindowOcclusionState (*occlusion)(id, SEL);
static BOOL (*resize)(id, SEL);
static void logCaller(const char *kind, void *caller, long value) {
    if (!active() || !pthread_main_np()) return;
    Dl_info info;
    if (dladdr(caller, &info) && info.dli_fbase == image)
        mark(kind, now(), (Stamp)((uintptr_t)caller - (uintptr_t)image), value);
}
static NSWindowOcclusionState visibility(id obj, SEL sel) {
    NSWindowOcclusionState state = occlusion(obj, sel);
    logCaller("visible", __builtin_return_address(0), state);
    return state;
}
static BOOL resizing(id obj, SEL sel) {
    BOOL state = resize(obj, sel);
    logCaller("resize", __builtin_return_address(0), state);
    return state;
}
static void install(NSInteger order, BOOL late) {
    CFRunLoopObserverContext ctx = {0, (void *)(uintptr_t)late, NULL, NULL, NULL};
    CFRunLoopObserverRef observer = CFRunLoopObserverCreate(NULL,
        kCFRunLoopBeforeWaiting | kCFRunLoopAfterWaiting, true, order, observe, &ctx);
    CFRunLoopAddObserver(CFRunLoopGetMain(), observer, kCFRunLoopCommonModes);
    CFRelease(observer);
}

__attribute__((constructor)) static void setup(void) {
    const char *mode = getenv("MF_ROUTE");
    if (!mode) return;
    hold = !strcmp(mode, "hold");
    image = _dyld_get_image_header(0);
    @autoreleasepool {
        next = (void *)method_setImplementation(class_getInstanceMethod([NSApplication class],
            @selector(nextEventMatchingMask:untilDate:inMode:dequeue:)), (IMP)pollEvent);
        sendWindow = (void *)method_setImplementation(class_getInstanceMethod([NSWindow class],
            @selector(sendEvent:)), (IMP)deliver);
        occlusion = (void *)method_setImplementation(class_getInstanceMethod([NSWindow class],
            @selector(occlusionState)), (IMP)visibility);
        resize = (void *)method_setImplementation(class_getInstanceMethod([NSWindow class],
            @selector(inLiveResize)), (IMP)resizing);
        install(LONG_MAX - 1, NO);
        install(LONG_MAX, YES);
    }
}
