#import <Cocoa/Cocoa.h>
#import <ApplicationServices/ApplicationServices.h>
#import <Carbon/Carbon.h>
#include <pthread.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

static const int64_t SP_SYNTHETIC_TAG = 0x53504F50LL; // "SPOP"

typedef int (*SpKeyCallback)(int event_kind, uint16_t keycode, uint64_t flags, const char *utf8_chars);

static SpKeyCallback g_callback = NULL;
static CFMachPortRef g_event_tap = NULL;
static pid_t g_last_external_pid = 0;

void sp_macos_free_str(char *p) {
    if (p != NULL) {
        free(p);
    }
}

static char *copy_nsstring(NSString *s) {
    if (!s) return strdup("");
    const char *utf8 = [s UTF8String];
    return strdup(utf8 ? utf8 : "");
}

int sp_macos_check_accessibility(int prompt) {
    @autoreleasepool {
        NSDictionary *opts = @{ (__bridge id)kAXTrustedCheckOptionPrompt: @(prompt != 0) };
        Boolean trusted = AXIsProcessTrustedWithOptions((__bridge CFDictionaryRef)opts);
        return trusted ? 1 : 0;
    }
}

void sp_macos_remember_frontmost_app(void) {
    @autoreleasepool {
        NSRunningApplication *app = [[NSWorkspace sharedWorkspace] frontmostApplication];
        if (app && app.processIdentifier != getpid()) {
            g_last_external_pid = app.processIdentifier;
        }
    }
}

void sp_macos_activate_last_external_app(void) {
    @autoreleasepool {
        pid_t pid = g_last_external_pid;
        if (pid > 0 && pid != getpid()) {
            NSRunningApplication *app = [NSRunningApplication runningApplicationWithProcessIdentifier:pid];
            if (app && !app.terminated) {
                [app activateWithOptions:NSApplicationActivateIgnoringOtherApps];
                usleep(55000);
            }
        }
    }
}

char *sp_macos_frontmost_app_name(void) {
    @autoreleasepool {
        NSRunningApplication *app = [[NSWorkspace sharedWorkspace] frontmostApplication];
        if (app && app.processIdentifier != getpid() && app.localizedName.length > 0) {
            return copy_nsstring(app.localizedName);
        }
        if (g_last_external_pid > 0) {
            NSRunningApplication *prev = [NSRunningApplication runningApplicationWithProcessIdentifier:g_last_external_pid];
            if (prev && prev.localizedName.length > 0) {
                return copy_nsstring(prev.localizedName);
            }
        }
        return strdup("macOS");
    }
}

void sp_macos_mouse_location(double *out_x, double *out_y) {
    @autoreleasepool {
        NSPoint loc = [NSEvent mouseLocation];
        double primary_h = 900.0;
        NSArray<NSScreen *> *screens = [NSScreen screens];
        if (screens.count > 0) {
            primary_h = screens[0].frame.size.height;
        }
        if (out_x) *out_x = loc.x;
        if (out_y) *out_y = primary_h - loc.y;
    }
}

void sp_macos_configure_floating_panel(void *ns_window_ptr) {
    if (!ns_window_ptr) return;
    @autoreleasepool {
        NSWindow *win = (__bridge NSWindow *)ns_window_ptr;
        [win setLevel:NSFloatingWindowLevel];
        [win setCollectionBehavior:
            NSWindowCollectionBehaviorCanJoinAllSpaces |
            NSWindowCollectionBehaviorFullScreenAuxiliary |
            NSWindowCollectionBehaviorTransient];
        [win setHasShadow:YES];
        [win setOpaque:NO];
        [win setBackgroundColor:[NSColor clearColor]];
    }
}

static void post_key_chord(CGKeyCode code, CGEventFlags flags) {
    CGEventSourceRef src = CGEventSourceCreate(kCGEventSourceStateHIDSystemState);
    CGEventRef down = CGEventCreateKeyboardEvent(src, code, true);
    CGEventRef up = CGEventCreateKeyboardEvent(src, code, false);
    if (down) {
        CGEventSetFlags(down, flags);
        CGEventSetIntegerValueField(down, kCGEventSourceUserData, SP_SYNTHETIC_TAG);
        CGEventPost(kCGHIDEventTap, down);
        CFRelease(down);
    }
    usleep(8000);
    if (up) {
        CGEventSetFlags(up, flags);
        CGEventSetIntegerValueField(up, kCGEventSourceUserData, SP_SYNTHETIC_TAG);
        CGEventPost(kCGHIDEventTap, up);
        CFRelease(up);
    }
    if (src) CFRelease(src);
}

