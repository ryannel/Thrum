#import <AVFAudio/AVFAudio.h>
#import <UIKit/UIKit.h>

extern void audio_start(const char *);
extern void audio_background(void);
extern void audio_foreground(void);

// Post observer inputs from the proof app, on the same UIKit thread as lifecycle calls.
void probe_interruption(int ended) {
    AVAudioSessionInterruptionType type = ended
        ? AVAudioSessionInterruptionTypeEnded : AVAudioSessionInterruptionTypeBegan;
    [NSNotificationCenter.defaultCenter postNotificationName:AVAudioSessionInterruptionNotification
        object:AVAudioSession.sharedInstance userInfo:@{AVAudioSessionInterruptionTypeKey: @(type)}];
}

void probe_reset(void) {
    [NSNotificationCenter.defaultCenter postNotificationName:AVAudioSessionMediaServicesWereResetNotification
        object:AVAudioSession.sharedInstance];
}

void probe_media_services_lost(void) {
    [NSNotificationCenter.defaultCenter postNotificationName:AVAudioSessionMediaServicesWereLostNotification
        object:AVAudioSession.sharedInstance];
}

@interface ProbeScene : UIResponder <UIWindowSceneDelegate>
@property (strong, nonatomic) UIWindow *window;
@end

@implementation ProbeScene
- (void)scene:(UIScene *)scene willConnectToSession:(UISceneSession *)session options:(UISceneConnectionOptions *)options {
    self.window = [[UIWindow alloc] initWithWindowScene:(UIWindowScene *) scene];
    self.window.rootViewController = [UIViewController new];
    self.window.rootViewController.view.backgroundColor = UIColor.systemBackgroundColor;
    [self.window makeKeyAndVisible];
}
- (void)sceneDidBecomeActive:(UIScene *)scene {
    static BOOL started = NO;
    if (!started) {
        started = YES;
        dispatch_async(dispatch_get_main_queue(), ^{
            NSString *root = [NSHomeDirectory() stringByAppendingPathComponent:@"Documents"];
            [[NSFileManager defaultManager] createDirectoryAtPath:root withIntermediateDirectories:YES attributes:nil error:nil];
            audio_start(root.fileSystemRepresentation);
        });
    } else {
        audio_foreground();
    }
}
- (void)sceneDidEnterBackground:(UIScene *)scene {
    audio_background();
}
@end

@interface ProbeApp : UIResponder <UIApplicationDelegate>
@end

@implementation ProbeApp
- (UISceneConfiguration *)application:(UIApplication *)application
           configurationForConnectingSceneSession:(UISceneSession *)session
                                           options:(UISceneConnectionOptions *)options {
    UISceneConfiguration *config = [[UISceneConfiguration alloc] initWithName:@"Audio proof" sessionRole:session.role];
    config.delegateClass = [ProbeScene class];
    return config;
}
@end

int main(int argc, char **argv) {
    @autoreleasepool {
        return UIApplicationMain(argc, argv, nil, NSStringFromClass([ProbeApp class]));
    }
}
