#import <AppKit/AppKit.h>
#import <QuartzCore/QuartzCore.h>
#import <CoreGraphics/CoreGraphics.h>
#include <stdint.h>
#include <stdio.h>

// This bridge is confined to the AppKit main thread. ARC owns all AppKit objects.
@interface FFCOverlay : NSObject
@property NSWindow *window;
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
    [_window orderOut:nil];
    [_window close];
    _globalMonitor = nil;
    _localMonitor = nil;
    _status = nil;
    _window = nil;
}
@end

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

void *ffc_overlay_create(uint32_t width, uint32_t height) {
    if (!ffc_app_init()) return NULL;
    @autoreleasepool {
        FFCOverlay *overlay = [FFCOverlay new];
        overlay.window = [[NSWindow alloc] initWithContentRect:NSMakeRect(0, 0, width, height)
            styleMask:NSWindowStyleMaskBorderless backing:NSBackingStoreBuffered defer:NO];
        if (!overlay.window) return NULL;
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
        overlay.window.contentView.layer.contentsGravity = kCAGravityResize;
        overlay.status = [NSStatusBar.systemStatusBar statusItemWithLength:NSVariableStatusItemLength];
        if (!overlay.status.button) { [overlay invalidate]; return NULL; }
        overlay.status.button.title = @"FFC";
        // A tracking NSMenu would block the main-thread frame pump (and its
        // timeout) while the system pointer may be hidden. Stop in one click.
        overlay.status.button.toolTip = @"Stop and restore system cursor";
        overlay.status.button.target = overlay;
        overlay.status.button.action = @selector(stop:);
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
        NSPoint origin = NSMakePoint(x - logicalWidth / 2, mainHeight - y - logicalHeight / 2);
        [CATransaction begin];
        [CATransaction setDisableActions:YES];
        if (!NSEqualPoints(overlay.window.frame.origin, origin)) {
            [overlay.window setFrameOrigin:origin];
        }
        // The image is already rasterized at backing resolution. Window geometry is in points.
        overlay.window.contentView.layer.contentsScale = (CGFloat)width / logicalWidth;
        overlay.window.contentView.layer.contents = (__bridge id)image;
        [CATransaction commit];
        CGFloat rasterScale = overlay.window.contentView.layer.contentsScale;
        if (overlay.loggedRasterScale != rasterScale) {
            NSSize points = overlay.window.contentView.bounds.size;
            fprintf(stderr, "[macos-overlay] geometry points=%gx%g raster_pixels=%ux%u contents_scale=%g\n",
                    points.width, points.height, width, height, rasterScale);
            overlay.loggedRasterScale = rasterScale;
        }
        CGImageRelease(image);
        if (overlay.window.alphaValue == 0) overlay.window.alphaValue = 1;
        if (!overlay.window.visible) [overlay.window orderFrontRegardless];
        return true;
    }
}

void ffc_overlay_visible(void *handle, bool visible) {
    @autoreleasepool {
        FFCOverlay *overlay = (__bridge FFCOverlay *)handle;
        // Avoid window reordering on every transition into a custom cursor.
        CGFloat alpha = visible ? 1 : 0;
        if (overlay.window.alphaValue != alpha) overlay.window.alphaValue = alpha;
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
