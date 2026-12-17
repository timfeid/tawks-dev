#import <Cocoa/Cocoa.h>
#import <Carbon/Carbon.h>
#include <stddef.h>
#include <stdint.h>

extern void forma_macos_on_deep_link(const char *url);

@interface FormaUrlEventHandler : NSObject
- (void)handleGetURLEvent:(NSAppleEventDescriptor *)event
           withReplyEvent:(NSAppleEventDescriptor *)replyEvent;
@end

@implementation FormaUrlEventHandler
- (void)handleGetURLEvent:(NSAppleEventDescriptor *)event
           withReplyEvent:(NSAppleEventDescriptor *)replyEvent {
    (void)replyEvent;
    NSString *urlStr = [[event paramDescriptorForKeyword:keyDirectObject] stringValue];
    if (urlStr != nil && [urlStr length] > 0) {
        const char *utf8 = [urlStr UTF8String];
        if (utf8 != NULL) {
            forma_macos_on_deep_link(utf8);
        }
    }
    [NSApp activateIgnoringOtherApps:YES];
}
@end

static FormaUrlEventHandler *g_url_handler = nil;

void forma_macos_install_url_handler(void) {
    dispatch_block_t install = ^{
        if (g_url_handler == nil) {
            g_url_handler = [[FormaUrlEventHandler alloc] init];
        }
        [[NSAppleEventManager sharedAppleEventManager]
            setEventHandler:g_url_handler
                andSelector:@selector(handleGetURLEvent:withReplyEvent:)
              forEventClass:kInternetEventClass
                 andEventID:kAEGetURL];
    };
    if ([NSThread isMainThread]) {
        install();
    } else {
        dispatch_async(dispatch_get_main_queue(), install);
    }
}

void forma_macos_set_app_icon(const uint8_t *png_bytes, size_t len) {
    if (png_bytes == NULL || len == 0) {
        return;
    }
    NSData *data = [NSData dataWithBytes:png_bytes length:len];
    dispatch_block_t apply = ^{
        NSImage *img = [[NSImage alloc] initWithData:data];
        if (img != nil) {
            [NSApp setApplicationIconImage:img];
        }
    };
    if ([NSThread isMainThread]) {
        apply();
    } else {
        dispatch_async(dispatch_get_main_queue(), apply);
    }
}
