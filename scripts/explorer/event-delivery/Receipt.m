// Timing probe only for the two disposable Moonframe fixture executables in the VM.
// Keep the original dispatch intact and defer output until the up event has returned.
#import <AppKit/AppKit.h>
#import <QuartzCore/QuartzCore.h>
#import <objc/runtime.h>
#include <sys/time.h>
#include <unistd.h>

typedef void (*Send)(id, SEL, NSEvent *);
typedef struct {
    long long in, wall, bracket, out;
    NSInteger number;
} Sample;

static Send appSend, windowSend;
static Sample records[2][2];
static int seen[2][2];

static long long now(void) { return (long long)(CACurrentMediaTime() * 1000000); }

static void observe(id target, SEL selector, NSEvent *event, Send original, int layer) {
    NSEventType type = event.type;
    if (type != NSEventTypeLeftMouseDown && type != NSEventTypeLeftMouseUp) {
        original(target, selector, event);
        return;
    }
    int up = type == NSEventTypeLeftMouseUp;
    Sample *p = &records[layer][up];
    p->in = now();
    struct timeval tv;
    gettimeofday(&tv, NULL);
    p->bracket = now();
    p->wall = tv.tv_sec * 1000000LL + tv.tv_usec;
    p->number = event.eventNumber;
    seen[layer][up]++;
    original(target, selector, event);
    p->out = now();
    if (!layer && up) {
        for (int l = 0; l < 2; ++l) {
            for (int u = 0; u < 2; ++u) {
                Sample s = records[l][u];
                fprintf(stderr, "mf_receipt %d %d %d %d %ld %lld %lld %lld %lld\n",
                        getpid(), l, u, seen[l][u], (long)s.number,
                        s.in, s.wall, s.bracket, s.out);
            }
        }
    }
}

static void appEvent(id app, SEL sel, NSEvent *e) { observe(app, sel, e, appSend, 0); }
static void windowEvent(id win, SEL sel, NSEvent *e) { observe(win, sel, e, windowSend, 1); }

__attribute__((constructor)) static void instrumentFixture(void) {
    if (!getenv("MF_FIXTURE_RECEIPT")) return;
    unsetenv("DYLD_INSERT_LIBRARIES");
    unsetenv("MF_FIXTURE_RECEIPT");
    @autoreleasepool {
        SEL sel = @selector(sendEvent:);
        Method app = class_getInstanceMethod([NSApplication class], sel);
        Method window = class_getInstanceMethod([NSWindow class], sel);
        if (!app || !window) _exit(90);
        appSend = (Send)method_setImplementation(app, (IMP)appEvent);
        windowSend = (Send)method_setImplementation(window, (IMP)windowEvent);
    }
}
