#import <AppKit/AppKit.h>

// Only the resident process tracks NSMenu. The overlay must keep presenting
// frames during AppKit's nested menu tracking loop.
@interface FFCStatus : NSObject
@property NSStatusItem *item;
@property NSMenu *menu;
@property NSMenuItem *toggle;
@property int command;
@end

@implementation FFCStatus
- (NSMenuItem *)add:(NSString *)title command:(int)command {
    NSMenuItem *entry = [_menu addItemWithTitle:title action:@selector(selectCommand:) keyEquivalent:@""];
    entry.target = self;
    entry.tag = command;
    return entry;
}
- (void)selectCommand:(NSMenuItem *)sender { self.command = (int)sender.tag; }
@end

// Draws the app's original cursor mark as a crisp monochrome template icon.
// AppKit automatically adapts it to light and dark menu bars.
NSImage *ffc_status_template_image(void) {
    NSImage *image = [NSImage imageWithSize:NSMakeSize(18.0, 18.0)
                                    flipped:NO
                             drawingHandler:^BOOL(NSRect dstRect) {
        (void)dstRect;
        [[NSColor blackColor] setFill];
        [[NSColor blackColor] setStroke];

        // The asymmetrical rounded cursor outline mirrors assets/app-icon.png.
        NSBezierPath *pointer = [NSBezierPath bezierPath];
        [pointer moveToPoint:NSMakePoint(4.8, 15.6)];
        [pointer curveToPoint:NSMakePoint(5.9, 15.3)
                controlPoint1:NSMakePoint(5.2, 15.7)
                controlPoint2:NSMakePoint(5.5, 15.6)];
        [pointer lineToPoint:NSMakePoint(13.7, 10.2)];
        [pointer curveToPoint:NSMakePoint(14.7, 8.3)
                controlPoint1:NSMakePoint(14.4, 9.6)
                controlPoint2:NSMakePoint(14.8, 9.1)];
        [pointer lineToPoint:NSMakePoint(12.4, 3.3)];
        [pointer curveToPoint:NSMakePoint(10.5, 2.2)
                controlPoint1:NSMakePoint(12.0, 2.5)
                controlPoint2:NSMakePoint(11.4, 2.0)];
        [pointer lineToPoint:NSMakePoint(6.4, 2.8)];
        [pointer curveToPoint:NSMakePoint(4.1, 4.8)
                controlPoint1:NSMakePoint(5.0, 3.0)
                controlPoint2:NSMakePoint(4.1, 3.7)];
        [pointer lineToPoint:NSMakePoint(4.1, 13.6)];
        [pointer curveToPoint:NSMakePoint(4.8, 15.6)
                controlPoint1:NSMakePoint(4.1, 14.7)
                controlPoint2:NSMakePoint(4.3, 15.3)];
        pointer.lineJoinStyle = NSLineJoinStyleRound;
        pointer.lineCapStyle = NSLineCapStyleRound;
        pointer.lineWidth = 1.4;
        [pointer stroke];
        return YES;
    }];
    image.template = YES;
    return image;
}

void *ffc_status_create(void) {
    @autoreleasepool {
        // Keep the menu bar resident process out of the Dock even if launched
        // outside an `.app` bundle where `LSUIElement` is not applied.
        [NSApplication sharedApplication];
        [NSApp setActivationPolicy:NSApplicationActivationPolicyAccessory];

        FFCStatus *status = [FFCStatus new];
        status.item = [NSStatusBar.systemStatusBar statusItemWithLength:NSSquareStatusItemLength];
        NSStatusBarButton *button = status.item.button;
        if (!button) return NULL;
        NSImage *icon = ffc_status_template_image();
        button.image = icon;
        button.imagePosition = NSImageOnly;
        button.title = @"";
        button.toolTip = @"Filide Fluctus Cursor";
        status.menu = [NSMenu new];
        [status add:@"打开设置…" command:1];
        status.toggle = [status add:@"启用动态光标" command:2];
        [status add:@"切换明暗主题" command:3];
        [status.menu addItem:NSMenuItem.separatorItem];
        [status add:@"退出并还原光标" command:4];
        // Let AppKit own status-item menu tracking. This makes one click
        // select an item and avoids a second event round-trip through the
        // custom popup action.
        status.item.menu = status.menu;
        return (__bridge_retained void *)status;
    }
}

int ffc_status_next(void *handle, int state) {
    @autoreleasepool {
        FFCStatus *status = (__bridge FFCStatus *)handle;
        switch (state) {
            case 1: status.toggle.title = @"取消启动"; break;
            case 2: status.toggle.title = @"暂停动画"; break;
            case 3: status.toggle.title = @"恢复动画"; break;
            case 4: status.toggle.title = @"启动失败，重试"; break;
            default: status.toggle.title = @"启用动态光标"; break;
        }
        // Wake periodically to reap exited children, without spinning at frame rate.
        NSEvent *event = [NSApp nextEventMatchingMask:NSEventMaskAny
            untilDate:[NSDate dateWithTimeIntervalSinceNow:0.25] inMode:NSDefaultRunLoopMode dequeue:YES];
        if (event) [NSApp sendEvent:event];
        int command = status.command;
        status.command = 0;
        return command;
    }
}

void ffc_status_destroy(void *handle) {
    @autoreleasepool {
        FFCStatus *status = (__bridge_transfer FFCStatus *)handle;
        [NSStatusBar.systemStatusBar removeStatusItem:status.item];
    }
}
