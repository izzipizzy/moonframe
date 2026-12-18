// Linked only into these two test binaries. The guest sends three V keys
// after testing ordinary text entry. Drive the actual key window responder.
#import <AppKit/AppKit.h>
#include <sys/sysctl.h>

__attribute__((constructor)) static void install(void) {
    char model[128] = {};
    size_t size = sizeof(model);
    if (!getenv("RELAY_GUEST_TEST") ||
        sysctlbyname("hw.model", model, &size, NULL, 0) ||
        strncmp(model, "VirtualMac", 10)) return;

    dispatch_async(dispatch_get_main_queue(), ^{
        __block int step = 0;
        [NSEvent addLocalMonitorForEventsMatchingMask:NSEventMaskKeyDown handler:^NSEvent *(NSEvent *event) {
            if (event.keyCode != 9 || step >= 3 || event.isARepeat) return event;
            NSWindow *window = NSApp.keyWindow;
            id client = window.firstResponder;
            if (!window.isKeyWindow || !NSApp.isActive ||
                ![client respondsToSelector:@selector(setMarkedText:selectedRange:replacementRange:)] ||
                ![client respondsToSelector:@selector(markedRange)] ||
                ![client respondsToSelector:@selector(unmarkText)] ||
                ![client respondsToSelector:@selector(selectedRange)] ||
                ![client respondsToSelector:@selector(insertText:replacementRange:)]) {
                fprintf(stderr, "RELAY_MARK missing-client\n");
                return nil;
            }
            step++;
            NSRange current = NSMakeRange(NSNotFound, 0);
            if (step < 3) {
                NSString *text = step == 1 ? @"か" : @"かな";
                [client setMarkedText:text selectedRange:NSMakeRange(text.length, 0) replacementRange:current];
            } else {
                [client insertText:@"仮名" replacementRange:current];
            }
            // A direct call bypasses the end of interpretKeyEvents. Test
            // its effect separately by explicitly ending composition.
            if (step == 3 && getenv("RELAY_FINISH_MARK")) [client unmarkText];
            NSRange mark = [client markedRange];
            NSRange sel = [client selectedRange];
            fprintf(stderr, "RELAY_MARK %d %ld %lu %ld %lu\n", step,
                    mark.location == NSNotFound ? -1L : (long)mark.location, (unsigned long)mark.length,
                    sel.location == NSNotFound ? -1L : (long)sel.location, (unsigned long)sel.length);
            return nil;
        }];
    });
}
