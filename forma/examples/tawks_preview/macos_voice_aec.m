#import <AVFoundation/AVFoundation.h>
#import <AudioToolbox/AudioToolbox.h>
#import <CoreAudio/CoreAudio.h>
#import <Foundation/Foundation.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef void (*FormaVoicePcmCallback)(const float *samples, size_t count, void *user_data);

typedef struct {
    AudioUnit unit;
    FormaVoicePcmCallback callback;
    void *user_data;
    float *render_buf;
    UInt32 render_buf_frames;
    bool logged_render_err;
} FormaVoiceAecCtx;

/// Returns:
///   1 = authorized
///   0 = user denied during prompt (or timed out)
///  -1 = already denied/restricted in System Settings -> Privacy & Security -> Microphone
int forma_macos_request_mic_permission(void) {
    AVAuthorizationStatus st = [AVCaptureDevice authorizationStatusForMediaType:AVMediaTypeAudio];
    if (st == AVAuthorizationStatusAuthorized) {
        return 1;
    }
    if (st == AVAuthorizationStatusNotDetermined) {
        dispatch_semaphore_t sem = dispatch_semaphore_create(0);
        __block BOOL granted_out = NO;
        [AVCaptureDevice requestAccessForMediaType:AVMediaTypeAudio completionHandler:^(BOOL granted) {
            granted_out = granted;
            dispatch_semaphore_signal(sem);
        }];
        dispatch_time_t timeout = dispatch_time(DISPATCH_TIME_NOW, (int64_t)(60 * NSEC_PER_SEC));
        long waited = dispatch_semaphore_wait(sem, timeout);
        if (waited != 0) {
            return 0;
        }
        return granted_out ? 1 : 0;
    }
    return -1;
}

/// Returns true if `wanted_utf8` is NULL, empty, "Default", or matches the current macOS system
/// default input device name.
///
/// NOTE: On macOS, `VoiceProcessingIO` manages an internal full-duplex aggregate device linking the
/// system default input and output. Setting `kAudioOutputUnitProperty_CurrentDevice` directly to an
/// input-only `AudioDeviceID` (such as `"MacBook Pro Microphone"`) breaks its Bus 0/aggregate routing
/// and yields pure silence (`0.0`). So we ONLY use `VoiceProcessingIO` without overriding
/// `CurrentDevice` when the requested device is the default input; for an explicitly selected
/// non-default mic, we return NULL so the caller cleanly falls back to `cpal` + WebRTC AEC3.
static bool is_default_or_matching_default_input(const char *wanted_utf8) {
    if (wanted_utf8 == NULL || wanted_utf8[0] == '\0' || strcasecmp(wanted_utf8, "default") == 0) {
        return true;
    }
    NSString *wanted = [NSString stringWithUTF8String:wanted_utf8];
    if (wanted == nil) {
        return true;
    }

    AudioDeviceID default_in = kAudioObjectUnknown;
    UInt32 data_size = sizeof(default_in);
    AudioObjectPropertyAddress def_prop = {
        kAudioHardwarePropertyDefaultInputDevice,
        kAudioObjectPropertyScopeGlobal,
        kAudioObjectPropertyElementMain
    };
    if (AudioObjectGetPropertyData(kAudioObjectSystemObject, &def_prop, 0, NULL, &data_size, &default_in) != noErr
        || default_in == kAudioObjectUnknown) {
        return false;
    }

    AudioObjectPropertyAddress name_prop = {
        kAudioDevicePropertyDeviceNameCFString,
        kAudioObjectPropertyScopeGlobal,
        kAudioObjectPropertyElementMain
    };
    CFStringRef cf_name = NULL;
    UInt32 name_size = sizeof(cf_name);
    if (AudioObjectGetPropertyData(default_in, &name_prop, 0, NULL, &name_size, &cf_name) != noErr || cf_name == NULL) {
        return false;
    }
    NSString *default_name = (__bridge_transfer NSString *)cf_name;
    return [default_name isEqualToString:wanted];
}

static OSStatus voice_aec_input_cb(
    void *inRefCon,
    AudioUnitRenderActionFlags *ioActionFlags,
    const AudioTimeStamp *inTimeStamp,
    UInt32 inBusNumber,
    UInt32 inNumberFrames,
    AudioBufferList *ioData
) {
    (void)inBusNumber;
    (void)ioData;
    FormaVoiceAecCtx *ctx = (FormaVoiceAecCtx *)inRefCon;
    if (ctx == NULL || ctx->unit == NULL || inNumberFrames == 0) {
        return noErr;
    }
    if (inNumberFrames > ctx->render_buf_frames) {
        // Clamp to pre-allocated capacity so we never malloc on the CoreAudio RT thread.
        inNumberFrames = ctx->render_buf_frames;
    }
    AudioBufferList abl;
    abl.mNumberBuffers = 1;
    abl.mBuffers[0].mNumberChannels = 1;
    abl.mBuffers[0].mDataByteSize = inNumberFrames * sizeof(float);
    abl.mBuffers[0].mData = ctx->render_buf;

    OSStatus st = AudioUnitRender(
        ctx->unit,
        ioActionFlags,
        inTimeStamp,
        1, // Bus 1 = microphone input
        inNumberFrames,
        &abl
    );
    if (st == noErr && ctx->callback != NULL) {
        ctx->callback(ctx->render_buf, (size_t)inNumberFrames, ctx->user_data);
    } else if (st != noErr && !ctx->logged_render_err) {
        ctx->logged_render_err = true;
        fprintf(stderr, "[macos_voice_aec] AudioUnitRender failed: %d\n", (int)st);
    }
    return st;
}

