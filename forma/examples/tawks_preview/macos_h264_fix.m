// macOS Apple VideoToolbox H.264 decoder bridge for LiveKit `webrtc-sys`.
//
// `webrtc-sys`'s `VideoDecoderFactory` advertises software H.264 SDP profiles
// (including `packetization-mode=0` and `42001f`/`4d001f`/`f4001f`), while Apple's
// `RTCDefaultVideoDecoderFactory` only advertises `packetization-mode=1` (`640c1f`/`42e01f`).
// When LiveKit SFU sends H.264 on `packetization-mode=0` (e.g. `tawks-tv`), `IsSameCodec`
// misses `RTCDefaultVideoDecoderFactory` and falls through to `webrtc::H264Decoder::Create()`,
// which fails with "FFmpeg H.264 decoder not found" because FFmpeg is not compiled into
// macOS `libwebrtc.a`.
//
// Apple's `RTCVideoDecoderH264` (VideoToolbox) decodes all H.264 profiles and both
// packetization modes in hardware. This tiny Objective-C runtime hook extends
// `RTCDefaultVideoDecoderFactory` so every H.264 SDP format routes straight to VideoToolbox.

#import <Foundation/Foundation.h>
#import <objc/message.h>
#import <objc/runtime.h>

static IMP g_orig_supported_codecs = NULL;
static IMP g_orig_create_decoder = NULL;

static id forma_make_codec_info(Class cls, NSString *name, NSDictionary *params) {
    id obj = ((id (*)(id, SEL))objc_msgSend)((id)cls, sel_registerName("alloc"));
    return ((id (*)(id, SEL, id, id))objc_msgSend)(
        obj,
        sel_registerName("initWithName:parameters:"),
        name,
        params
    );
}

static NSArray *forma_supported_codecs(id self, SEL _cmd) {
    NSArray *orig = g_orig_supported_codecs
        ? ((NSArray *(*)(id, SEL))g_orig_supported_codecs)(self, _cmd)
        : @[];
    NSMutableArray *out = [NSMutableArray arrayWithArray:orig ?: @[]];
    Class infoCls = NSClassFromString(@"RTCVideoCodecInfo");
    if (!infoCls) {
        return out;
    }

    NSArray<NSString *> *profiles = @[
        @"640c1f", @"42e01f", @"42001f", @"4d001f", @"f4001f"
    ];
    NSArray<NSString *> *modes = @[ @"1", @"0" ];

    for (NSString *profile in profiles) {
        for (NSString *mode in modes) {
            NSDictionary *params = @{
                @"profile-level-id" : profile,
                @"level-asymmetry-allowed" : @"1",
                @"packetization-mode" : mode,
            };
            id info = forma_make_codec_info(infoCls, @"H264", params);
            if (info && ![out containsObject:info]) {
                [out addObject:info];
            }
        }
    }
    return out;
}

static id forma_create_decoder(id self, SEL _cmd, id info) {
    id dec = g_orig_create_decoder
        ? ((id (*)(id, SEL, id))g_orig_create_decoder)(self, _cmd, info)
        : nil;
    if (dec) {
        return dec;
    }
    if (info && [info respondsToSelector:sel_registerName("name")]) {
        NSString *name = ((NSString *(*)(id, SEL))objc_msgSend)(info, sel_registerName("name"));
        if ([name isEqualToString:@"H264"]) {
            Class h264Cls = NSClassFromString(@"RTCVideoDecoderH264");
            if (h264Cls) {
                id obj = ((id (*)(id, SEL))objc_msgSend)((id)h264Cls, sel_registerName("alloc"));
                return ((id (*)(id, SEL))objc_msgSend)(obj, sel_registerName("init"));
            }
        }
    }
    return nil;
}

void forma_install_macos_h264_decoder_fix(void) {
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        Class factoryCls = NSClassFromString(@"RTCDefaultVideoDecoderFactory");
        if (!factoryCls) {
            return;
        }
        Method mSupported = class_getInstanceMethod(factoryCls, sel_registerName("supportedCodecs"));
        if (mSupported) {
            g_orig_supported_codecs = method_setImplementation(mSupported, (IMP)forma_supported_codecs);
        }
        Method mCreate = class_getInstanceMethod(factoryCls, sel_registerName("createDecoder:"));
        if (mCreate) {
            g_orig_create_decoder = method_setImplementation(mCreate, (IMP)forma_create_decoder);
        }
    });
}
