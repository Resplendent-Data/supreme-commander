#import <AppKit/AppKit.h>

extern void sc_start_updater(void (*report)(const char *, bool, bool, bool));
static const char *expected;

static void report(const char *version, bool ready, bool failed, bool busy) {
    if (failed) exit(2);
    if (version && !busy) {
        printf("Sparkle discovered v%s\n", version);
        exit(!ready && strcmp(version, expected) == 0 ? 0 : 1);
    }
}

int main(int argc, const char *argv[]) {
    @autoreleasepool {
        expected = argv[1];
        [NSApplication sharedApplication];
        sc_start_updater(report);
        [NSRunLoop.mainRunLoop runUntilDate:[NSDate dateWithTimeIntervalSinceNow:15]];
        NSLog(@"Timed out waiting for Sparkle to discover v%s", expected);
        return 1;
    }
}
