// Real private Metal submissions, no application or window.
#import <Foundation/Foundation.h>
#import <QuartzCore/QuartzCore.h>
#import <Metal/Metal.h>

static void pump(double seconds) {
    NSDate *end = [NSDate dateWithTimeIntervalSinceNow:seconds];
    while (end.timeIntervalSinceNow > 0) @autoreleasepool {
        [[NSRunLoop mainRunLoop] runMode:NSDefaultRunLoopMode beforeDate:end];
    }
}

static BOOL draw(id<MTLCommandQueue> queue, id<CAMetalDrawable> d, int n, BOOL direct) {
    MTLRenderPassDescriptor *pass = [MTLRenderPassDescriptor renderPassDescriptor];
    pass.colorAttachments[0].texture = d.texture;
    pass.colorAttachments[0].loadAction = MTLLoadActionClear;
    pass.colorAttachments[0].storeAction = MTLStoreActionStore;
    pass.colorAttachments[0].clearColor = MTLClearColorMake(0, 0, 0, 1);
    id<MTLCommandBuffer> cb = [queue commandBuffer];
    id<MTLRenderCommandEncoder> enc = [cb renderCommandEncoderWithDescriptor:pass];
    if (!enc) return NO;
    [enc endEncoding];
    NSUInteger width = 768, height = 64, pitch = width*4;
    id<MTLBuffer> data = [queue.device newBufferWithLength:pitch*height options:MTLResourceStorageModeShared];
    if (!data) return NO;
    uint32_t *p = data.contents;
    for (int x=0; x<12; ++x) {
        BOOL on = ((n >> ((x+4)%5)) & 1) != (x > 5);
        uint32_t color = x == 0 ? 0xff0000ff : x == 11 ? 0xffff0000 : on ? 0xff00ff00 : 0xffff00ff;
        for (int j=0; j<64; ++j) p[64*x+j] = color;
    }
    for (NSUInteger y=1; y<height; ++y) memcpy(p+y*width,p,pitch);
    id<MTLBlitCommandEncoder> blit = [cb blitCommandEncoder];
    if (!blit) return NO;
    [blit copyFromBuffer:data sourceOffset:0 sourceBytesPerRow:pitch sourceBytesPerImage:pitch*height
              sourceSize:MTLSizeMake(width,height,1) toTexture:d.texture destinationSlice:0 destinationLevel:0
       destinationOrigin:MTLOriginMake(0,32,0)];
    [blit endEncoding];
    if (!direct) [cb presentDrawable:d];
    [cb commit];
    if (direct) [d present];
    return YES;
}

int main(void) {
    @autoreleasepool {
        CAMetalLayer *layer = [CAMetalLayer layer];
        layer.device = MTLCreateSystemDefaultDevice();
        layer.frame = CGRectMake(0,0,768,256);
        layer.drawableSize = CGSizeMake(768,256);
        layer.pixelFormat = MTLPixelFormatBGRA8Unorm;
        id<MTLCommandQueue> queue = [layer.device newCommandQueue];
        if (!queue) return 70;
        for (int i=0; i<24; ++i) @autoreleasepool {
            id<CAMetalDrawable> d = [layer nextDrawable];
            if (!d || layer.superlayer || layer.delegate || !draw(queue,d,i%12,i<12)) return 71;
            [CATransaction flush];
            pump(.024);
        }
        pump(.3);
    }
    return 0;
}