char *sp_macos_copy_selection(void) {
    @autoreleasepool {
        sp_macos_remember_frontmost_app();
        NSPasteboard *pb = [NSPasteboard generalPasteboard];
        NSString *saved = [pb stringForType:NSPasteboardTypeString];
        NSInteger beforeCount = [pb changeCount];

        // Post Cmd+C (virtual keycode 8 = 'c')
        post_key_chord((CGKeyCode)8, kCGEventFlagMaskCommand);

        NSString *copied = nil;
        for (int i = 0; i < 10; i++) {
            usleep(16000);
            if ([pb changeCount] != beforeCount) {
                copied = [pb stringForType:NSPasteboardTypeString];
                break;
            }
        }

        // Restore previous clipboard content gracefully
        if (saved != nil && copied != nil) {
            [pb clearContents];
            [pb setString:saved forType:NSPasteboardTypeString];
        }

        return copy_nsstring(copied ? copied : @"");
    }
}

void sp_macos_paste_text(const char *utf8_text, int backspace_count, int activate_prev) {
    if (!utf8_text) return;
    @autoreleasepool {
        if (activate_prev) {
            sp_macos_activate_last_external_app();
        }
        NSPasteboard *pb = [NSPasteboard generalPasteboard];
        NSString *saved = [pb stringForType:NSPasteboardTypeString];
        NSString *text = [NSString stringWithUTF8String:utf8_text];
        if (!text) return;

        // Erase typed characters if requested (virtual keycode 51 = Delete/Backspace)
        int clamped_bs = backspace_count > 240 ? 240 : backspace_count;
        for (int i = 0; i < clamped_bs; i++) {
            post_key_chord((CGKeyCode)51, 0);
            usleep(3000);
        }

        [pb clearContents];
        [pb setString:text forType:NSPasteboardTypeString];
        usleep(18000);

        // Post Cmd+V (virtual keycode 9 = 'v')
        post_key_chord((CGKeyCode)9, kCGEventFlagMaskCommand);

        // Restore previous clipboard after target app processes paste
        if (saved != nil) {
            usleep(120000);
            [pb clearContents];
            [pb setString:saved forType:NSPasteboardTypeString];
        }
    }
}

void sp_macos_set_clipboard(const char *utf8_text) {
    if (!utf8_text) return;
    @autoreleasepool {
        NSString *text = [NSString stringWithUTF8String:utf8_text];
        if (text) {
            NSPasteboard *pb = [NSPasteboard generalPasteboard];
            [pb clearContents];
            [pb setString:text forType:NSPasteboardTypeString];
        }
    }
}

char *sp_macos_available_spell_langs(void) {
    __block char *result = NULL;
    void (^work)(void) = ^{
        @autoreleasepool {
            NSSpellChecker *sc = [NSSpellChecker sharedSpellChecker];
            NSArray<NSString *> *langs = [sc availableLanguages];
            NSString *joined = langs ? [langs componentsJoinedByString:@","] : @"";
            result = copy_nsstring(joined);
        }
    };
    if ([NSThread isMainThread]) {
        work();
    } else {
        dispatch_sync(dispatch_get_main_queue(), work);
    }
    return result ? result : strdup("");
}

