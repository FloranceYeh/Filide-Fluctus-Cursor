#import <AppKit/AppKit.h>
#import <QuartzCore/QuartzCore.h>
#import <CoreGraphics/CoreGraphics.h>
#include <stdint.h>
#include <stdio.h>

NSImage *ffc_status_template_image(void);

// This bridge is confined to the AppKit main thread. ARC owns all AppKit objects.
@interface FFCOverlay : NSObject
@property NSWindow *window;
@property CALayer *cursorLayer;
@property NSRect activeScreenFrame;
@property NSStatusItem *status;
@property id globalMonitor;
@property id localMonitor;
@property double wheel;
@property BOOL stopRequested;
@property CGFloat loggedRasterScale;
@end

@implementation FFCOverlay
- (void)stop:(id)sender { self.stopRequested = YES; }
- (void)recordScroll:(NSEvent *)event {
    // Discrete wheels use 120 per notch. Trackpads report points and retain
    // fractional progress between frames, with ten points approximating a notch.
    double delta = event.scrollingDeltaY * (event.hasPreciseScrollingDeltas ? 12.0 : 120.0);
    if (isfinite(delta)) self.wheel = fmax(INT32_MIN, fmin(INT32_MAX, self.wheel + delta));
}
- (void)invalidate {
    if (_globalMonitor) [NSEvent removeMonitor:_globalMonitor];
    if (_localMonitor) [NSEvent removeMonitor:_localMonitor];
    if (_status) [NSStatusBar.systemStatusBar removeStatusItem:_status];
    [_cursorLayer removeFromSuperlayer];
    [_window orderOut:nil];
    [_window close];
    _globalMonitor = nil;
    _localMonitor = nil;
    _status = nil;
    _cursorLayer = nil;
    _window = nil;
}
@end

static NSRect ffc_screen_frame_for_point(NSPoint appKitPoint, NSRect fallback) {
    for (NSScreen *screen in NSScreen.screens) {
        if (NSPointInRect(appKitPoint, screen.frame)) return screen.frame;
    }
    return !NSIsEmptyRect(fallback) ? fallback : (NSScreen.mainScreen ? NSScreen.mainScreen.frame : fallback);
}

bool ffc_app_init(void) {
    if (!NSThread.isMainThread) return false;
    static bool initialized = false;
    if (initialized) return true;
    @autoreleasepool {
        [NSApplication sharedApplication];
        [NSApp setActivationPolicy:NSApplicationActivationPolicyAccessory];
        [NSApp finishLaunching];
        initialized = true;
    }
    return true;
}

bool ffc_set_gui_activation_policy_regular(void) {
    if (!NSThread.isMainThread) return false;
    @autoreleasepool {
        [NSApplication sharedApplication];
        BOOL changed = [NSApp setActivationPolicy:NSApplicationActivationPolicyRegular];
        [NSApp activateIgnoringOtherApps:YES];
        return changed || NSApp.activationPolicy == NSApplicationActivationPolicyRegular;
    }
}

bool ffc_configure_gui_window_chrome(double radius) {
    if (!NSThread.isMainThread) return false;
    @autoreleasepool {
        NSWindow *window = NSApp.keyWindow;
        if (!window) {
            for (NSWindow *candidate in NSApp.windows) {
                if ([candidate.title isEqualToString:@"Filide Fluctus Cursor"]) {
                    window = candidate;
                    break;
                }
            }
        }
        if (!window || !window.contentView) return false;
        window.opaque = NO;
        window.backgroundColor = NSColor.clearColor;
        window.titlebarAppearsTransparent = YES;
        window.titleVisibility = NSWindowTitleHidden;
        window.styleMask |= NSWindowStyleMaskFullSizeContentView;
        for (NSNumber *buttonType in @[
            @(NSWindowCloseButton),
            @(NSWindowMiniaturizeButton),
            @(NSWindowZoomButton),
        ]) {
            NSButton *button = [window standardWindowButton:buttonType.integerValue];
            if (button) button.hidden = NO;
        }
        window.contentView.wantsLayer = YES;
        CALayer *layer = window.contentView.layer;
        if (!layer) return false;
        layer.cornerRadius = MAX(0.0, radius);
        layer.masksToBounds = YES;
        if (@available(macOS 10.13, *)) layer.cornerCurve = kCACornerCurveContinuous;
        return true;
    }
}

