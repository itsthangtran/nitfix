// Drives the guest like a person: posts keys and mouse events at the HID level, and reads
// windows, the pointer and accessibility trees to see what happened.
#import <AppKit/AppKit.h>
#import <ApplicationServices/ApplicationServices.h>
#import <AudioToolbox/AudioToolbox.h>
#import <Carbon/Carbon.h>

static id attr(AXUIElementRef e, NSString *name) {
    CFTypeRef value = 0;
    AXUIElementCopyAttributeValue(e, (__bridge CFStringRef)name, &value);
    return CFBridgingRelease(value);
}

static NSString *line(AXUIElementRef e) {
    NSMutableString *text = [NSMutableString string];
    for (NSString *key in @[@"AXRole", @"AXSubrole", @"AXIdentifier", @"AXTitle", @"AXDescription", @"AXValue", @"AXPlaceholderValue", @"AXSelected"]) {
        NSString *value = [attr(e, key) description];
        if (value.length) [text appendFormat:@"%@=%@ ", [key substringFromIndex:2], value.length > 200 ? [value substringToIndex:200] : value];
    }
    return [text stringByReplacingOccurrencesOfString:@"\n" withString:@" "];
}

static void tree(AXUIElementRef e, int depth, int most) {
    printf("%*s%s\n", depth * 2, "", line(e).UTF8String);
    if (depth < most) for (id child in attr(e, @"AXChildren")) tree((__bridge AXUIElementRef)child, depth + 1, most);
}

static AXUIElementRef find(AXUIElementRef e, NSString *wanted, int depth) {
    for (NSString *key in @[@"AXIdentifier", @"AXSubrole", @"AXTitle", @"AXDescription", @"AXRole"])
        if ([[attr(e, key) description] isEqual:wanted]) return (AXUIElementRef)CFRetain(e);
    if (depth) for (id child in attr(e, @"AXChildren")) {
        AXUIElementRef found = find((__bridge AXUIElementRef)child, wanted, depth - 1);
        if (found) return found;
    }
    return 0;
}

static CGEventFlags flags(NSString *names) {
    CGEventFlags all = 0;
    for (NSString *name in [names componentsSeparatedByString:@"+"])
        all |= [name isEqual:@"cmd"] ? kCGEventFlagMaskCommand : [name isEqual:@"shift"] ? kCGEventFlagMaskShift : [name isEqual:@"alt"] ? kCGEventFlagMaskAlternate : [name isEqual:@"ctrl"] ? kCGEventFlagMaskControl : 0;
    return all;
}

static void key(int code, BOOL down, CGEventFlags mods) {
    CGEventRef event = CGEventCreateKeyboardEvent(0, code, down);
    CGEventSetFlags(event, mods);
    CGEventPost(kCGHIDEventTap, event);
    CFRelease(event);
    usleep(25000);
}

static void modifier(int code, CGEventFlags flag, BOOL down) {
    CGEventRef event = CGEventCreateKeyboardEvent(0, code, down);
    CGEventSetType(event, kCGEventFlagsChanged);
    CGEventSetFlags(event, down ? flag : 0);
    CGEventPost(kCGHIDEventTap, event);
    CFRelease(event);
    usleep(40000);
}

static void command_key(BOOL down) { modifier(55, kCGEventFlagMaskCommand, down); }

static void mouse(CGEventType type, double x, double y) {
    CGEventRef event = CGEventCreateMouseEvent(0, type, CGPointMake(x, y), 0);
    if (type != kCGEventMouseMoved) CGEventSetIntegerValueField(event, kCGMouseEventClickState, 1);
    CGEventPost(kCGHIDEventTap, event);
    CFRelease(event);
    usleep(25000);
}

static CGEventRef heard(CGEventTapProxy proxy, CGEventType type, CGEventRef event, void *unused) {
    BOOL click = type == kCGEventLeftMouseDown;
    printf("%s %lld %llx\n", click ? "click" : type == kCGEventKeyDown ? "down" : "up",
           click ? 0 : CGEventGetIntegerValueField(event, kCGKeyboardEventKeycode), CGEventGetFlags(event) & 0x1e0000);
    fflush(stdout);
    return event;
}