char *sp_macos_check_spelling_json(const char *utf8_text, const char *utf8_lang) {
    if (!utf8_text || !utf8_lang) return strdup("[]");
    NSString *input = [NSString stringWithUTF8String:utf8_text];
    NSString *lang = [NSString stringWithUTF8String:utf8_lang];
    if (!input || input.length == 0) return strdup("[]");

    __block char *result = NULL;
    void (^work)(void) = ^{
        @autoreleasepool {
            NSSpellChecker *sc = [NSSpellChecker sharedSpellChecker];
            NSInteger tag = [NSSpellChecker uniqueSpellDocumentTag];
            NSMutableArray *items = [NSMutableArray array];
            NSUInteger offset = 0;
            NSUInteger totalLen = input.length;

            while (offset < totalLen) {
                NSInteger wordCount = 0;
                NSRange r = [sc checkSpellingOfString:input
                                           startingAt:(NSInteger)offset
                                             language:lang
                                                 wrap:NO
                               inSpellDocumentWithTag:tag
                                            wordCount:&wordCount];
                if (r.location == NSNotFound || r.length == 0 || r.location + r.length > totalLen) {
                    break;
                }
                NSString *badWord = [input substringWithRange:r];
                NSArray<NSString *> *guesses = [sc guessesForWordRange:r
                                                              inString:input
                                                              language:lang
                                                inSpellDocumentWithTag:tag];
                NSString *best = (guesses && guesses.count > 0) ? guesses[0] : @"";
                if (best.length > 0 && ![best isEqualToString:badWord]) {
                    NSUInteger byteStart = [[input substringToIndex:r.location] lengthOfBytesUsingEncoding:NSUTF8StringEncoding];
                    NSUInteger byteLen = [badWord lengthOfBytesUsingEncoding:NSUTF8StringEncoding];
                    [items addObject:@{
                        @"byte_start": @(byteStart),
                        @"byte_len": @(byteLen),
                        @"word": badWord,
                        @"guess": best,
                    }];
                }
                offset = r.location + r.length;
                if (items.count >= 24) break;
            }

            [sc closeSpellDocumentWithTag:tag];

            NSError *err = nil;
            NSData *jsonData = [NSJSONSerialization dataWithJSONObject:items options:0 error:&err];
            if (jsonData && !err) {
                NSString *jsonStr = [[NSString alloc] initWithData:jsonData encoding:NSUTF8StringEncoding];
                result = copy_nsstring(jsonStr);
            } else {
                result = strdup("[]");
            }
        }
    };

    if ([NSThread isMainThread]) {
        work();
    } else {
        dispatch_sync(dispatch_get_main_queue(), work);
    }
    return result ? result : strdup("[]");
}

static CGEventRef event_tap_callback(
    CGEventTapProxy proxy,
    CGEventType type,
    CGEventRef event,
    void *refcon
) {
    (void)proxy;
    (void)refcon;

    if (type == kCGEventTapDisabledByTimeout || type == kCGEventTapDisabledByUserInput) {
        if (g_event_tap != NULL) {
            CGEventTapEnable(g_event_tap, true);
        }
        return event;
    }

    // Ignore our own synthetic events
    if (CGEventGetIntegerValueField(event, kCGEventSourceUserData) == SP_SYNTHETIC_TAG) {
        return event;
    }

    if (g_callback == NULL) {
        return event;
    }

    if (type == kCGEventLeftMouseDown) {
        g_callback(2, 0, 0, "");
        return event;
    }

    if (type == kCGEventKeyDown) {
        uint16_t keycode = (uint16_t)CGEventGetIntegerValueField(event, kCGKeyboardEventKeycode);
        uint64_t flags = (uint64_t)CGEventGetFlags(event);

        UniChar ubuf[8];
        UniCharCount ulen = 0;
        CGEventKeyboardGetUnicodeString(event, 8, &ulen, ubuf);

        char utf8[32];
        utf8[0] = '\0';
        if (ulen > 0) {
            @autoreleasepool {
                NSString *s = [NSString stringWithCharacters:ubuf length:(NSUInteger)ulen];
                const char *c = [s UTF8String];
                if (c) {
                    strncpy(utf8, c, sizeof(utf8) - 1);
                    utf8[sizeof(utf8) - 1] = '\0';
                }
            }
        }

        int swallow = g_callback(1, keycode, flags, utf8);
        if (swallow != 0) {
            return NULL;
        }
    }

    return event;
}

static void *event_tap_thread(void *arg) {
    (void)arg;
    @autoreleasepool {
        CFRunLoopSourceRef src = CFMachPortCreateRunLoopSource(kCFAllocatorDefault, g_event_tap, 0);
        CFRunLoopAddSource(CFRunLoopGetCurrent(), src, kCFRunLoopCommonModes);
        CGEventTapEnable(g_event_tap, true);
        CFRunLoopRun();
        CFRelease(src);
    }
    return NULL;
}

int sp_macos_start_event_tap(SpKeyCallback cb) {
    if (g_event_tap != NULL) {
        return 1;
    }
    g_callback = cb;
    CGEventMask mask = CGEventMaskBit(kCGEventKeyDown) | CGEventMaskBit(kCGEventLeftMouseDown);
    CFMachPortRef tap = CGEventTapCreate(
        kCGSessionEventTap,
        kCGHeadInsertEventTap,
        kCGEventTapOptionDefault,
        mask,
        event_tap_callback,
        NULL
    );
    if (tap == NULL) {
        return 0;
    }
    g_event_tap = tap;
    pthread_t tid;
    pthread_create(&tid, NULL, event_tap_thread, NULL);
    pthread_detach(tid);
    return 1;
}
