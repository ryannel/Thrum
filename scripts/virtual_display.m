// Repository-only AppKit/WindowServer helper. No static private class references.
// The CGVirtualDisplay ABI is also used by Chromium's macOS display test helper.
#import <AppKit/AppKit.h>
#import <CoreGraphics/CoreGraphics.h>
#import <IOKit/pwr_mgt/IOPMLib.h>
#import <sys/sysctl.h>
#import <sys/proc.h>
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

static double now(void) { return NSProcessInfo.processInfo.systemUptime; }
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
        if (argc != 5 || (strcmp(argv[4], "1") && strcmp(argv[4], "2"))) return 64;
        BOOL hiDPI = !strcmp(argv[4], "2");
        pid_t owner = atoi(argv[1]);
        if (owner <= 1 || getpgid(owner) != owner || getpgrp() == owner) return 64;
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
        // Process exit removes this assertion even when the launcher was killed.
        IOPMAssertionID awake;
        IOPMAssertionCreateWithName(kIOPMAssertionTypeNoDisplaySleep, kIOPMAssertionLevelOn,
                                   CFSTR("Thrum temporary display"), &awake);
        emit(@{@"result": @"ready", @"name": name, @"display_id": @(displayID), @"helper_pid": @(getpid()),
               @"refresh_hz": @60, @"refresh_timing": @"simulated"});

        // Blocking on the pipe does not hold a WindowServer resource lock.
        // No child inherits the write end. SIGKILL on the launcher also yields EOF.
        char byte;
        ssize_t readResult;
        do { readResult = read(STDIN_FILENO, &byte, 1); } while (readResult > 0 || (readResult < 0 && errno == EINTR));
        BOOL drained = drain(owner);
        if (drained) {
            // Give an independent observer a bounded opportunity to see WindowServer
            // acknowledge the empty display before it is unplugged.
            usleep(300000);
        }
        display = nil;
            emit(@{@"result": drained ? @"drained" : @"cleanup_failed",
               @"display_id": @(displayID), @"drained": @(drained)});
        // Exit also closes the CoreGraphics connection. On some macOS builds
        // removal is visible to other clients only after that connection closes.
        return drained ? 0 : 1;
    }
}