static OSStatus voice_aec_silent_output_cb(
    void *inRefCon,
    AudioUnitRenderActionFlags *ioActionFlags,
    const AudioTimeStamp *inTimeStamp,
    UInt32 inBusNumber,
    UInt32 inNumberFrames,
    AudioBufferList *ioData
) {
    (void)inRefCon;
    (void)inTimeStamp;
    (void)inBusNumber;
    (void)inNumberFrames;
    *ioActionFlags |= kAudioUnitRenderAction_OutputIsSilence;
    if (ioData != NULL) {
        for (UInt32 i = 0; i < ioData->mNumberBuffers; i++) {
            if (ioData->mBuffers[i].mData != NULL && ioData->mBuffers[i].mDataByteSize > 0) {
                memset(ioData->mBuffers[i].mData, 0, ioData->mBuffers[i].mDataByteSize);
            }
        }
    }
    return noErr;
}

void *forma_macos_voice_aec_start(
    const char *device_name_utf8,
    FormaVoicePcmCallback callback,
    void *user_data
) {
    if (callback == NULL) {
        return NULL;
    }

    // Only use macOS VoiceProcessingIO when targeting the system default input device
    // (either "Default" or its explicit name like "MacBook Pro Microphone"). Never set
    // kAudioOutputUnitProperty_CurrentDevice on VoiceProcessingIO, as binding an input-only
    // AudioDeviceID breaks its internal aggregate routing and yields pure silence.
    if (!is_default_or_matching_default_input(device_name_utf8)) {
        fprintf(
            stderr,
            "[macos_voice_aec] device '%s' is not the system default input; deferring to cpal + WebRTC AEC3\n",
            device_name_utf8 ? device_name_utf8 : "(null)"
        );
        return NULL;
    }

    AudioComponentDescription desc;
    memset(&desc, 0, sizeof(desc));
    desc.componentType = kAudioUnitType_Output;
    desc.componentSubType = kAudioUnitSubType_VoiceProcessingIO;
    desc.componentManufacturer = kAudioUnitManufacturer_Apple;

    AudioComponent comp = AudioComponentFindNext(NULL, &desc);
    if (comp == NULL) {
        fprintf(stderr, "[macos_voice_aec] VoiceProcessingIO component not found\n");
        return NULL;
    }

    AudioUnit unit = NULL;
    OSStatus st = AudioComponentInstanceNew(comp, &unit);
    if (st != noErr || unit == NULL) {
        fprintf(stderr, "[macos_voice_aec] AudioComponentInstanceNew failed: %d\n", (int)st);
        return NULL;
    }

    // macOS VoiceProcessingIO requires both input (Bus 1) and output (Bus 0) enabled so its internal
    // CoreAudio aggregate device can lock onto the speaker bus for system-wide hardware AEC.
    // We feed pure silence on Bus 0 so `sounds.rs` remains the sole stereo audio output stream.
    UInt32 enable = 1;
    st = AudioUnitSetProperty(unit, kAudioOutputUnitProperty_EnableIO, kAudioUnitScope_Input, 1, &enable, sizeof(enable));
    if (st != noErr) {
        fprintf(stderr, "[macos_voice_aec] EnableIO(Input,1) failed: %d\n", (int)st);
        AudioComponentInstanceDispose(unit);
        return NULL;
    }
    st = AudioUnitSetProperty(unit, kAudioOutputUnitProperty_EnableIO, kAudioUnitScope_Output, 0, &enable, sizeof(enable));
    if (st != noErr) {
        fprintf(stderr, "[macos_voice_aec] EnableIO(Output,0) failed: %d\n", (int)st);
        AudioComponentInstanceDispose(unit);
        return NULL;
    }

    // Enable hardware system-wide Echo Cancellation, disable Apple AGC so Tawks AGC setting controls gain.
    // NOTE: `kAUVoiceIOProperty_MuteOutput` mutes the *microphone uplink* (Bus 1 output), NOT speakers — keep it 0!
    UInt32 bypass = 0;
    AudioUnitSetProperty(unit, kAUVoiceIOProperty_BypassVoiceProcessing, kAudioUnitScope_Global, 0, &bypass, sizeof(bypass));
    UInt32 enable_agc = 0;
    AudioUnitSetProperty(unit, kAUVoiceIOProperty_VoiceProcessingEnableAGC, kAudioUnitScope_Global, 0, &enable_agc, sizeof(enable_agc));
    UInt32 mute_uplink = 0;
    AudioUnitSetProperty(unit, kAUVoiceIOProperty_MuteOutput, kAudioUnitScope_Global, 0, &mute_uplink, sizeof(mute_uplink));

#if defined(__MAC_14_0)
    if (@available(macOS 14.0, *)) {
        // Minimize system-wide ducking so music/videos/lobby TV keep their volume while AEC stays active.
        AUVoiceIOOtherAudioDuckingConfiguration duck_cfg;
        duck_cfg.mEnableAdvancedDucking = false;
        duck_cfg.mDuckingLevel = kAUVoiceIOOtherAudioDuckingLevelMin;
        AudioUnitSetProperty(
            unit,
            kAUVoiceIOProperty_OtherAudioDuckingConfiguration,
            kAudioUnitScope_Global,
            0,
            &duck_cfg,
            sizeof(duck_cfg)
        );
    }
#endif

    // Request 48 kHz mono Float32 on both Bus 1 capture output and Bus 0 silent render input
    AudioStreamBasicDescription fmt;
    memset(&fmt, 0, sizeof(fmt));
    fmt.mSampleRate = 48000.0;
    fmt.mFormatID = kAudioFormatLinearPCM;
    fmt.mFormatFlags = kAudioFormatFlagIsFloat | kAudioFormatFlagIsPacked;
    fmt.mBytesPerPacket = sizeof(float);
    fmt.mFramesPerPacket = 1;
    fmt.mBytesPerFrame = sizeof(float);
    fmt.mChannelsPerFrame = 1;
    fmt.mBitsPerChannel = 32;

    if (AudioUnitSetProperty(unit, kAudioUnitProperty_StreamFormat, kAudioUnitScope_Output, 1, &fmt, sizeof(fmt)) != noErr) {
        AudioComponentInstanceDispose(unit);
        return NULL;
    }
    if (AudioUnitSetProperty(unit, kAudioUnitProperty_StreamFormat, kAudioUnitScope_Input, 0, &fmt, sizeof(fmt)) != noErr) {
        AudioComponentInstanceDispose(unit);
        return NULL;
    }

    AURenderCallbackStruct out_cb_struct;
    out_cb_struct.inputProc = voice_aec_silent_output_cb;
    out_cb_struct.inputProcRefCon = NULL;
    if (AudioUnitSetProperty(unit, kAudioUnitProperty_SetRenderCallback, kAudioUnitScope_Input, 0, &out_cb_struct, sizeof(out_cb_struct)) != noErr) {
        AudioComponentInstanceDispose(unit);
        return NULL;
    }

    FormaVoiceAecCtx *ctx = (FormaVoiceAecCtx *)calloc(1, sizeof(FormaVoiceAecCtx));
    if (ctx == NULL) {
        AudioComponentInstanceDispose(unit);
        return NULL;
    }
    ctx->unit = unit;
    ctx->callback = callback;
    ctx->user_data = user_data;
    ctx->render_buf_frames = 8192;
    ctx->render_buf = (float *)calloc(ctx->render_buf_frames, sizeof(float));
    if (ctx->render_buf == NULL) {
        free(ctx);
        AudioComponentInstanceDispose(unit);
        return NULL;
    }

    AURenderCallbackStruct cb_struct;
    cb_struct.inputProc = voice_aec_input_cb;
    cb_struct.inputProcRefCon = ctx;
    if (AudioUnitSetProperty(unit, kAudioOutputUnitProperty_SetInputCallback, kAudioUnitScope_Global, 0, &cb_struct, sizeof(cb_struct)) != noErr) {
        free(ctx->render_buf);
        free(ctx);
        AudioComponentInstanceDispose(unit);
        return NULL;
    }

    st = AudioUnitInitialize(unit);
    if (st != noErr) {
        fprintf(stderr, "[macos_voice_aec] AudioUnitInitialize failed: %d\n", (int)st);
        free(ctx->render_buf);
        free(ctx);
        AudioComponentInstanceDispose(unit);
        return NULL;
    }

    st = AudioOutputUnitStart(unit);
    if (st != noErr) {
        fprintf(stderr, "[macos_voice_aec] AudioOutputUnitStart failed: %d\n", (int)st);
        AudioUnitUninitialize(unit);
        free(ctx->render_buf);
        free(ctx);
        AudioComponentInstanceDispose(unit);
        return NULL;
    }

    return (void *)ctx;
}

void forma_macos_voice_aec_stop(void *handle) {
    if (handle == NULL) {
        return;
    }
    FormaVoiceAecCtx *ctx = (FormaVoiceAecCtx *)handle;
    if (ctx->unit != NULL) {
        AudioOutputUnitStop(ctx->unit);
        AudioUnitUninitialize(ctx->unit);
        AudioComponentInstanceDispose(ctx->unit);
        ctx->unit = NULL;
    }
    free(ctx->render_buf);
    ctx->render_buf = NULL;
    free(ctx);
}
