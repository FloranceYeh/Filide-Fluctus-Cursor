#import <AppKit/AppKit.h>
#import <Carbon/Carbon.h>

// Only the resident process tracks NSMenu. The overlay must keep presenting
// frames during AppKit's nested menu tracking loop.
@interface FFCStatus : NSObject
@property NSStatusItem *item;
@property NSMenu *menu;
@property NSMenuItem *openSettings;
@property NSMenuItem *toggle;
@property int command;
@property EventHandlerRef hotkeyHandler;
@property EventHotKeyRef toggleHotkey;
@property EventHotKeyRef captureHotkey;
@property EventHotKeyRef openGuiHotkey;
@end

static OSStatus ffc_hotkey_event(EventHandlerCallRef next, EventRef event, void *context) {
    (void)next;
    FFCStatus *status = (__bridge FFCStatus *)context;
    EventHotKeyID hotkey = {0};
    if (GetEventParameter(event, kEventParamDirectObject, typeEventHotKeyID, NULL,
                          sizeof(hotkey), NULL, &hotkey) != noErr) return eventNotHandledErr;
    if (hotkey.id == 1) status.command = 11;
    else if (hotkey.id == 2) status.command = 12;
    else if (hotkey.id == 3) status.command = 13;
    return noErr;
}

static BOOL ffc_key_spec(NSString *spec, UInt32 *keyCode, UInt32 *modifiers) {
    NSArray<NSString *> *parts = [[spec uppercaseString] componentsSeparatedByString:@"+"];
    if (parts.count < 2) return NO;
    UInt32 mods = 0;
    NSString *key = parts.lastObject;
    for (NSUInteger i = 0; i + 1 < parts.count; i++) {
        NSString *part = parts[i];
        if ([part isEqualToString:@"CTRL"] || [part isEqualToString:@"CONTROL"]) mods |= controlKey;
        else if ([part isEqualToString:@"ALT"] || [part isEqualToString:@"OPTION"]) mods |= optionKey;
        else if ([part isEqualToString:@"SHIFT"]) mods |= shiftKey;
        else if ([part isEqualToString:@"CMD"] || [part isEqualToString:@"COMMAND"] || [part isEqualToString:@"META"]) mods |= cmdKey;
        else return NO;
    }
    if (!mods) return NO;
    static NSDictionary<NSString *, NSNumber *> *keys;
    if (!keys) keys = @{@"A":@0,@"S":@1,@"D":@2,@"F":@3,@"H":@4,@"G":@5,@"Z":@6,@"X":@7,@"C":@8,@"V":@9,@"B":@11,@"Q":@12,@"W":@13,@"E":@14,@"R":@15,@"Y":@16,@"T":@17,@"1":@18,@"2":@19,@"3":@20,@"4":@21,@"6":@22,@"5":@23,@"9":@25,@"7":@26,@"8":@28,@"0":@29,@"O":@31,@"U":@32,@"I":@34,@"P":@35,@"L":@37,@"J":@38,@"K":@40,@"N":@45,@"M":@46,@"SPACE":@49,@"TAB":@48,@"DELETE":@117,@"HOME":@115,@"END":@119,@"PAGEUP":@116,@"PAGEDOWN":@121,@"UP":@126,@"DOWN":@125,@"LEFT":@123,@"RIGHT":@124,@"F1":@122,@"F2":@120,@"F3":@99,@"F4":@118,@"F5":@96,@"F6":@97,@"F7":@98,@"F8":@100,@"F9":@101,@"F10":@109,@"F11":@103,@"F12":@111};
    NSNumber *code = keys[key];
    if (!code) return NO;
    *keyCode = code.unsignedIntValue;
    *modifiers = mods;
    return YES;
}

static void ffc_unregister(EventHotKeyRef ref) {
    if (ref) UnregisterEventHotKey(ref);
}

static BOOL ffc_register_hotkey(NSString *spec, UInt32 ident, EventHotKeyRef *out) {
    if (spec.length == 0) return YES;
    UInt32 key = 0, mods = 0;
    if (!ffc_key_spec(spec, &key, &mods)) return NO;
    EventHotKeyID hotkey = {'FFCU', ident};
    return RegisterEventHotKey(key, mods, hotkey, GetApplicationEventTarget(), 0, out) == noErr;
}