int main(int count, char **words) { @autoreleasepool {
    NSString *command = count > 1 ? @(words[1]) : @"";
    NSString *(^word)(int) = ^(int index) { return count > index ? @(words[index]) : @""; };
    NSRunningApplication *app = [NSRunningApplication runningApplicationsWithBundleIdentifier:word(2)].firstObject;
    AXUIElementRef root = app ? AXUIElementCreateApplication(app.processIdentifier) : 0;
    if ([command isEqual:@"key"]) { // key <code> [cmd+shift]
        key(word(2).intValue, YES, flags(word(3)));
        key(word(2).intValue, NO, flags(word(3)));
    } else if ([command isEqual:@"keydown"] || [command isEqual:@"keyup"]) {
        key(word(2).intValue, [command isEqual:@"keydown"], flags(word(3)));
    } else if ([command isEqual:@"shift"]) { // shift down|up
        modifier(56, kCGEventFlagMaskShift, [word(2) isEqual:@"down"]);
    } else if ([command isEqual:@"media"]) { // media <code> [alt]: one press of a volume or brightness key
        for (int state = 0xa; state <= 0xb; state++) {
            NSEvent *event = [NSEvent otherEventWithType:NSEventTypeSystemDefined location:NSZeroPoint modifierFlags:flags(word(3)) timestamp:0 windowNumber:0 context:nil subtype:8 data1:(word(2).intValue << 16) | (state << 8) data2:-1];
            CGEventPost(kCGHIDEventTap, event.CGEvent);
            usleep(40000);
        }
    } else if ([command isEqual:@"volume"]) { // the output volume in 64ths, or volume <64ths> sets it
        AudioObjectPropertyAddress at = {kAudioHardwarePropertyDefaultOutputDevice, kAudioObjectPropertyScopeGlobal, 0};
        AudioObjectID device = 0;
        UInt32 size = sizeof device;
        AudioObjectGetPropertyData(kAudioObjectSystemObject, &at, 0, 0, &size, &device);
        at = (AudioObjectPropertyAddress){kAudioHardwareServiceDeviceProperty_VirtualMainVolume, kAudioDevicePropertyScopeOutput, 0};
        Float32 level = word(2).floatValue / 64;
        size = sizeof level;
        if (count > 2) return AudioObjectSetPropertyData(device, &at, 0, 0, size, &level);
        if (AudioObjectGetPropertyData(device, &at, 0, 0, &size, &level)) return 1;
        printf("%.1f\n", level * 64);
    } else if ([command isEqual:@"tab"]) { // tab <ms>: Command held that long, with one press of Tab
        command_key(YES);
        key(48, YES, kCGEventFlagMaskCommand);
        key(48, NO, kCGEventFlagMaskCommand);
        usleep(word(2).intValue * 1000);
        command_key(NO);
    } else if ([command isEqual:@"command"]) { // command <times> [ms between]
        for (int i = 0; i < word(2).intValue; i++) {
            command_key(YES);
            command_key(NO);
            usleep(MAX(word(3).intValue, 100) * 1000);
        }
    } else if ([command isEqual:@"type"]) { // lower case letters of the US layout
        NSString *letters = @"asdfhgzxcv?bqweryt123465=97-80]ou[ip?lj'k;\\,/nm.";
        for (NSUInteger i = 0; i < word(2).length; i++) {
            int code = (int)[letters rangeOfString:[word(2) substringWithRange:NSMakeRange(i, 1)]].location;
            key(code, YES, 0);
            key(code, NO, 0);
        }
    } else if ([command isEqual:@"move"]) {
        CGPoint from = CGEventGetLocation(CGEventCreate(0));
        for (int i = 1; i <= 5; i++) mouse(kCGEventMouseMoved, from.x + (word(2).doubleValue - from.x) * i / 5, from.y + (word(3).doubleValue - from.y) * i / 5);
    } else if ([command isEqual:@"click"]) {
        mouse(kCGEventLeftMouseDown, word(2).doubleValue, word(3).doubleValue);
        mouse(kCGEventLeftMouseUp, word(2).doubleValue, word(3).doubleValue);
    } else if ([command isEqual:@"click-when"]) { // click-when <file> <ms> <x> <y>: that long after the file appears
        while (access(words[2], F_OK)) usleep(1000);
        usleep(word(3).intValue * 1000);
        mouse(kCGEventLeftMouseDown, word(4).doubleValue, word(5).doubleValue);
        mouse(kCGEventLeftMouseUp, word(4).doubleValue, word(5).doubleValue);
    } else if ([command isEqual:@"release"]) {
        mouse(kCGEventLeftMouseUp, word(2).doubleValue, word(3).doubleValue);
    } else if ([command isEqual:@"pointer"]) { // x,y visible|hidden
        CGPoint at = CGEventGetLocation(CGEventCreate(0));
        printf("%.0f,%.0f %s\n", at.x, at.y, CGCursorIsVisible() ? "visible" : "hidden");
    } else if ([command isEqual:@"screen"]) { // middle of the primary display
        CGRect all = CGDisplayBounds(CGMainDisplayID());
        printf("%.0f,%.0f\n", CGRectGetMidX(all), CGRectGetMidY(all));
    } else if ([command isEqual:@"front"]) {
        puts(NSWorkspace.sharedWorkspace.frontmostApplication.bundleIdentifier.UTF8String ?: "");
    } else if ([command isEqual:@"windows"]) { // owner|title|layer|w|h, front to back
        for (NSDictionary *w in CFBridgingRelease(CGWindowListCopyWindowInfo(kCGWindowListOptionOnScreenOnly, 0)))
            printf("%s|%s|%d|%d|%d\n", [w[@"kCGWindowOwnerName"] UTF8String] ?: "", [w[@"kCGWindowName"] UTF8String] ?: "", [w[@"kCGWindowLayer"] intValue], [w[@"kCGWindowBounds"][@"Width"] intValue], [w[@"kCGWindowBounds"][@"Height"] intValue]);
    } else if ([command isEqual:@"tree"]) { // tree <bundle> [depth]
        if (root) for (id window in attr(root, @"AXWindows")) tree((__bridge AXUIElementRef)window, 0, count > 3 ? word(3).intValue : 12);
    } else if ([command isEqual:@"items"]) { // menu bar items of <bundle>
        id bar = root ? attr(root, @"AXExtrasMenuBar") : nil;
        if (bar) tree((__bridge AXUIElementRef)bar, 0, 3);
    } else if ([command isEqual:@"item"]) { // item <bundle> <id>: presses a menu bar item
        id bar = root ? attr(root, @"AXExtrasMenuBar") : nil;
        AXUIElementRef found = bar ? find((__bridge AXUIElementRef)bar, word(3), 4) : 0;
        if (!found) return 1;
        AXUIElementPerformAction(found, kAXPressAction);
    } else if ([command isEqual:@"text"]) { // the text of the first text area of <bundle>
        AXUIElementRef found = root ? find(root, @"AXTextArea", 8) : 0;
        if (!found) return 1;
        puts([[attr(found, @"AXValue") description] UTF8String]);
    } else if ([command isEqual:@"listen"]) { // prints the keys and clicks that reach apps
        CFMachPortRef tap = CGEventTapCreate(kCGAnnotatedSessionEventTap, kCGTailAppendEventTap, kCGEventTapOptionListenOnly, CGEventMaskBit(kCGEventKeyDown) | CGEventMaskBit(kCGEventKeyUp) | CGEventMaskBit(kCGEventLeftMouseDown), heard, 0);
        if (!tap) return 1;
        CFRunLoopAddSource(CFRunLoopGetMain(), CFMachPortCreateRunLoopSource(0, tap, 0), kCFRunLoopCommonModes);
        CFRunLoopRun();
    } else if ([command isEqual:@"notes"]) { // prints distributed notifications called <name>
        [NSDistributedNotificationCenter.defaultCenter addObserverForName:word(2) object:nil queue:nil usingBlock:^(NSNotification *note) { puts(note.name.UTF8String); fflush(stdout); }];
        [NSRunLoop.mainRunLoop run];
    } else if ([command isEqual:@"browser"]) { // the default apps for http, https and web pages
        for (NSString *scheme in @[@"http", @"https"]) printf("%s ", [CFBridgingRelease(LSCopyDefaultHandlerForURLScheme((__bridge CFStringRef)scheme)) UTF8String]);
        printf("%s\n", [CFBridgingRelease(LSCopyDefaultRoleHandlerForContentType(CFSTR("public.html"), kLSRolesAll)) UTF8String]);
    } else if ([command hasPrefix:@"app-"]) { // stands in for another app
        [NSApplication sharedApplication].activationPolicy = NSApplicationActivationPolicyRegular;
        if ([command isEqual:@"app-secure"]) {
            [NSApp activateIgnoringOtherApps:YES];
            EnableSecureEventInput();
        } else if ([command isEqual:@"app-hotkey"]) { // owns Control+Option+Command+K
            EventHotKeyRef hotkey;
            RegisterEventHotKey(40, cmdKey | controlKey | optionKey, (EventHotKeyID){'test', 1}, GetEventDispatcherTarget(), 0, &hotkey);
        }
        [NSApp run];
    } else {
        return 64;
    }
    return 0;
}}
