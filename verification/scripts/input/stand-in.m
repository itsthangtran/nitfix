// Loaded into Nitfix inside the guest. Stands in for the trackpad and for the wake notice, which
// a VM does not have. Nitfix asks the system for the trackpad functions by name; this answers
// with its own, so frames reach the app's real frame handler in the layout of the private
// framework. Commands come from a pipe:
//   <ms> <fingers> <x y>...   wait, then send one frame with these fingers
//   wake                      post the notice macOS sends after sleep
//   done <file>               create the file
#import <AppKit/AppKit.h>
#include <dlfcn.h>
#include <mach/mach_time.h>

typedef struct { float x, y, dx, dy; } Vector;
typedef struct {
    int frame; double time; int id, state, finger, hand; Vector normalized;
    float total, pressure, angle, major, minor; Vector absolute; int unknown[2]; float density;
} Touch;
_Static_assert(sizeof(Touch) == 96, "layout of the private framework");
typedef int (*Callback)(void *, const Touch *, int, double, int);

static Callback callback;
static void *pad;

// Sends "<ms> <fingers> <x y>..." as one frame.
static void frame(char *at) {
    static int number;
    usleep((useconds_t)strtol(at, &at, 10) * 1000);
    int count = (int)strtol(at, &at, 10);
    double now = clock_gettime_nsec_np(CLOCK_UPTIME_RAW) / 1e9;
    Touch touches[8] = {0};
    count = count < 0 ? 0 : count > 8 ? 8 : count;
    number++;
    for (int i = 0; i < count; i++) {
        touches[i] = (Touch){.frame = number, .time = now, .id = i + 1, .state = 4, .finger = i + 1, .total = 1};
        touches[i].normalized.x = strtof(at, &at);
        touches[i].normalized.y = strtof(at, &at);
    }
    if (callback) callback(pad, touches, count, now, number);
}

static void serve(FILE *pipe) {
    char line[512], path[200];
    while (fgets(line, sizeof line, pipe)) {
        if (!strncmp(line, "wake", 4)) {
            dispatch_async(dispatch_get_main_queue(), ^{
                [NSWorkspace.sharedWorkspace.notificationCenter postNotificationName:NSWorkspaceDidWakeNotification object:NSWorkspace.sharedWorkspace];
            });
        } else if (sscanf(line, "done %199s", path) == 1) {
            fclose(fopen(path, "w"));
        } else {
            frame(line);
        }
    }
}

static CFMutableArrayRef list(void) {
    CFMutableArrayRef all = CFArrayCreateMutable(0, 1, &kCFTypeArrayCallBacks);
    CFArrayAppendValue(all, pad);
    return all;
}
static void enroll(void *device, Callback new) { callback = new; }
static void leave(void *device, Callback old) { callback = 0; }
static int start(void *device, int mode) { return 0; }
static int stop(void *device) { return 0; }

static void *find(void *handle, const char *name) {
    if (!strcmp(name, "MTDeviceCreateList")) return list;
    if (!strcmp(name, "MTRegisterContactFrameCallback")) return enroll;
    if (!strcmp(name, "MTUnregisterContactFrameCallback")) return leave;
    if (!strcmp(name, "MTDeviceStart")) return start;
    if (!strcmp(name, "MTDeviceStop")) return stop;
    return dlsym(handle, name);
}
__attribute__((used, section("__DATA,__interpose"))) static struct { void *new, *old; } swap = {find, dlsym};

__attribute__((constructor)) static void load(void) {
    pad = (void *)CFSTR("stand-in trackpad");
    const char *path = getenv("NITFIX_STAND_IN");
    if (!path) return;
    dispatch_async(dispatch_queue_create("stand-in", 0), ^{
        FILE *pipe = fopen(path, "r+");
        if (pipe) serve(pipe);
    });
}
