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
- (void)showMenu:(NSStatusBarButton *)button {
    [button highlight:YES];
    [_menu popUpMenuPositioningItem:nil atLocation:NSMakePoint(0, button.isFlipped ? NSMaxY(button.bounds) : NSMinY(button.bounds)) inView:button];
    [button highlight:NO];
}
@end

void *ffc_status_create(void) {
    @autoreleasepool {
        FFCStatus *status = [FFCStatus new];
        status.item = [NSStatusBar.systemStatusBar statusItemWithLength:NSVariableStatusItemLength];
        NSStatusBarButton *button = status.item.button;
        if (!button) return NULL;
        button.title = @"FFC";
        button.toolTip = @"Filide Fluctus Cursor";
        button.target = status;
        button.action = @selector(showMenu:);
        [button sendActionOn:NSEventMaskLeftMouseDown | NSEventMaskRightMouseDown];
        status.menu = [NSMenu new];
        [status add:@"打开设置…" command:1];
        status.toggle = [status add:@"启用动态光标" command:2];
        [status add:@"切换明暗主题" command:3];
        [status.menu addItem:NSMenuItem.separatorItem];
        [status add:@"退出并还原光标" command:4];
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