void *ffc_overlay_create(uint32_t width, uint32_t height, bool stopItem) {
    if (!ffc_app_init()) return NULL;
    @autoreleasepool {
        FFCOverlay *overlay = [FFCOverlay new];
        NSRect initialFrame = NSScreen.mainScreen ? NSScreen.mainScreen.frame : NSMakeRect(0, 0, width, height);
        overlay.window = [[NSWindow alloc] initWithContentRect:initialFrame
            styleMask:NSWindowStyleMaskBorderless backing:NSBackingStoreBuffered defer:NO];
        if (!overlay.window) return NULL;
        overlay.activeScreenFrame = initialFrame;
        overlay.window.releasedWhenClosed = NO;
        overlay.window.opaque = NO;
        overlay.window.hasShadow = NO;
        overlay.window.backgroundColor = NSColor.clearColor;
        overlay.window.ignoresMouseEvents = YES;
        overlay.window.level = NSScreenSaverWindowLevel;
        overlay.window.collectionBehavior = NSWindowCollectionBehaviorCanJoinAllSpaces |
            NSWindowCollectionBehaviorStationary | NSWindowCollectionBehaviorFullScreenAuxiliary;
        overlay.window.contentView.wantsLayer = YES;
        if (!overlay.window.contentView.layer) { [overlay invalidate]; return NULL; }
        overlay.cursorLayer = [CALayer layer];
        overlay.cursorLayer.contentsGravity = kCAGravityResize;
        overlay.cursorLayer.anchorPoint = CGPointMake(0.5, 0.5);
        overlay.cursorLayer.bounds = CGRectMake(0, 0, width, height);
        overlay.cursorLayer.hidden = YES;
        [overlay.window.contentView.layer addSublayer:overlay.cursorLayer];
        if (stopItem) {
            overlay.status = [NSStatusBar.systemStatusBar statusItemWithLength:NSVariableStatusItemLength];
            if (!overlay.status.button) { [overlay invalidate]; return NULL; }
            overlay.status.button.image = ffc_status_template_image();
            overlay.status.button.imagePosition = NSImageOnly;
            overlay.status.button.title = @"";
            // A tracking NSMenu would block the main-thread frame pump (and its
            // timeout) while the system pointer may be hidden. Stop in one click.
            overlay.status.button.toolTip = @"Stop and restore system cursor";
            overlay.status.button.target = overlay;
            overlay.status.button.action = @selector(stop:);
        }
        __weak FFCOverlay *weakOverlay = overlay;
        overlay.globalMonitor = [NSEvent addGlobalMonitorForEventsMatchingMask:NSEventMaskScrollWheel
            handler:^(NSEvent *event) { [weakOverlay recordScroll:event]; }];
        overlay.localMonitor = [NSEvent addLocalMonitorForEventsMatchingMask:NSEventMaskScrollWheel
            handler:^NSEvent *(NSEvent *event) { [weakOverlay recordScroll:event]; return event; }];
        return (__bridge_retained void *)overlay;
    }
}

void ffc_overlay_destroy(void *handle) {
    @autoreleasepool {
        FFCOverlay *overlay = (__bridge_transfer FFCOverlay *)handle;
        [overlay invalidate];
    }
}

