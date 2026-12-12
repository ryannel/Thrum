// Repository-only AppKit/WindowServer helper. No static private class references.
// The CGVirtualDisplay ABI is also used by Chromium's macOS display test helper.
//
// Modes:
//   screens | policy | screen ID NAME   read-only queries.
//   describe                            the shared display's descriptor, built but never created.
//   display LOCK-FD                     create the one shared display. Only the display host runs this,
//                                       passing its held single-instance lock (scripts/display_host.py),
//                                       after it has counted the creation in the boot's creation record.
//   counted LOCK-FD                     whether the creation record beside that lock counts a creation by
//                                       this process's parent; the display mode's own check, creating nothing.
//   lease OWNER FAULT LIMIT ANCESTORS   one lease's watchdog. Stdin is a socket on which the launcher
//                                       passes the host connection once the host grants a run area.
#import <AppKit/AppKit.h>
#import <ColorSync/ColorSync.h>
#import <CoreGraphics/CoreGraphics.h>
#import <IOKit/pwr_mgt/IOPMLib.h>
#import <sys/event.h>
#import <sys/file.h>
#import <sys/socket.h>
#import <sys/stat.h>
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
@property(readonly) unsigned int width, height;
@property(readonly) double refreshRate;
@end
@protocol VirtualDisplay
- (id)initWithDescriptor:(id)descriptor;
- (BOOL)applySettings:(id)settings;
- (CGDirectDisplayID)displayID;
@end

// The shared virtual display's one identity and one mode. macOS records a display by vendor,
// product and serial, so these never change: no argument, environment variable, fault, process
// ID, time or random value reaches them. This Mac knows the identity as
// C3BD1722-E9CE-4CD4-9ACC-4115902043E2.
static const unsigned int kVendor = 505, kProduct = 1, kSerial = 0x54480001;
static NSString *const kName = @"Thrum Shared Display";
// Four run areas of 1728x1117 points in a two-by-two grid, at 2x.
static const unsigned int kPointsWide = 3456, kPointsHigh = 2234, kRefresh = 60;

// Whether a lease holds kIOPMAssertionTypeNoDisplaySleep. Decided once by the
// WP9 measurement in tests/fixtures/platform-runtime-mac/lease-sleep-measurement.json.
static const BOOL kHoldsSleepAssertion = YES;
// Displays the host may create in one boot of the Mac; the same constant as CREATION_BUDGET in
// scripts/display_host.py. The display mode refuses a creation the host's record does not count.
static const NSUInteger kCreationBudget = 5;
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
static NSString *macOS(void) { return NSProcessInfo.processInfo.operatingSystemVersionString; }

static void configure_descriptor(id<DisplayDescriptor> descriptor) {
    descriptor.name = kName;
    descriptor.vendorID = kVendor;
    descriptor.productID = kProduct;
    descriptor.serialNum = kSerial;
    if ([(id)descriptor respondsToSelector:@selector(setSerialNumber:)]) descriptor.serialNumber = kSerial;
    descriptor.maxPixelsWide = kPointsWide * 2;
    descriptor.maxPixelsHigh = kPointsHigh * 2;
    descriptor.sizeInMillimeters = CGSizeMake(680, 440);
    descriptor.redPrimary = CGPointMake(.64, .33);
    descriptor.greenPrimary = CGPointMake(.30, .60);
    descriptor.bluePrimary = CGPointMake(.15, .06);
    descriptor.whitePoint = CGPointMake(.3127, .329);
}
static id configure_mode(Class modeClass) {
    return [(id<DisplayMode>)[modeClass alloc] initWithWidth:kPointsWide height:kPointsHigh refreshRate:kRefresh];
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
    // On EOF no new commands are admitted.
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
// Block, without polling, until the launcher closes its socket, the limit passes, the
// launching run is gone or the display host's connection closes. Returns the reason.
static NSString *await_end(int queue, int host, double deadline) {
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
        if (event.filter == EVFILT_READ && (int)event.ident == host) {
            // The host sends nothing unasked during a lease: its connection closing is the display's end.
            char bytes[256];
            ssize_t result = recv(host, bytes, sizeof(bytes), 0);
            if (result == 0 || (result < 0 && errno != EINTR && errno != EAGAIN)) return @"display_gone";
            continue;
        }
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
        if (event.filter != EVFILT_READ || (int)event.ident != STDIN_FILENO) continue;
        char byte;
        ssize_t result = read(STDIN_FILENO, &byte, 1);
        if (result == 0 || (result < 0 && errno != EINTR && errno != EAGAIN)) return YES;
    }
}
static int deferred(NSString *operation) {
    emit(@{@"result": @"deferred", @"operation": operation, @"macOS": macOS(),
           @"remedy": @"Rerun on a macOS build supporting CGVirtualDisplay or update the repository helper for this version."});
    return 75;
}

