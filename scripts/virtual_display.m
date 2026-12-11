// Repository-only AppKit/WindowServer helper. No static private class references.
// The CGVirtualDisplay ABI is also used by Chromium's macOS display test helper.
#import <AppKit/AppKit.h>
#import <CoreGraphics/CoreGraphics.h>
#import <IOKit/pwr_mgt/IOPMLib.h>
#import <sys/event.h>
#import <sys/sysctl.h>
#import <sys/proc.h>
#import <time.h>
#import <signal.h>
#import <unistd.h>

@protocol DisplayDescriptor
@property NSString *name;
@property unsigned int vendorID, productID, serialNum, serialNumber, maxPixelsWide, maxPixelsHigh;
@property CGSize sizeInMillimeters;
@property CGPoint redPrimary, greenPrimary, bluePrimary, whitePoint;
- (void)setDispatchQueue:(dispatch_queue_t)queue;
@end
@protocol DisplaySettings
@property NSArray *modes;
@property unsigned int hiDPI;
@end
@protocol DisplayMode
- (id)initWithWidth:(unsigned int)width height:(unsigned int)height refreshRate:(double)hz;
@end
@protocol VirtualDisplay
- (id)initWithDescriptor:(id)descriptor;
- (BOOL)applySettings:(id)settings;
- (CGDirectDisplayID)displayID;
@end

// Whether a lease holds kIOPMAssertionTypeNoDisplaySleep. Decided once by the
// WP9 measurement in tests/fixtures/platform-runtime-mac/lease-sleep-measurement.json.
static const BOOL kHoldsSleepAssertion = YES;
// How long a forced end waits for the launcher to close the pipe before killing it.
static const double kLauncherGrace = 10;