static NSString *ffc_menu_key_equivalent(NSString *spec, NSEventModifierFlags *mask) {
    NSArray<NSString *> *parts = [[spec uppercaseString] componentsSeparatedByString:@"+"];
    if (parts.count < 2) return @"";
    NSEventModifierFlags flags = 0;
    for (NSUInteger i = 0; i + 1 < parts.count; i++) {
        NSString *part = parts[i];
        if ([part isEqualToString:@"CTRL"] || [part isEqualToString:@"CONTROL"]) flags |= NSEventModifierFlagControl;
        else if ([part isEqualToString:@"ALT"] || [part isEqualToString:@"OPTION"]) flags |= NSEventModifierFlagOption;
        else if ([part isEqualToString:@"SHIFT"]) flags |= NSEventModifierFlagShift;
        else if ([part isEqualToString:@"CMD"] || [part isEqualToString:@"COMMAND"] || [part isEqualToString:@"META"]) flags |= NSEventModifierFlagCommand;
        else return @"";
    }
    if (mask) *mask = flags;
    NSString *key = parts.lastObject;
    if (key.length == 1) return key.lowercaseString;
    if ([key isEqualToString:@"SPACE"]) return @" ";
    if ([key isEqualToString:@"TAB"]) return @"\t";
    static NSDictionary<NSString *, NSNumber *> *functionKeys;
    if (!functionKeys) functionKeys = @{@"UP":@(0xF700), @"DOWN":@(0xF701), @"LEFT":@(0xF702), @"RIGHT":@(0xF703), @"F1":@(0xF704), @"F2":@(0xF705), @"F3":@(0xF706), @"F4":@(0xF707), @"F5":@(0xF708), @"F6":@(0xF709), @"F7":@(0xF70A), @"F8":@(0xF70B), @"F9":@(0xF70C), @"F10":@(0xF70D), @"F11":@(0xF70E), @"F12":@(0xF70F), @"INSERT":@(0xF727), @"DELETE":@(0xF728), @"HOME":@(0xF729), @"END":@(0xF72B), @"PAGEUP":@(0xF72C), @"PAGEDOWN":@(0xF72D)};
    NSNumber *code = functionKeys[key];
    if (!code) return @"";
    unichar character = code.unsignedShortValue;
    return [NSString stringWithCharacters:&character length:1];
}

static void ffc_update_menu_shortcut(NSMenuItem *item, NSString *spec) {
    NSEventModifierFlags mask = 0;
    NSString *equivalent = ffc_menu_key_equivalent(spec, &mask);
    item.keyEquivalent = equivalent;
    item.keyEquivalentModifierMask = mask;
}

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
        EventTypeSpec eventType = {kEventClassKeyboard, kEventHotKeyPressed};
        EventHandlerRef handler = NULL;
        InstallEventHandler(GetApplicationEventTarget(), ffc_hotkey_event, 1, &eventType,
                            (__bridge void *)status, &handler);
        status.hotkeyHandler = handler;
        status.item = [NSStatusBar.systemStatusBar statusItemWithLength:NSSquareStatusItemLength];
        NSStatusBarButton *button = status.item.button;
        if (!button) return NULL;
        NSImage *icon = ffc_status_template_image();
        button.image = icon;
        button.imagePosition = NSImageOnly;
        button.title = @"";
        button.toolTip = @"Filide Fluctus Cursor";
        status.menu = [NSMenu new];
        status.openSettings = [status add:@"Abrir configurações…" command:1];
        status.toggle = [status add:@"Ativar cursor dinâmico" command:2];
        [status add:@"Alternar tema claro/escuro" command:3];
        [status.menu addItem:NSMenuItem.separatorItem];
        [status add:@"Sair e restaurar cursor" command:4];
        // Let AppKit own status-item menu tracking. This makes one click
        // select an item and avoids a second event round-trip through the
        // custom popup action.
        status.item.menu = status.menu;
        return (__bridge_retained void *)status;
    }
}

int ffc_status_set_hotkeys(void *handle, const char *toggle, const char *capture, const char *openGui) {
    FFCStatus *status = (__bridge FFCStatus *)handle;
    ffc_unregister(status.toggleHotkey);
    ffc_unregister(status.captureHotkey);
    ffc_unregister(status.openGuiHotkey);
    status.toggleHotkey = NULL;
    status.captureHotkey = NULL;
    status.openGuiHotkey = NULL;
    NSString *t = toggle ? [NSString stringWithUTF8String:toggle] : @"";
    NSString *c = capture ? [NSString stringWithUTF8String:capture] : @"";
    NSString *g = openGui ? [NSString stringWithUTF8String:openGui] : @"";
    EventHotKeyRef toggleRef = NULL, captureRef = NULL, openGuiRef = NULL;
    BOOL ok = ffc_register_hotkey(t, 1, &toggleRef);
    ok = ffc_register_hotkey(c, 2, &captureRef) && ok;
    ok = ffc_register_hotkey(g, 3, &openGuiRef) && ok;
    status.toggleHotkey = toggleRef;
    status.captureHotkey = captureRef;
    status.openGuiHotkey = openGuiRef;
    ffc_update_menu_shortcut(status.toggle, t);
    ffc_update_menu_shortcut(status.openSettings, g);
    return ok ? 1 : 0;
}

void ffc_status_set_visible(void *handle, int visible) {
    @autoreleasepool {
        FFCStatus *status = (__bridge FFCStatus *)handle;
        status.item.visible = (visible != 0);
    }
}

int ffc_status_next(void *handle, int state) {
    @autoreleasepool {
        FFCStatus *status = (__bridge FFCStatus *)handle;
        switch (state) {
            case 1: status.toggle.title = @"Cancelar inicialização"; break;
            case 2: status.toggle.title = @"Pausar animação"; break;
            case 3: status.toggle.title = @"Retomar animação"; break;
            case 4: status.toggle.title = @"Falha ao iniciar, tentar novamente"; break;
            default: status.toggle.title = @"Ativar cursor dinâmico"; break;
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
        ffc_unregister(status.toggleHotkey);
        ffc_unregister(status.captureHotkey);
        ffc_unregister(status.openGuiHotkey);
        if (status.hotkeyHandler) RemoveEventHandler(status.hotkeyHandler);
        [NSStatusBar.systemStatusBar removeStatusItem:status.item];
    }
}