// Wait for the launcher to pass the host connection and its grant. Returns the
// connection, or -1 when the launcher closed the socket first.
static int receive_connection(void) {
    char data[4096];
    union {
        struct cmsghdr header;
        char space[CMSG_SPACE(sizeof(int))];
    } control;
    for (;;) {
        struct iovec io = {data, sizeof(data)};
        struct msghdr message = {0};
        message.msg_iov = &io;
        message.msg_iovlen = 1;
        message.msg_control = control.space;
        message.msg_controllen = sizeof(control.space);
        ssize_t got = recvmsg(STDIN_FILENO, &message, 0);
        if (got < 0 && errno == EINTR) continue;
        if (got <= 0) return -1;
        for (struct cmsghdr *header = CMSG_FIRSTHDR(&message); header; header = CMSG_NXTHDR(&message, header)) {
            if (header->cmsg_level == SOL_SOCKET && header->cmsg_type == SCM_RIGHTS) {
                int fd;
                memcpy(&fd, CMSG_DATA(header), sizeof(fd));
                return fd;
            }
        }
    }
}
static BOOL send_line(int fd, NSDictionary *row) {
    NSMutableData *data = [[NSJSONSerialization dataWithJSONObject:row options:0 error:NULL] mutableCopy];
    [data appendBytes:"\n" length:1];
    const char *bytes = data.bytes;
    size_t left = data.length;
    while (left) {
        ssize_t sent = send(fd, bytes, left, 0);
        if (sent < 0 && errno == EINTR) continue;
        if (sent <= 0) return NO;
        bytes += sent;
        left -= (size_t)sent;
    }
    return YES;
}
static int lease(int argc, char **argv) {
    // lease owner fault limit-seconds ancestors(pid:sec:usec,...)
    if (argc != 6) return 64;
    pid_t owner = atoi(argv[2]);
    NSString *fault = @(argv[3]);
    double limit = strtod(argv[4], NULL);
    if (owner <= 1 || getpgid(owner) != owner || getpgrp() == owner) return 64;
    if (!(limit > 0)) return 64;
    // A simulated fault is answered here, before the host is asked, so it never touches the display.
    if ([fault isEqualToString:@"api"]) return deferred(@"resolve CGVirtualDisplay API");
    if ([fault isEqualToString:@"mode"]) return deferred(@"applySettings");
    if (fault.length) return deferred([@"simulated fault " stringByAppendingString:fault]);
    // A killed launcher may also close the reader of stdout. Keep cleaning up.
    signal(SIGPIPE, SIG_IGN);
    emit(@{@"result": @"waiting", @"helper_pid": @(getpid())});
    int host = receive_connection();
    if (host < 0) return 0;  // The launcher stopped waiting before any grant.
    // The limit counts from the grant.
    double deadline = wall() + limit;
    int queue = kqueue();
    if (queue < 0) return 64;
    struct kevent inputs[2];
    EV_SET(&inputs[0], STDIN_FILENO, EVFILT_READ, EV_ADD, 0, 0, NULL);
    EV_SET(&inputs[1], host, EVFILT_READ, EV_ADD, 0, 0, NULL);
    if (kevent(queue, inputs, 2, NULL, 0, NULL) != 0) return 64;
    BOOL runAlive = watch_run(queue, argv[5]);
    if (kHoldsSleepAssertion) {
        // Process exit removes this assertion even when the launcher was killed.
        IOPMAssertionID awake;
        IOPMAssertionCreateWithName(kIOPMAssertionTypeNoDisplaySleep, kIOPMAssertionLevelOn,
                                   CFSTR("Thrum shared display lease"), &awake);
    }
    emit(@{@"result": @"ready", @"helper_pid": @(getpid()), @"limit_seconds": @(limit),
           @"refresh_timing": @"simulated", @"sleep_assertion": @(kHoldsSleepAssertion)});

    // Blocking on kqueue does not hold a WindowServer resource lock or poll.
    NSString *reason = runAlive ? await_end(queue, host, deadline) : @"run_gone";
    BOOL forced = ![reason isEqualToString:@"launcher"];
    if (forced) {
        // The helper ended the lease. Tell the launcher, which may be stopped or
        // orphaned, and let it stop its command and report while the run drains.
        emit(@{@"result": @"ending", @"reason": reason});
        kill(owner, SIGCONT);
        kill(owner, SIGTERM);
    }
    BOOL drained = drain(owner);
    // Release, then close: the host frees the area once this connection is closed and the
    // run's processes are gone. A connection that closes without the release is a lost hold.
    if (![reason isEqualToString:@"display_gone"]) send_line(host, @{@"op": @"release", @"drained": @(drained)});
    close(host);
    emit(@{@"result": drained ? @"drained" : @"cleanup_failed", @"drained": @(drained), @"reason": reason});
    if (forced && !pipe_closed_within(queue, kLauncherGrace)) {
        // A launcher that does not finish its report in time cannot hold the lease.
        kill(owner, SIGKILL);
    }
    return drained ? 0 : 1;
}

