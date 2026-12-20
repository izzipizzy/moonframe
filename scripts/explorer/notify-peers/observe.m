#import <AppKit/AppKit.h>

static void (*original)(NSWindow *, SEL, NSEvent *);
static void receipt(NSWindow *window, SEL sel, NSEvent *event) {
    if (event.type == NSEventTypeLeftMouseDown || event.type == NSEventTypeLeftMouseUp) {
        long long tag = CGEventGetIntegerValueField(event.CGEvent, kCGEventSourceUserData);
        if (tag >= 101 && tag <= 140) {
            logTime(event.type == NSEventTypeLeftMouseDown ? "down" : "up", (int)tag, clockTicks(),
                    window.windowNumber, window.isKeyWindow);
        }
    }
    original(window, sel, event);
}

static id<MTLBuffer> readPixel(Buffer cb, Texture tex, int n) {
    logTime("size", n, clockTicks(), tex.width, tex.height);
    if (tex.pixelFormat != MTLPixelFormatBGRA8Unorm || tex.framebufferOnly) return nil;
    id<MTLBuffer> bytes = [tex.device newBufferWithLength:256 options:MTLResourceStorageModeShared];
    id<MTLBlitCommandEncoder> blit = [cb blitCommandEncoder];
    [blit copyFromTexture:tex sourceSlice:0 sourceLevel:0
             sourceOrigin:MTLOriginMake(tex.width*3/8, tex.height/2, 0)
               sourceSize:MTLSizeMake(1,1,1) toBuffer:bytes destinationOffset:0
    destinationBytesPerRow:256 destinationBytesPerImage:256];
    [blit endEncoding];
    return bytes;
}
