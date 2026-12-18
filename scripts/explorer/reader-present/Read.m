// Blit twelve single-pixel columns from the fixture's own render target.
// Sample three BGRA points at each location. No display API or image leaves the process.
static const NSUInteger pitch = 256;
static const NSUInteger depth = 256;

static id<MTLBuffer> copyCode(Buffer command, id<MTLTexture> texture) {
    if (!texture || texture.framebufferOnly || texture.width < 48 ||
        texture.height < depth || texture.pixelFormat != MTLPixelFormatBGRA8Unorm) _exit(80);
    id<MTLBuffer> data = [texture.device newBufferWithLength:pitch*depth*12
                                                    options:MTLResourceStorageModeShared];
    id<MTLBlitCommandEncoder> blit = [command blitCommandEncoder];
    if (!data || !blit) _exit(81);
    for (NSUInteger i=0; i<12; ++i) {
        NSUInteger x = (2*i+1)*texture.width/24;
        [blit copyFromTexture:texture sourceSlice:0 sourceLevel:0
                 sourceOrigin:MTLOriginMake(x,0,0) sourceSize:MTLSizeMake(1,depth,1)
                     toBuffer:data destinationOffset:pitch*depth*i
       destinationBytesPerRow:pitch destinationBytesPerImage:pitch*depth];
    }
    [blit endEncoding];
    return data;
}

static int color(const uint8_t *pixel) {
    int code = 0;
    for (int channel=0; channel<3; ++channel) {
        if (pixel[channel] > 175) code |= 1 << channel;
        else if (pixel[channel] > 110) return -1;
    }
    return code;
}

static void inspectCode(unsigned seq, id<MTLBuffer> data, Stamp tick) {
    const uint8_t *bytes = data.contents;
    Stamp found = 0;
    unsigned first = 0, hits = 0;
    for (unsigned y=8; y<depth-8; y+=4) {
        Stamp word = 0;
        for (unsigned i=0; i<12; ++i) {
            const uint8_t *p = bytes + pitch*(depth*i+y);
            int c = color(p);
            if (c < 0 || color(p-8*pitch) != c || color(p+8*pitch) != c) break;
            word = (word << 3) | c;
            if (i == 11 && (word >> 33) == 1 && (word & 7) == 4) {
                if (found && found != word) _exit(82);
                if (!hits) first = y;
                found = word;
                ++hits;
            }
        }
    }
    event("code",seq,tick,found,first*256+hits);
}