static NSString *uuid_of(CGDirectDisplayID displayID) {
    CFUUIDRef value = CGDisplayCreateUUIDFromDisplayID(displayID);
    if (!value) return @"";
    NSString *text = CFBridgingRelease(CFUUIDCreateString(NULL, value));
    CFRelease(value);
    return text;
}

// Whether the host's creation record, beside its lock, counts this creation: written for this boot
// of the Mac, within the budget, its last entry made by this process's parent, the host. Returns nil
// when it does, or why not.
static NSString *counted_creation(int lock) {
    char lockPath[MAXPATHLEN];
    if (fcntl(lock, F_GETPATH, lockPath) != 0) return @"the lock's path is unknown";
    NSString *path = @(lockPath);
    if (![path.lastPathComponent isEqualToString:@"display.lock"]) return @"not the display host's lock";
    NSString *recordPath = [path.stringByDeletingLastPathComponent stringByAppendingPathComponent:@"creations.json"];
    NSData *data = [NSData dataWithContentsOfFile:recordPath];
    if (!data) return [@"no record at " stringByAppendingString:recordPath];
    id record = [NSJSONSerialization JSONObjectWithData:data options:0 error:nil];
    if (![record isKindOfClass:NSDictionary.class]) return @"the record cannot be read";
    // The boot session UUID names this boot; the boot time drifts within a boot as the clock is corrected.
    char boot[64] = {0};
    size_t size = sizeof(boot) - 1;
    if (sysctlbyname("kern.bootsessionuuid", boot, &size, NULL, 0) != 0) return @"the boot is unknown";
    if (![record[@"boot"] isEqual:@(boot)]) return @"the record is for another boot";
    NSArray *creations = record[@"creations"];
    if (![creations isKindOfClass:NSArray.class] || creations.count == 0) return @"the record counts no creation";
    if (creations.count > kCreationBudget) return @"the boot's creation budget is spent";
    NSDictionary *last = creations.lastObject;
    if (![last isKindOfClass:NSDictionary.class] || [last[@"host_pid"] intValue] != getppid())
        return @"the last creation was not counted by this display host";
    return nil;
}

