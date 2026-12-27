// Local interactive fixture. It generates no input and touches no user documents.
#import <AppKit/AppKit.h>

@interface FixtureView : NSView
@property NSInteger clicks;
@property NSInteger drags;
@property double scroll;
@property NSCursor *custom;
@end
@implementation FixtureView
- (instancetype)initWithFrame:(NSRect)frame {
    self = [super initWithFrame:frame];
    if (self) {
        NSImage *image = [[NSImage alloc] initWithSize:NSMakeSize(24,24)];
        [image lockFocus];
        [NSColor.systemRedColor setFill];
        [[NSBezierPath bezierPathWithOvalInRect:NSMakeRect(1,1,22,22)] fill];
        [image unlockFocus];
        self.custom = [[NSCursor alloc] initWithImage:image hotSpot:NSMakePoint(12,12)];
    }
    return self;
}
- (NSArray<NSCursor *> *)cursors {
    return @[NSCursor.arrowCursor, NSCursor.IBeamCursor, NSCursor.pointingHandCursor,
        NSCursor.crosshairCursor, NSCursor.openHandCursor, self.custom];
}
- (NSRect)cell:(NSInteger)i { return NSMakeRect((i % 3) * 240, 100 + (1 - i / 3) * 160, 240, 160); }
- (void)resetCursorRects {
    for (NSInteger i = 0; i < 6; i++) [self addCursorRect:[self cell:i] cursor:[self cursors][i]];
}
- (void)drawRect:(NSRect)dirtyRect {
    [NSColor.windowBackgroundColor setFill]; NSRectFill(self.bounds);
    NSArray *names = @[@"Arrow", @"Text / I-beam", @"Link / Pointing hand",
        @"Crosshair", @"Open hand", @"Custom red circle (native)"];
    for (NSInteger i = 0; i < 6; i++) {
        NSRect box = NSInsetRect([self cell:i], 5, 5);
        [(i % 2 ? NSColor.controlBackgroundColor : NSColor.unemphasizedSelectedContentBackgroundColor) setFill];
        NSRectFill(box);
        [names[i] drawAtPoint:NSMakePoint(box.origin.x + 12, box.origin.y + 65)
            withAttributes:@{NSFontAttributeName:[NSFont systemFontOfSize:16], NSForegroundColorAttributeName:NSColor.labelColor}];
    }
    NSString *status = [NSString stringWithFormat:@"FFC local cursor fixture     clicks=%ld     scroll=%.1f     drags=%ld\nClick, hold, drag and scroll inside the six regions.", (long)self.clicks, self.scroll, (long)self.drags];
    [status drawInRect:NSMakeRect(16,15,688,65)
        withAttributes:@{NSFontAttributeName:[NSFont systemFontOfSize:16], NSForegroundColorAttributeName:NSColor.labelColor}];
}
- (void)mouseDown:(NSEvent *)event { self.clicks++; self.needsDisplay = YES; }
- (void)rightMouseDown:(NSEvent *)event { self.clicks++; self.needsDisplay = YES; }
- (void)mouseDragged:(NSEvent *)event { self.drags++; self.needsDisplay = YES; }
- (void)scrollWheel:(NSEvent *)event { self.scroll += event.scrollingDeltaY; self.needsDisplay = YES; }
@end
@interface FixtureDelegate : NSObject <NSApplicationDelegate>
@property NSWindow *window;
@end
@implementation FixtureDelegate
- (void)applicationDidFinishLaunching:(NSNotification *)notification {
    self.window = [[NSWindow alloc] initWithContentRect:NSMakeRect(80,80,720,420)
        styleMask:NSWindowStyleMaskTitled|NSWindowStyleMaskClosable|NSWindowStyleMaskMiniaturizable|NSWindowStyleMaskResizable
        backing:NSBackingStoreBuffered defer:NO];
    self.window.releasedWhenClosed = NO;
    self.window.title = @"FFC Cursor Test Fixture";
    self.window.contentView = [[FixtureView alloc] initWithFrame:NSMakeRect(0,0,720,420)];
    [self.window center]; [self.window makeKeyAndOrderFront:nil]; [NSApp activateIgnoringOtherApps:YES];
    if ([NSProcessInfo.processInfo.arguments containsObject:@"--cycle"]) {
        FixtureView *view = (FixtureView *)self.window.contentView;
        NSMutableArray<NSCursor *> *cursors = [view.cursors mutableCopy];
        if (@available(macOS 15.0, *)) {
            [cursors addObjectsFromArray:@[NSCursor.columnResizeCursor, NSCursor.rowResizeCursor]];
            NSCursorFrameResizePosition positions[] = {
                NSCursorFrameResizePositionLeft, NSCursorFrameResizePositionTop,
                NSCursorFrameResizePositionTopLeft, NSCursorFrameResizePositionTopRight,
                NSCursorFrameResizePositionBottomRight, NSCursorFrameResizePositionBottomLeft,
                NSCursorFrameResizePositionRight, NSCursorFrameResizePositionBottom
            };
            for (unsigned i = 0; i < 8; ++i) {
                [cursors addObject:[NSCursor frameResizeCursorFromPosition:positions[i]
                    inDirections:NSCursorFrameResizeDirectionsAll]];
            }
        }
        // Give the final arrow the same sampling window as all other roles.
        // Terminating immediately lets the newly focused app replace it first.
        [cursors addObject:NSCursor.arrowCursor];
        [self.window disableCursorRects];
        __block NSUInteger index = 0;
        [NSTimer scheduledTimerWithTimeInterval:0.35 repeats:YES block:^(NSTimer *timer) {
            if (index >= cursors.count || !NSApp.isActive) {
                [timer invalidate];
                if (NSApp.isActive) [NSCursor.arrowCursor set];
                [NSApp terminate:nil];
                return;
            }
            [cursors[index] set];
            fprintf(stderr, "fixture index=%lu\n", (unsigned long)index++);
        }];
    }
}
- (BOOL)applicationShouldTerminateAfterLastWindowClosed:(NSApplication *)sender { return YES; }
@end
int main(void) {
    @autoreleasepool {
        [NSApplication sharedApplication];
        [NSApp setActivationPolicy:NSApplicationActivationPolicyRegular];
        FixtureDelegate *delegate = [FixtureDelegate new];
        NSApp.delegate = delegate;
        [NSApp run];
    }
    return 0;
}
