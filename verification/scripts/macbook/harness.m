// Test harness for one unattended pass on a real Mac. It is a library that tools/host.sh loads into a
// test copy of Nitfix, because only that app has the Accessibility permission. It is not part of Nitfix.
//
// It answers on a socket in a folder that only this user can open, one line per request. It can press volume, brightness,
// key light and function keys, hold Shift, stand in for the trackpad (see ../input/stand-in.m), and
// look at two apps. About those it tells only roles and counts: it compares with a text that the request
// brings and never returns what it read. It has no request for the clipboard, files or typed text.
#include "../input/stand-in.m"
#import <ApplicationServices/ApplicationServices.h>
#include <fcntl.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/un.h>

static NSString *const allowed[] = {@"com.apple.systempreferences", @"com.apple.TextEdit"};

static NSRunningApplication *app(const char *name) {
    int index = !strcmp(name, "settings") ? 0 : !strcmp(name, "textedit") ? 1 : -1;
    return index < 0 ? nil : [NSRunningApplication runningApplicationsWithBundleIdentifier:allowed[index]].firstObject;
}

static id value(AXUIElementRef element, CFStringRef name) {
    CFTypeRef found = NULL;
    AXUIElementCopyAttributeValue(element, name, &found);
    return CFBridgingRelease(found);
}

static BOOL is(id one, NSString *other) { return [one isKindOfClass:NSString.class] && [one isEqual:other]; }

// Calls `visit` for every element with its role and whether it is in a sheet, until it returns YES.
static BOOL walk(AXUIElementRef element, BOOL sheet, int *left, BOOL (^visit)(AXUIElementRef, NSString *, BOOL)) {
    if ((*left)-- <= 0) return NO;
    NSString *role = value(element, kAXRoleAttribute);
    sheet = sheet || is(role, @"AXSheet");
    if (visit(element, role, sheet)) return YES;
    for (id child in value(element, kAXChildrenAttribute))
        if (walk((__bridge AXUIElementRef)child, sheet, left, visit)) return YES;
    return NO;
}

static NSArray *windows(NSRunningApplication *app) {
    if (!app) return @[];
    AXUIElementRef element = AXUIElementCreateApplication(app.processIdentifier);
    AXUIElementSetMessagingTimeout(element, 2);
    NSArray *all = value(element, kAXWindowsAttribute);
    CFRelease(element);
    return all ?: @[];
}

// Every place that shows `text`: "title", or a role such as "AXHeading", with "in sheet" for a sheet and "part" when
// there is more text around it. "no" without any.
static NSString *places(NSRunningApplication *app, NSString *text) {
    NSMutableOrderedSet *found = [NSMutableOrderedSet orderedSet];
    for (id window in windows(app)) {
        AXUIElementRef element = (__bridge AXUIElementRef)window;
        if (is(value(element, kAXTitleAttribute), text)) [found addObject:@"title"];
        int left = 4000;
        walk(element, NO, &left, ^BOOL(AXUIElementRef each, NSString *role, BOOL sheet) {
            for (id name in @[(__bridge id)kAXValueAttribute, (__bridge id)kAXTitleAttribute, (__bridge id)kAXDescriptionAttribute]) {
                NSString *shown = CFEqual(each, element) ? nil : value(each, (__bridge CFStringRef)name);
                if (![shown isKindOfClass:NSString.class] || ![shown containsString:text]) continue;
                [found addObject:[NSString stringWithFormat:@"%@%@%@", role, sheet ? @" in sheet" : @"", is(shown, text) ? @"" : @" part"]];
            }
            return NO;
        });
    }
    return found.count ? [found.array componentsJoinedByString:@", "] : @"no";
}

// Counts documents and those of them without a character, and windows without a text area, such as the file picker.
static NSString *documents(NSRunningApplication *app) {
    int count = 0, blank = 0, other = 0;
    for (id window in windows(app)) {
        __block NSNumber *length = nil;
        int left = 1500;
        walk((__bridge AXUIElementRef)window, NO, &left, ^BOOL(AXUIElementRef each, NSString *role, BOOL sheet) {
            if (is(role, @"AXTextArea")) length = value(each, kAXNumberOfCharactersAttribute);
            return length != nil;
        });
        if (!length) other++;
        else if (++count, !length.integerValue) blank++;
    }
    return [NSString stringWithFormat:@"documents %d blank %d other %d", count, blank, other];
}

