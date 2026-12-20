// Built and loaded solely in the disposable guest's synthetic input examples.
// Record lengths and positions only. No text requests and no candidate interaction.
#import <AppKit/AppKit.h>
#import <objc/runtime.h>
#include <sys/time.h>
#include <unistd.h>

typedef void (*Dispatch)(id, SEL, NSEvent *);
static Dispatch original;
static int sequence;

static long long stamp(void) {
    struct timeval tv;
    gettimeofday(&tv, NULL);
    return tv.tv_sec * 1000000LL + tv.tv_usec;
}

static void inspect(NSWindow *window, int index, const char *phase, long long time) {
    id responder = window.firstResponder;
    int readable = [responder respondsToSelector:@selector(markedRange)];
    NSRange mark = readable ? [(id<NSTextInputClient>)responder markedRange] : NSMakeRange(NSNotFound, 0);
    long offset = mark.location == NSNotFound ? -1 : (long)mark.location;
    fprintf(stderr, "MF_NATIVE %lld return-%s %d %d %ld %lu\n", time, phase,
            index, readable, offset, (unsigned long)mark.length);
}

static void observe(NSApplication *app, SEL sel, NSEvent *event) {
    if (event.type != NSEventTypeKeyDown || event.keyCode != 36) {
        original(app, sel, event);
        return;
    }
    int index = ++sequence;
    inspect(app.keyWindow, index, "before", stamp());
    original(app, sel, event);
    inspect(app.keyWindow, index, "after", stamp());
}

__attribute__((constructor)) static void install(void) {
    if (!getenv("MF_SYNTHETIC_RETURN")) return;
    unsetenv("DYLD_INSERT_LIBRARIES");
    unsetenv("MF_SYNTHETIC_RETURN");
    @autoreleasepool {
        Method method = class_getInstanceMethod([NSApplication class], @selector(sendEvent:));
        if (!method) _exit(90);
        original = (Dispatch)method_setImplementation(method, (IMP)observe);
    }
}
