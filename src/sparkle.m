#import <AppKit/AppKit.h>
#import <Sparkle/Sparkle.h>

// Sparkle owns the entire update session. Keep its controller and weakly held
// delegate alive for the lifetime of the menu bar app, on AppKit's main queue.
typedef void (*StatusCallback)(const char *version, bool ready, bool failed, bool busy);

@interface SCUpdateDelegate : NSObject <SPUUpdaterDelegate, SPUStandardUserDriverDelegate>
@property(nonatomic) StatusCallback report;
@property(nonatomic, copy) void (^install)(void);
@property(nonatomic, copy) NSString *version;
@property(nonatomic) BOOL failed;
@property(nonatomic) BOOL busy;
@end

@implementation SCUpdateDelegate
- (void)refresh {
    self.report(self.version.UTF8String, self.install != nil, self.failed,
                self.busy && !self.install);
}

- (void)observeValueForKeyPath:(NSString *)path ofObject:(id)object
                        change:(NSDictionary *)change context:(void *)context {
    self.busy = ![object canCheckForUpdates];
    if (self.busy) self.failed = NO;
    [self refresh];
}

- (BOOL)supportsGentleScheduledUpdateReminders {
    return YES;
}

- (BOOL)standardUserDriverShouldHandleShowingScheduledUpdate:(SUAppcastItem *)update
                                        andInImmediateFocus:(BOOL)immediateFocus {
    // Surface scheduled prompts through the tray and palette, without stealing focus.
    return NO;
}

- (void)standardUserDriverWillHandleShowingUpdate:(BOOL)handled
                                       forUpdate:(SUAppcastItem *)update
                                           state:(SPUUserUpdateState *)state {
    self.version = update.displayVersionString;
    [self refresh];
}

- (BOOL)updater:(SPUUpdater *)updater
    willInstallUpdateOnQuit:(SUAppcastItem *)item
 immediateInstallationBlock:(void (^)(void))install {
    self.install = install;
    self.version = item.displayVersionString;
    [self refresh];
    return YES;
}

- (void)updater:(SPUUpdater *)updater
    didFinishUpdateCycleForUpdateCheck:(SPUUpdateCheck)check
                                error:(NSError *)error {
    self.install = nil;
    self.version = nil;
    BOOL expected = [error.domain isEqualToString:SUSparkleErrorDomain] &&
        (error.code == SUNoUpdateError || error.code == SUInstallationCanceledError);
    self.failed = error != nil && !expected;
    if (self.failed) NSLog(@"SupremeCommander update failed: %@", error);
    [self refresh];
}
@end

static SPUStandardUpdaterController *controller;
static SCUpdateDelegate *delegate;

void sc_start_updater(StatusCallback report) {
    dispatch_async(dispatch_get_main_queue(), ^{
        if (controller) return;
        delegate = [SCUpdateDelegate new];
        delegate.report = report;
        controller = [[SPUStandardUpdaterController alloc] initWithUpdaterDelegate:delegate
                                                               userDriverDelegate:delegate];
        [controller.updater addObserver:delegate forKeyPath:@"canCheckForUpdates"
                                options:NSKeyValueObservingOptionInitial context:NULL];
        if (controller.updater.automaticallyChecksForUpdates) {
            [controller.updater checkForUpdatesInBackground];
        }
    });
}

void sc_check_for_updates(void) {
    dispatch_async(dispatch_get_main_queue(), ^{
        if (delegate.install) {
            delegate.install();
        } else if (controller.updater.canCheckForUpdates) {
            [controller checkForUpdates:nil];
        }
    });
}
