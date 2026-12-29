// Application-owned views only. No window activation, key monitoring or
// first-responder changes. Media is resolved to a local file before playback.
#import <AppKit/AppKit.h>
#import <AVFoundation/AVFoundation.h>
#import <AVKit/AVKit.h>
#import <UserNotifications/UserNotifications.h>

static NSURL *localURL(const char *path) {
    NSString *file = [NSString stringWithUTF8String:path];
    if (!file.isAbsolutePath) return nil;
    return [NSURL fileURLWithPath:file];
}

// Local file metadata/thumbnail work runs on a worker, never the UI thread.
bool rune_media_info(const char *path, uint32_t *out, const char *cover) {
    @autoreleasepool {
        NSURL *url = localURL(path);
        if (!url) return false;
        AVURLAsset *asset = [AVURLAsset URLAssetWithURL:url options:@{AVURLAssetPreferPreciseDurationAndTimingKey:@YES}];
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wdeprecated-declarations"
        double seconds = CMTimeGetSeconds(asset.duration);
        if (!isfinite(seconds) || seconds <= 0 || seconds * 1000 > UINT32_MAX) return false;
        out[0] = (uint32_t)llround(seconds * 1000);
        AVAssetTrack *video = [asset tracksWithMediaType:AVMediaTypeVideo].firstObject;
        if (!video) return [asset tracksWithMediaType:AVMediaTypeAudio].count > 0;
        CGSize size = CGSizeApplyAffineTransform(video.naturalSize, video.preferredTransform);
        out[1] = (uint32_t)fabs(size.width);
        out[2] = (uint32_t)fabs(size.height);
        if (cover) {
            AVAssetImageGenerator *generator = [AVAssetImageGenerator assetImageGeneratorWithAsset:asset];
            generator.appliesPreferredTrackTransform = YES;
            generator.maximumSize = CGSizeMake(720, 480);
            CGImageRef image = [generator copyCGImageAtTime:kCMTimeZero actualTime:NULL error:NULL];
            if (image) {
                NSBitmapImageRep *bitmap = [[NSBitmapImageRep alloc] initWithCGImage:image];
                CGImageRelease(image);
                NSData *png = [bitmap representationUsingType:NSBitmapImageFileTypePNG properties:@{}];
                [png writeToURL:localURL(cover) atomically:YES];
            }
        }
#pragma clang diagnostic pop
        return true;
    }
}

@interface RunePlayback : NSObject
@property(nonatomic,strong) AVPlayer *player;
@property(nonatomic,strong) AVPlayerView *view;
@end
@implementation RunePlayback
@end

void *rune_player_new(const char *path, bool video) {
    @autoreleasepool {
        NSURL *url = localURL(path);
        if (!url || ![NSThread isMainThread]) return NULL;
        RunePlayback *session = [RunePlayback new];
        session.player = [AVPlayer playerWithURL:url];
        if (!session.player) return NULL;
        if (video) {
            session.view = [[AVPlayerView alloc] initWithFrame:NSZeroRect];
            session.view.controlsStyle = AVPlayerViewControlsStyleInline;
            session.view.player = session.player;
            session.view.showsFullScreenToggleButton = NO;
        }
        [session.player play];
        return (__bridge_retained void *)session;
    }
}

void rune_player_place(void *ptr, void *parent, double x, double y, double w, double h) {
    RunePlayback *session = (__bridge RunePlayback *)ptr;
    NSView *host = (__bridge NSView *)parent;
    if (!session.view || !host) return;
    if (session.view.superview != host) [host addSubview:session.view];
    session.view.frame = NSMakeRect(x, host.isFlipped ? y : NSHeight(host.bounds) - y - h, w, h);
}

// -1 = failed, 0 = preparing, 1 = playing/paused, 2 = at end.
int rune_player_status(void *ptr) {
    AVPlayer *player = ((__bridge RunePlayback *)ptr).player;
    AVPlayerItem *item = player.currentItem;
    if (player.status == AVPlayerStatusFailed || item.status == AVPlayerItemStatusFailed) return -1;
    if (item.status != AVPlayerItemStatusReadyToPlay) return 0;
    double end = CMTimeGetSeconds(item.duration);
    if (isfinite(end) && player.rate == 0 && CMTimeGetSeconds(item.currentTime) >= end - 0.02) return 2;
    return 1;
}