bool ffc_overlay_present(void *handle, const uint8_t *pixels, uint32_t width, uint32_t height,
                         double x, double y, double logicalWidth, double logicalHeight) {
    @autoreleasepool {
        FFCOverlay *overlay = (__bridge FFCOverlay *)handle;
        CFDataRef data = CFDataCreate(NULL, pixels, (CFIndex)width * height * 4);
        if (!data) return false;
        CGDataProviderRef provider = CGDataProviderCreateWithCFData(data);
        CFRelease(data);
        CGColorSpaceRef space = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
        if (!provider || !space) {
            if (provider) CGDataProviderRelease(provider);
            if (space) CGColorSpaceRelease(space);
            return false;
        }
        CGImageRef image = CGImageCreate(width, height, 8, 32, (size_t)width * 4, space,
            kCGImageAlphaPremultipliedLast | kCGBitmapByteOrder32Big, provider, NULL, false,
            kCGRenderingIntentDefault);
        CGDataProviderRelease(provider);
        CGColorSpaceRelease(space);
        if (!image) return false;
        // AppKit's desktop origin is the main display's bottom-left, including
        // when another display extends to negative desktop coordinates.
        double mainHeight = CGDisplayBounds(CGMainDisplayID()).size.height;
        NSPoint appKitPoint = NSMakePoint(x, mainHeight - y);
        NSRect screenFrame = ffc_screen_frame_for_point(appKitPoint, overlay.activeScreenFrame);
        if (!NSEqualRects(screenFrame, overlay.activeScreenFrame)) {
            [overlay.window setFrame:screenFrame display:NO];
            overlay.activeScreenFrame = screenFrame;
        }
        CGPoint localPos = CGPointMake(appKitPoint.x - screenFrame.origin.x,
                                       appKitPoint.y - screenFrame.origin.y);
        CGFloat rasterScale = (CGFloat)width / logicalWidth;
        [CATransaction begin];
        [CATransaction setDisableActions:YES];
        overlay.cursorLayer.bounds = CGRectMake(0, 0, logicalWidth, logicalHeight);
        overlay.cursorLayer.position = localPos;
        overlay.cursorLayer.contentsScale = rasterScale;
        overlay.cursorLayer.contents = (__bridge id)image;
        overlay.cursorLayer.hidden = NO;
        [CATransaction commit];
        if (overlay.loggedRasterScale != rasterScale) {
            fprintf(stderr, "[macos-overlay] stationary-window points=%gx%g raster_pixels=%ux%u contents_scale=%g\n",
                    logicalWidth, logicalHeight, width, height, rasterScale);
            overlay.loggedRasterScale = rasterScale;
        }
        CGImageRelease(image);
        if (!overlay.window.visible) [overlay.window orderFrontRegardless];
        return true;
    }
}

void ffc_overlay_visible(void *handle, bool visible) {
    @autoreleasepool {
        FFCOverlay *overlay = (__bridge FFCOverlay *)handle;
        BOOL hidden = !visible;
        if (overlay.cursorLayer.hidden != hidden) {
            [CATransaction begin];
            [CATransaction setDisableActions:YES];
            overlay.cursorLayer.hidden = hidden;
            [CATransaction commit];
        }
    }
}

void ffc_app_pump(void) {
    CFTimeInterval start = CACurrentMediaTime(), dispatched, updated, flushed;
    @autoreleasepool {
        for (int i = 0; i < 64; ++i) {
            NSEvent *event = [NSApp nextEventMatchingMask:NSEventMaskAny untilDate:NSDate.distantPast
                inMode:NSDefaultRunLoopMode dequeue:YES];
            if (!event) break;
            [NSApp sendEvent:event];
        }
        dispatched = CACurrentMediaTime();
        [NSApp updateWindows];
        updated = CACurrentMediaTime();
        [CATransaction flush];
        flushed = CACurrentMediaTime();
    }
    CFTimeInterval end = CACurrentMediaTime();
    if (end - start > 0.020) {
        fprintf(stderr, "[macos-prototype] pump detail dispatch_ms=%.3f update_ms=%.3f "
                "flush_ms=%.3f pool_ms=%.3f\n", (dispatched - start) * 1000,
                (updated - dispatched) * 1000, (flushed - updated) * 1000, (end - flushed) * 1000);
    }
}

bool ffc_overlay_stop_requested(void *handle) {
    return ((__bridge FFCOverlay *)handle).stopRequested;
}
bool ffc_overlay_scroll_available(void *handle) {
    return ((__bridge FFCOverlay *)handle).globalMonitor != nil;
}
int32_t ffc_overlay_take_scroll(void *handle) {
    FFCOverlay *overlay = (__bridge FFCOverlay *)handle;
    int32_t whole = (int32_t)overlay.wheel;
    overlay.wheel -= whole;
    return whole;
}

double ffc_backing_scale_at(double x, double y) {
    @autoreleasepool {
        double mainHeight = CGDisplayBounds(CGMainDisplayID()).size.height;
        NSPoint point = NSMakePoint(x, mainHeight - y);
        for (NSScreen *screen in NSScreen.screens) {
            if (NSPointInRect(point, screen.frame)) return screen.backingScaleFactor;
        }
        return NSScreen.mainScreen.backingScaleFactor ?: 1.0;
    }
}