// Create the shared display for the display host, hold it until the host closes stdin, then remove it.
static int display(int argc, char **argv) {
    if (argc != 3) return 64;
    // Only the holder of the host's single-instance lock may create the display. The lock
    // is shared with this process through the inherited descriptor, so it stays held until
    // the display is gone, and no new host can start while it is removed.
    int lock = atoi(argv[2]);
    struct stat info;
    if (lock < 3 || fstat(lock, &info) != 0 || !S_ISREG(info.st_mode) || flock(lock, LOCK_EX | LOCK_NB) != 0) {
        fprintf(stderr, "virtual-display display: only the display host, holding its lock, creates the display\n");
        return 64;
    }
    NSString *uncounted = counted_creation(lock);
    if (uncounted) {
        fprintf(stderr, "virtual-display display: the creation record does not count this creation (%s)\n",
                uncounted.UTF8String);
        return 64;
    }
    signal(SIGPIPE, SIG_IGN);
    [NSApplication.sharedApplication setActivationPolicy:NSApplicationActivationPolicyProhibited];
    Class descriptorClass = NSClassFromString(@"CGVirtualDisplayDescriptor");
    Class settingsClass = NSClassFromString(@"CGVirtualDisplaySettings");
    Class modeClass = NSClassFromString(@"CGVirtualDisplayMode");
    Class displayClass = NSClassFromString(@"CGVirtualDisplay");
    if (!descriptorClass || !settingsClass || !modeClass || !displayClass)
        return deferred(@"resolve CGVirtualDisplay API");

    __attribute__((objc_precise_lifetime)) id<VirtualDisplay> shared = nil;
    CGDirectDisplayID displayID = 0;
    NSString *operation = @"configure CGVirtualDisplayDescriptor";
    @try {
        id<DisplayDescriptor> descriptor = [descriptorClass new];
        [descriptor setDispatchQueue:dispatch_get_global_queue(QOS_CLASS_USER_INITIATED, 0)];
        configure_descriptor(descriptor);
        operation = @"initWithDescriptor";
        shared = [(id<VirtualDisplay>)[displayClass alloc] initWithDescriptor:descriptor];
        if (!shared) return deferred(operation);
        displayID = [shared displayID];
        operation = @"applySettings";
        id<DisplaySettings> settings = [settingsClass new];
        settings.hiDPI = 1;
        id mode = configure_mode(modeClass);
        if (mode) {
            settings.modes = @[mode];
            if ([shared applySettings:settings]) operation = nil;
        }
    } @catch (NSException *exception) {
        fprintf(stderr, "%s: %s\n", operation.UTF8String, exception.reason.UTF8String);
    }
    if (!operation) {
        double deadline = now() + 8;
        operation = @"wait for extended CoreGraphics display";
        while (now() < deadline) {
            if (CGDisplayIsActive(displayID) == 1 && CGDisplayIsInMirrorSet(displayID) == 0 &&
                CGMainDisplayID() != displayID && CGDisplayPixelsWide(displayID) == kPointsWide) {
                operation = nil;
                break;
            }
            pump();
        }
    }
    if (operation) {
        NSDictionary *seen = @{@"points": @[@(CGDisplayPixelsWide(displayID)), @(CGDisplayPixelsHigh(displayID))]};
        shared = nil;
        emit(@{@"result": @"deferred", @"operation": operation, @"display_id": @(displayID), @"macOS": macOS(),
               @"observed": seen,
               @"remedy": @"Rerun on a macOS build supporting CGVirtualDisplay or update the repository helper for this version."});
        return 75;
    }
    emit(@{@"result": @"ready", @"display_id": @(displayID), @"uuid": uuid_of(displayID), @"name": kName,
           @"points": @[@(kPointsWide), @(kPointsHigh)], @"refresh_hz": @(kRefresh), @"display_pid": @(getpid())});
    // The host writes nothing; only end of input (the host's exit or death) ends the display.
    for (;;) {
        char byte;
        ssize_t got = read(STDIN_FILENO, &byte, 1);
        if (got == 0 || (got < 0 && errno != EINTR && errno != EAGAIN)) break;
    }
    shared = nil;
    // Exit also closes the CoreGraphics connection. On some macOS builds
    // removal is visible to other clients only after that connection closes.
    return 0;
}

static int describe(void) {
    Class descriptorClass = NSClassFromString(@"CGVirtualDisplayDescriptor");
    Class settingsClass = NSClassFromString(@"CGVirtualDisplaySettings");
    Class modeClass = NSClassFromString(@"CGVirtualDisplayMode");
    if (!descriptorClass || !settingsClass || !modeClass) return deferred(@"resolve CGVirtualDisplay API");
    // The same configuration the display mode applies, on objects that create no display.
    id<DisplayDescriptor> descriptor = [descriptorClass new];
    configure_descriptor(descriptor);
    id<DisplayMode> mode = configure_mode(modeClass);
    emit(@{@"name": descriptor.name, @"vendor": @(descriptor.vendorID), @"product": @(descriptor.productID),
           @"serial": @(descriptor.serialNum), @"max_pixels": @[@(descriptor.maxPixelsWide), @(descriptor.maxPixelsHigh)],
           @"mode": @[@(mode.width), @(mode.height), @(mode.refreshRate)], @"hidpi": @1});
    return 0;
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
        if (argc == 2 && strcmp(argv[1], "describe") == 0) return describe();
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
        if (argc == 3 && strcmp(argv[1], "counted") == 0) {
            NSString *uncounted = counted_creation(atoi(argv[2]));
            emit(uncounted ? @{@"counted": @NO, @"why": uncounted} : @{@"counted": @YES});
            return uncounted ? 1 : 0;
        }
        if (argc >= 2 && strcmp(argv[1], "display") == 0) return display(argc, argv);
        if (argc >= 2 && strcmp(argv[1], "lease") == 0) return lease(argc, argv);
        return 64;
    }
}
