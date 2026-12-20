// No NSApplication, NSWindow, desktop image or input. This layer stays detached.
#import <Foundation/Foundation.h>
#import <QuartzCore/QuartzCore.h>
#import <Metal/Metal.h>
#include <math.h>
#include <dlfcn.h>

@interface Offscreen : NSObject <CAMetalDisplayLinkDelegate>
@property(strong) id<MTLCommandQueue> queue;
@property(strong) CAMetalLayer *layer;
@property int frames;
@property BOOL direct;
@end

@implementation Offscreen
- (void)draw:(id<CAMetalDrawable>)d {
    if (!d || d.layer != self.layer || self.layer.superlayer || self.layer.delegate) exit(71);
    self.frames++;
    MTLRenderPassDescriptor *pass = [MTLRenderPassDescriptor renderPassDescriptor];
    pass.colorAttachments[0].texture = d.texture;
    pass.colorAttachments[0].loadAction = MTLLoadActionClear;
    pass.colorAttachments[0].storeAction = MTLStoreActionStore;
    pass.colorAttachments[0].clearColor = MTLClearColorMake(0, self.frames % 2, 0, 1);
    id<MTLCommandBuffer> cb = [self.queue commandBuffer];
    id<MTLRenderCommandEncoder> enc = [cb renderCommandEncoderWithDescriptor:pass];
    if (!enc) exit(72);
    [enc endEncoding];
    if (!self.direct) [cb presentDrawable:d];
    [cb commit];
    if (self.direct) [d present];
    [CATransaction flush];
}
- (void)metalDisplayLink:(CAMetalDisplayLink *)link needsUpdate:(CAMetalDisplayLinkUpdate *)update {
    id<CAMetalDrawable> d = update.drawable;
    void (*observe)(id<CAMetalDrawable>) = dlsym(RTLD_DEFAULT, "registerHardwareDrawable");
    if (!observe) exit(73);
    observe(d);
    fprintf(stderr, "hardware target 0 %lu %lld %lld\n", (unsigned long)d.drawableID,
            llround(update.targetTimestamp*1e9), llround(update.targetPresentationTimestamp*1e9));
    [self draw:d];
    if (self.frames >= 24) link.paused = YES;
}
@end

static void pump(double seconds) {
    NSDate *end = [NSDate dateWithTimeIntervalSinceNow:seconds];
    while (end.timeIntervalSinceNow > 0) @autoreleasepool {
        [[NSRunLoop mainRunLoop] runMode:NSDefaultRunLoopMode beforeDate:end];
    }
}

int main(int argc, char **argv) {
    @autoreleasepool {
        if (argc != 2) return 64;
        Offscreen *client = [Offscreen new];
        client.layer = [CAMetalLayer layer];
        client.layer.device = MTLCreateSystemDefaultDevice();
        client.layer.frame = CGRectMake(0,0,64,64);
        client.layer.drawableSize = CGSizeMake(64,64);
        client.layer.pixelFormat = MTLPixelFormatBGRA8Unorm;
        client.queue = [client.layer.device newCommandQueue];
        if (!client.queue) return 70;
        pump(.1);
        client.direct = !strcmp(argv[1], "direct");
        if (client.direct || !strcmp(argv[1], "manual")) {
            for (int i=0; i<24; ++i) @autoreleasepool {
                [client draw:[client.layer nextDrawable]];
                pump(.02);
            }
        } else if (!strcmp(argv[1], "link")) {
            CAMetalDisplayLink *link = [[CAMetalDisplayLink alloc] initWithMetalLayer:client.layer];
            link.delegate = client;
            [link addToRunLoop:NSRunLoop.mainRunLoop forMode:NSDefaultRunLoopMode];
            pump(.65);
            [link invalidate];
        } else return 64;
        pump(.35);
        fprintf(stderr, "hardware detached 0 %d %d %d\n", client.frames,
                client.layer.superlayer != nil, client.layer.delegate != nil);
    }
    return 0;
}