static double now(void) { return NSProcessInfo.processInfo.systemUptime; }
// Includes time asleep, so a lease limit is wall time, not awake time.
static double wall(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return ts.tv_sec + ts.tv_nsec / 1e9;
}
static void pump(void) {
    [NSRunLoop.currentRunLoop runUntilDate:[NSDate dateWithTimeIntervalSinceNow:.025]];
}
static void emit(NSDictionary *row) {
    NSData *data = [NSJSONSerialization dataWithJSONObject:row options:NSJSONWritingSortedKeys error:NULL];
    fwrite(data.bytes, 1, data.length, stdout);
    puts("");
    fflush(stdout);
}
static NSArray<NSNumber *> *members(pid_t owner) {
    int mib[] = {CTL_KERN, KERN_PROC, KERN_PROC_PGRP, owner};
    for (int attempt = 0; attempt < 4; attempt++) {
        size_t size = 0;
        if (sysctl(mib, 4, NULL, &size, NULL, 0) != 0) break;
        // Leave room for forks between the size query and the read.
        size += 32 * sizeof(struct kinfo_proc);
        NSMutableData *data = [NSMutableData dataWithLength:size];
        if (sysctl(mib, 4, data.mutableBytes, &size, NULL, 0) != 0) {
            if (errno == ENOMEM) continue;
            break;
        }
        const struct kinfo_proc *entries = data.bytes;
        NSMutableArray *result = [NSMutableArray array];
        for (size_t i = 0; i < size / sizeof(*entries); ++i) {
            pid_t pid = entries[i].kp_proc.p_pid;
            if (pid != owner && entries[i].kp_proc.p_stat != SZOMB) [result addObject:@(pid)];
        }
        return result;
    }
    return nil;
}
static BOOL drain(pid_t owner) {
    // The launcher alone holds the pipe. On EOF no new commands are admitted.
    // Match by process group, not title, display index, or the owner's other apps.
    double start = now();
    NSMutableSet *owned = [NSMutableSet set];
    while (now() - start < 8) {
        NSArray<NSNumber *> *live = members(owner);
        if (!live) return NO;
        [owned addObjectsFromArray:live];
        if (live.count == 0) {
            CFArrayRef list = CGWindowListCopyWindowInfo(kCGWindowListOptionAll |
                                                       kCGWindowListExcludeDesktopElements, kCGNullWindowID);
            NSArray *windows = CFBridgingRelease(list);
            BOOL present = NO;
            for (NSDictionary *window in windows) {
                if ([owned containsObject:window[(__bridge NSString *)kCGWindowOwnerPID]]) {
                    present = YES;
                    break;
                }
            }
            if (windows && !present) return YES;
        }
        for (NSNumber *number in live) {
            pid_t pid = number.intValue;
            if (getpgid(pid) == owner) kill(pid, now() - start < .5 ? SIGTERM : SIGKILL);
        }
        pump();
    }
    return NO;
}
// A process is identified by its ID and start time, so a reused ID never matches.
// sysctl, unlike proc_pidinfo, also describes other users' processes, such as login.
static BOOL same_process(pid_t pid, unsigned long long sec, unsigned long long usec) {
    struct kinfo_proc info;
    size_t size = sizeof(info);
    int mib[] = {CTL_KERN, KERN_PROC, KERN_PROC_PID, pid};
    if (sysctl(mib, 4, &info, &size, NULL, 0) != 0 || size != sizeof(info)) return NO;
    return (unsigned long long)info.kp_proc.p_starttime.tv_sec == sec &&
           (unsigned long long)info.kp_proc.p_starttime.tv_usec == usec && info.kp_proc.p_stat != SZOMB;
}
// Register an exit watch on each ancestor of the launching run. Returns NO when
// one is already gone or is no longer the recorded process.
static BOOL watch_run(int queue, const char *spec) {
    NSArray<NSString *> *entries = [@(spec) componentsSeparatedByString:@","];
    for (NSString *entry in entries) {
        if (!entry.length) continue;
        NSArray<NSString *> *parts = [entry componentsSeparatedByString:@":"];
        if (parts.count != 3) return NO;
        pid_t pid = parts[0].intValue;
        unsigned long long sec = strtoull(parts[1].UTF8String, NULL, 10);
        unsigned long long usec = strtoull(parts[2].UTF8String, NULL, 10);
        if (pid <= 1) return NO;
        struct kevent change;
        EV_SET(&change, pid, EVFILT_PROC, EV_ADD | EV_ONESHOT, NOTE_EXIT, 0, NULL);
        if (kevent(queue, &change, 1, NULL, 0, NULL) != 0) return NO;
        // Check identity after the watch exists, so an exit between the two is still seen.
        if (!same_process(pid, sec, usec)) return NO;
    }
    return YES;
}
// Block, without polling, until the launcher closes the pipe, the limit passes or
// the launching run is gone. Returns the reason.
static NSString *await_end(int queue, double deadline) {
    for (;;) {
        double remaining = deadline - wall();
        if (remaining <= 0) return @"limit";
        // Recheck the wall deadline at least once a minute, because kevent's
        // timeout does not advance while the Mac sleeps.
        double wait = remaining < 60 ? remaining : 60;
        struct timespec timeout = {(time_t)wait, (long)((wait - (time_t)wait) * 1e9)};
        struct kevent event;
        int count = kevent(queue, NULL, 0, &event, 1, &timeout);
        if (count < 0) {
            if (errno == EINTR) continue;
            return @"launcher";
        }
        if (count == 0) continue;
        if (event.filter == EVFILT_PROC) return @"run_gone";
        if (event.filter == EVFILT_READ) {
            char byte;
            ssize_t result = read(STDIN_FILENO, &byte, 1);
            if (result == 0 || (result < 0 && errno != EINTR && errno != EAGAIN)) return @"launcher";
        }
    }
}
static BOOL pipe_closed_within(int queue, double seconds) {
    double end = now() + seconds;
    for (;;) {
        double remaining = end - now();
        if (remaining <= 0) return NO;
        struct timespec timeout = {(time_t)remaining, (long)((remaining - (time_t)remaining) * 1e9)};
        struct kevent event;
        int count = kevent(queue, NULL, 0, &event, 1, &timeout);
        if (count < 0 && errno == EINTR) continue;
        if (count <= 0) return NO;
        if (event.filter != EVFILT_READ) continue;
        char byte;
        ssize_t result = read(STDIN_FILENO, &byte, 1);
        if (result == 0 || (result < 0 && errno != EINTR && errno != EAGAIN)) return YES;
    }
}
static int deferred(NSString *operation, CGDirectDisplayID displayID) {
    emit(@{@"result": @"deferred", @"operation": operation, @"display_id": @(displayID),
           @"macOS": NSProcessInfo.processInfo.operatingSystemVersionString,
           @"remedy": @"Rerun on a macOS build supporting CGVirtualDisplay or update the repository helper for this version."});
    return 75;
}