void rune_player_release(void *ptr) {
    RunePlayback *session = (__bridge_transfer RunePlayback *)ptr;
    [session.player pause];
    session.view.player = nil;
    [session.view removeFromSuperview];
    [session.player replaceCurrentItemWithPlayerItem:nil];
}

// UNUserNotificationCenter requires an app bundle. A bare cargo binary must
// gracefully report unavailable instead of asking the OS for authorization.
static UNUserNotificationCenter *center(void) {
    if (![NSBundle.mainBundle.bundleURL.pathExtension isEqualToString:@"app"] ||
        ![NSBundle.mainBundle.bundleIdentifier isEqualToString:@"com.netease.nim.im-kit-rune-ui"]) return nil;
    return UNUserNotificationCenter.currentNotificationCenter;
}

typedef void (*RuneCompletion)(void *, bool);
typedef void (*RuneClick)(uint64_t);
@interface RuneNotificationDelegate : NSObject <UNUserNotificationCenterDelegate>
@property(nonatomic,assign) RuneClick click;
@end
@implementation RuneNotificationDelegate
- (void)userNotificationCenter:(UNUserNotificationCenter *)center
       willPresentNotification:(UNNotification *)notification
         withCompletionHandler:(void (^)(UNNotificationPresentationOptions))completion {
    completion(UNNotificationPresentationOptionBanner);
}
- (void)userNotificationCenter:(UNUserNotificationCenter *)center
 didReceiveNotificationResponse:(UNNotificationResponse *)response
          withCompletionHandler:(void (^)(void))completion {
    if ([response.actionIdentifier isEqualToString:UNNotificationDefaultActionIdentifier]) {
        self.click(response.notification.request.identifier.longLongValue);
    }
    completion();
}
@end

void rune_notifications_init(RuneClick click) {
    if (!center()) return;
    static RuneNotificationDelegate *delegate;
    delegate = [RuneNotificationDelegate new];
    delegate.click = click;
    center().delegate = delegate;
}
void rune_notifications_allowed(bool prompt, void *ctx, RuneCompletion complete) {
    UNUserNotificationCenter *notifications = center();
    if (!notifications) { complete(ctx, false); return; }
    if (prompt) {
        [notifications requestAuthorizationWithOptions:UNAuthorizationOptionAlert
           completionHandler:^(BOOL granted, NSError *error) { complete(ctx, granted && !error); }];
    } else {
        [notifications getNotificationSettingsWithCompletionHandler:^(UNNotificationSettings *settings) {
            complete(ctx, settings.authorizationStatus == UNAuthorizationStatusAuthorized ||
                          settings.authorizationStatus == UNAuthorizationStatusProvisional);
        }];
    }
}
void rune_notifications_post(uint64_t key, const char *title, const char *body, void *ctx, RuneCompletion complete) {
    UNUserNotificationCenter *notifications = center();
    if (!notifications) { complete(ctx, false); return; }
    UNMutableNotificationContent *content = [UNMutableNotificationContent new];
    content.title = [NSString stringWithUTF8String:title];
    content.body = [NSString stringWithUTF8String:body];
    UNNotificationRequest *request = [UNNotificationRequest requestWithIdentifier:@(key).stringValue content:content trigger:nil];
    [notifications addNotificationRequest:request withCompletionHandler:^(NSError *error) {
        complete(ctx, !error);
    }];
}
void rune_notifications_clear(void) {
    [center() removeAllPendingNotificationRequests];
    [center() removeAllDeliveredNotifications];
}

// Invoked only by Paste in a focused composer. Never treat a plain text path
// (or a browser URL) as a file selection.
bool rune_pasted_file(char *buffer, size_t capacity) {
    @autoreleasepool {
        if (![NSThread isMainThread]) return false;
        NSPasteboard *board = NSPasteboard.generalPasteboard;
        if (![board.types containsObject:NSPasteboardTypeFileURL]) return false;
        NSURL *url = [board readObjectsForClasses:@[NSURL.class]
                         options:@{NSPasteboardURLReadingFileURLsOnlyKey: @YES}].firstObject;
        if (!url.isFileURL || url.hasDirectoryPath ||
            (url.host.length && ![url.host isEqualToString:@"localhost"])) return false;
        return [url getFileSystemRepresentation:buffer maxLength:capacity];
    }
}