static void media(int code, NSEventModifierFlags flags) {
    for (int state = 0xa; state <= 0xb; state++) {
        NSEvent *event = [NSEvent otherEventWithType:NSEventTypeSystemDefined location:NSZeroPoint modifierFlags:flags timestamp:0 windowNumber:0 context:nil subtype:8 data1:(code << 16) | (state << 8) data2:-1];
        CGEventPost(kCGHIDEventTap, event.CGEvent);
        usleep(40000);
    }
}

static void press(int code, BOOL down, CGEventType type, CGEventFlags flags) {
    CGEventRef event = CGEventCreateKeyboardEvent(NULL, (CGKeyCode)code, down);
    if (type) CGEventSetType(event, type);
    CGEventSetFlags(event, flags);
    CGEventPost(kCGHIDEventTap, event);
    CFRelease(event);
    usleep(40000);
}

static NSString *answer(char *line) {
    static const int function[] = {122, 120, 99, 118, 96, 97, 98, 100, 101, 109, 103, 111};
    char name[32] = "", word[16] = "";
    int number = 0, start = 0;
    if (!strcmp(line, "trusted")) return AXIsProcessTrusted() ? @"yes" : @"no";
    if (sscanf(line, "media %d %15s", &number, word) >= 1) {
        if (!((number >= 0 && number <= 3) || number == 21 || number == 22)) return @"error: key";
        media(number, !strcmp(word, "alt") ? NSEventModifierFlagOption : 0);
        return @"ok";
    }
    if (sscanf(line, "function %d", &number) == 1) {
        if (number < 1 || number > 12) return @"error: key";
        press(function[number - 1], YES, 0, kCGEventFlagMaskSecondaryFn); // as the real keys have it
        press(function[number - 1], NO, 0, kCGEventFlagMaskSecondaryFn);
        return @"ok";
    }
    if (sscanf(line, "shift %15s", word) == 1) {
        BOOL down = !strcmp(word, "down");
        press(56, down, kCGEventFlagsChanged, down ? kCGEventFlagMaskShift : 0);
        return @"ok";
    }
    if (!strncmp(line, "touch ", 6)) { frame(line + 6); return @"ok"; }
    if (sscanf(line, "find %31s %n", name, &start) == 1 && start && line[start]) return places(app(name), @(line + start));
    if (!strcmp(line, "documents")) return documents(app("textedit"));
    if (sscanf(line, "running %31s", name) == 1) return app(name) ? @"yes" : @"no";
    if (sscanf(line, "quit %31s", name) == 1) return [app(name) terminate] ? @"ok" : @"no";
    return @"error: request";
}

static void talk(int client) {
    uid_t user;
    gid_t group;
    if (getpeereid(client, &user, &group) || user != getuid()) { close(client); return; }
    int on = 1;
    setsockopt(client, SOL_SOCKET, SO_NOSIGPIPE, &on, sizeof on);
    FILE *in = fdopen(client, "r");
    char line[512];
    while (fgets(line, sizeof line, in)) {
        line[strcspn(line, "\n")] = 0;
        @autoreleasepool {
            NSString *reply = [answer(line) stringByAppendingString:@"\n"];
            if (write(client, reply.UTF8String, strlen(reply.UTF8String)) < 0) break;
        }
    }
    press(56, NO, kCGEventFlagsChanged, 0); // Shift never stays held when the other side dies.
    frame((char[]){"0 0"});
    fclose(in);
}

__attribute__((constructor)) static void listen_for_requests(void) {
    const char *path = getenv("NITFIX_HARNESS");
    struct sockaddr_un address = {.sun_family = AF_UNIX};
    if (!path || strlcpy(address.sun_path, path, sizeof address.sun_path) >= sizeof address.sun_path) return;
    // Programs that Nitfix starts must not load this library.
    unsetenv("DYLD_INSERT_LIBRARIES");
    unsetenv("NITFIX_HARNESS");
    int server = socket(AF_UNIX, SOCK_STREAM, 0);
    fcntl(server, F_SETFD, FD_CLOEXEC);
    unlink(address.sun_path);
    // The folder is private to this user from the start, so nobody else ever reaches the socket.
    if (bind(server, (struct sockaddr *)&address, sizeof address) || chmod(address.sun_path, 0600) || listen(server, 1)) { close(server); return; }
    dispatch_async(dispatch_queue_create("harness", 0), ^{
        for (int client; (client = accept(server, NULL, NULL)) >= 0;) talk(client);
    });
}