int main(int argc, char **argv) {
    @autoreleasepool {
        if (argc == 2 && strcmp(argv[1], "screens") == 0) {
            [NSApplication.sharedApplication setActivationPolicy:NSApplicationActivationPolicyProhibited];
            NSMutableArray *rows = [NSMutableArray array];
            for (NSScreen *screen in NSScreen.screens) {
                NSNumber *number = screen.deviceDescription[@"NSScreenNumber"];
                CGDirectDisplayID displayID = number.unsignedIntValue;
                [rows addObject:@{
                    @"id": @(displayID),
                    @"name": screen.localizedName ?: @"",
                    @"builtin": @(CGDisplayIsBuiltin(displayID) == 1),
                    @"main": @(CGMainDisplayID() == displayID)
                }];
            }
            emit(@{@"screens": rows});
            return 0;
        }
        if (argc == 2 && strcmp(argv[1], "policy") == 0) {
            emit(@{@"sleep_assertion": @(kHoldsSleepAssertion)});
            return 0;
        }
        if (argc == 4 && strcmp(argv[1], "screen") == 0) {
            CGDirectDisplayID expected = (CGDirectDisplayID)strtoul(argv[2], NULL, 10);
            [NSApplication.sharedApplication setActivationPolicy:NSApplicationActivationPolicyProhibited];
            for (NSScreen *screen in NSScreen.screens) {
                NSNumber *number = screen.deviceDescription[@"NSScreenNumber"];
                if (number.unsignedIntValue == expected && [screen.localizedName isEqualToString:@(argv[3])])
                    return 0;
            }
            return 1;
        }
        // owner name fault scale limit-seconds ancestors(pid:sec:usec,...)
        if (argc != 7 || (strcmp(argv[4], "1") && strcmp(argv[4], "2"))) return 64;
        BOOL hiDPI = !strcmp(argv[4], "2");
        pid_t owner = atoi(argv[1]);
        double limit = strtod(argv[5], NULL);
        if (owner <= 1 || getpgid(owner) != owner || getpgrp() == owner) return 64;
        if (!(limit > 0)) return 64;
        // The limit counts from lease entry, before allocation.
        double deadline = wall() + limit;
        int queue = kqueue();
        if (queue < 0) return 64;
        struct kevent input;
        EV_SET(&input, STDIN_FILENO, EVFILT_READ, EV_ADD, 0, 0, NULL);
        if (kevent(queue, &input, 1, NULL, 0, NULL) != 0) return 64;
        BOOL runAlive = watch_run(queue, argv[6]);
        // A killed launcher may also close the reader of stdout. Keep cleaning up.
        signal(SIGPIPE, SIG_IGN);
        NSString *name = @(argv[2]);
        NSString *fault = @(argv[3]);
        [NSApplication.sharedApplication setActivationPolicy:NSApplicationActivationPolicyProhibited];
        Class descriptorClass = NSClassFromString(@"CGVirtualDisplayDescriptor");
        Class settingsClass = NSClassFromString(@"CGVirtualDisplaySettings");
        Class modeClass = NSClassFromString(@"CGVirtualDisplayMode");
        Class displayClass = NSClassFromString(@"CGVirtualDisplay");
        if ([fault isEqualToString:@"api"] || !descriptorClass || !settingsClass || !modeClass || !displayClass)
            return deferred(@"resolve CGVirtualDisplay API", 0);

        __attribute__((objc_precise_lifetime)) id<VirtualDisplay> display = nil;
        CGDirectDisplayID displayID = 0;
        NSString *operation = @"configure CGVirtualDisplayDescriptor";
        @try {
            id<DisplayDescriptor> descriptor = [descriptorClass new];
            [descriptor setDispatchQueue:dispatch_get_global_queue(QOS_CLASS_USER_INITIATED, 0)];
            descriptor.name = name;
            descriptor.vendorID = 505;
            descriptor.productID = 1;
            descriptor.serialNum = (unsigned int)getpid();
            if ([(id)descriptor respondsToSelector:@selector(setSerialNumber:)])
                descriptor.serialNumber = descriptor.serialNum;
            descriptor.maxPixelsWide = hiDPI ? 3456 : 1280;
            descriptor.maxPixelsHigh = hiDPI ? 2234 : 720;
            descriptor.sizeInMillimeters = CGSizeMake(340, 210);
            descriptor.redPrimary = CGPointMake(.64, .33);
            descriptor.greenPrimary = CGPointMake(.30, .60);
            descriptor.bluePrimary = CGPointMake(.15, .06);
            descriptor.whitePoint = CGPointMake(.3127, .329);
            operation = @"initWithDescriptor";
            display = [(id<VirtualDisplay>)[displayClass alloc] initWithDescriptor:descriptor];
            if (!display) return deferred(operation, 0);
            displayID = [display displayID];
            operation = @"applySettings";
            id<DisplaySettings> settings = [settingsClass new];
            settings.hiDPI = hiDPI;
            id mode = [(id<DisplayMode>)[modeClass alloc] initWithWidth:hiDPI ? 1728 : 1280
                                                               height:hiDPI ? 1117 : 720 refreshRate:60];
            if (mode && ![fault isEqualToString:@"mode"]) {
                settings.modes = @[mode];
                if ([display applySettings:settings]) operation = nil;
            }
        } @catch (NSException *exception) {
            fprintf(stderr, "%s: %s\n", operation.UTF8String, exception.reason.UTF8String);
        }
        if (!operation) {
            double deadline = now() + 8;
            operation = @"wait for extended CoreGraphics display";
            while (now() < deadline) {
                if (CGDisplayIsActive(displayID) == 1 && CGDisplayIsInMirrorSet(displayID) == 0 &&
                    CGMainDisplayID() != displayID) {
                    operation = nil;
                    break;
                }
                pump();
            }
        }
        if (operation) {
            display = nil;
            return deferred(operation, displayID);
        }
        if (kHoldsSleepAssertion) {
            // Process exit removes this assertion even when the launcher was killed.
            IOPMAssertionID awake;
            IOPMAssertionCreateWithName(kIOPMAssertionTypeNoDisplaySleep, kIOPMAssertionLevelOn,
                                       CFSTR("Thrum temporary display"), &awake);
        }
        emit(@{@"result": @"ready", @"name": name, @"display_id": @(displayID), @"helper_pid": @(getpid()),
               @"refresh_hz": @60, @"refresh_timing": @"simulated", @"limit_seconds": @(limit),
               @"sleep_assertion": @(kHoldsSleepAssertion)});

        // Blocking on kqueue does not hold a WindowServer resource lock or poll.
        // No child inherits the pipe's write end. SIGKILL on the launcher also yields EOF.
        NSString *reason = runAlive ? await_end(queue, deadline) : @"run_gone";
        BOOL forced = ![reason isEqualToString:@"launcher"];
        if (forced) {
            // The helper ended the lease. Tell the launcher, which may be stopped or
            // orphaned, and let it stop its command and report while the run drains.
            emit(@{@"result": @"ending", @"reason": reason, @"display_id": @(displayID)});
            kill(owner, SIGCONT);
            kill(owner, SIGTERM);
        }
        BOOL drained = drain(owner);
        if (drained) {
            // Give an independent observer a bounded opportunity to see WindowServer
            // acknowledge the empty display before it is unplugged.
            usleep(300000);
        }
        display = nil;
        emit(@{@"result": drained ? @"drained" : @"cleanup_failed",
               @"display_id": @(displayID), @"drained": @(drained), @"reason": reason});
        if (forced && !pipe_closed_within(queue, kLauncherGrace)) {
            // A launcher that does not finish its report in time cannot hold the lease.
            kill(owner, SIGKILL);
        }
        // Exit also closes the CoreGraphics connection. On some macOS builds
        // removal is visible to other clients only after that connection closes.
        return drained ? 0 : 1;
    }
}
