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
static atomic_bool skip;
static BOOL fallback, withhold, enabled;

static BOOL fromHost(void *caller) {
    Dl_info info;
    return enabled && dladdr(caller, &info) && strstr(info.dli_fname, "-parallel");
}
#define HOST() fromHost(__builtin_return_address(0))
#define PROBE(func) __attribute__((used,section("__DATA,__interpose"))) \
    static const struct { const void *newFn, *oldFn; } pair##func = { probe##func, func }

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
    if (e.type == NSEventTypeLeftMouseUp && withhold) atomic_store(&skip, true);
}
static void probeCFRunLoopWakeUp(CFRunLoopRef loop) {
    Stamp t = now();
    BOOL hit = active() && HOST();
    CFRunLoopWakeUp(loop);
    if (hit) mark("wake", t, now(), pthread_main_np());
}
PROBE(CFRunLoopWakeUp);

static CFRunLoopObserverCallBack clear;
static void clearing(CFRunLoopObserverRef obs, CFRunLoopActivity phase, void *ctx) {
    Stamp in = now();
    clear(obs, phase, ctx);
    if (active()) mark("clear", in, now(), phase);
}
static CFRunLoopObserverRef probeCFRunLoopObserverCreate(CFAllocatorRef allocator, CFOptionFlags flags,
        Boolean repeats, CFIndex order, CFRunLoopObserverCallBack callback, CFRunLoopObserverContext *context) {
    if (order == LONG_MAX && (flags & kCFRunLoopBeforeWaiting) && HOST() && !clear) {
        clear = callback;
        callback = clearing;
        mark("observer", now(), flags, 0);
    }
    return CFRunLoopObserverCreate(allocator, flags, repeats, order, callback, context);
}
PROBE(CFRunLoopObserverCreate);

static CVDisplayLinkOutputCallback original;
static CVReturn callback(CVDisplayLinkRef link, const CVTimeStamp *in, const CVTimeStamp *out,
                         CVOptionFlags flags, CVOptionFlags *result, void *ctx) {
    Stamp t = now();
    if (atomic_exchange(&skip, false)) {
        mark("withheld", t, now(), 0);
        return kCVReturnSuccess;
    }
    CVReturn status = original(link, in, out, flags, result, ctx);
    mark("tick", t, now(), status);
    return status;
}
static CVReturn probeCVDisplayLinkSetOutputCallback(CVDisplayLinkRef link, CVDisplayLinkOutputCallback fn, void *ctx) {
    if (HOST() && fn && (!original || original == fn)) {
        original = fn;
        fn = callback;
        mark("registered", now(), 0, 0);
    }
    return CVDisplayLinkSetOutputCallback(link, fn, ctx);
}
PROBE(CVDisplayLinkSetOutputCallback);
static CVReturn probeCVDisplayLinkCreateWithActiveCGDisplays(CVDisplayLinkRef *link) {
    if (fallback && HOST()) {
        mark("fallback", now(), 0, 0);
        return kCVReturnError;
    }
    return CVDisplayLinkCreateWithActiveCGDisplays(link);
}
PROBE(CVDisplayLinkCreateWithActiveCGDisplays);
static CVReturn probeCVDisplayLinkStart(CVDisplayLinkRef link) {
    BOOL hit = HOST();
    Stamp t = now();
    CVReturn status = CVDisplayLinkStart(link);
    if (hit) mark("start", t, now(), status);
    return status;
}
PROBE(CVDisplayLinkStart);

__attribute__((constructor)) static void setup(void) {
    const char *mode = getenv("MF_ROUTE");
    if (!mode) return;
    fallback = !strcmp(mode, "fallback");
    withhold = !strcmp(mode, "skip");

    enabled = YES;
    @autoreleasepool {
        next = (void *)method_setImplementation(class_getInstanceMethod([NSApplication class],
            @selector(nextEventMatchingMask:untilDate:inMode:dequeue:)), (IMP)pollEvent);
        sendWindow = (void *)method_setImplementation(class_getInstanceMethod([NSWindow class],
            @selector(sendEvent:)), (IMP)deliver);
    }
}
