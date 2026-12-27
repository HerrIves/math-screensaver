#import <AppKit/AppKit.h>
#import <CoreGraphics/CoreGraphics.h>
#import <QuartzCore/QuartzCore.h>
#import <ScreenSaver/ScreenSaver.h>
#include <math.h>
#import <dispatch/dispatch.h>
#include "bridge.h"

@interface MathSaverView : ScreenSaverView
@end

@implementation MathSaverView {
    CAMetalLayer *_metal;
    void *_renderer;
    BOOL _running;
    BOOL _attempted;
    NSWindow *_settingsSheet;
    NSTextField *_statusLabel;
}

static CGDirectDisplayID screenID(NSScreen *screen) {
    return [screen.deviceDescription[@"NSScreenNumber"] unsignedIntValue];
}

- (instancetype)initWithFrame:(NSRect)frame isPreview:(BOOL)preview {
    self = [super initWithFrame:frame isPreview:preview];
    if (self) {
        self.wantsLayer = YES;
        self.layer.backgroundColor = NSColor.blackColor.CGColor;
        [self setAnimationTimeInterval:1.0 / 60.0];
    }
    return self;
}

- (BOOL)isOpaque { return YES; }
- (void)drawRect:(NSRect)rect {
    [NSColor.blackColor setFill];
    NSRectFill(rect);
}

- (void)releaseRenderer {
    if (_renderer) {
        mathsaver_destroy(_renderer);
        _renderer = NULL;
    }
    // Rust surface is dropped before Objective-C releases its borrowed layer.
    if (_metal) {
        CALayer *black = [CALayer layer];
        black.backgroundColor = NSColor.blackColor.CGColor;
        black.opaque = YES;
        self.layer = black;
        _metal = nil;
    }
}

- (void)updateAnimationInterval:(NSScreen *)screen {
    double rate = 0;
    CGDirectDisplayID display = screenID(screen);
    CGDisplayModeRef mode = display ? CGDisplayCopyDisplayMode(display) : NULL;
    if (mode) { rate = CGDisplayModeGetRefreshRate(mode); CGDisplayModeRelease(mode); }
    if (!(rate > 0) || !isfinite(rate)) {
        if (@available(macOS 12.0, *)) rate = screen.maximumFramesPerSecond;
    }
    if (!(rate > 0) || !isfinite(rate)) rate = 60;
    [self setAnimationTimeInterval:1.0 / rate];
}

- (NSSize)drawablePixels {
    NSRect backing = [self convertRectToBacking:self.bounds];
    return NSMakeSize(floor(NSWidth(backing)+0.5), floor(NSHeight(backing)+0.5));
}

- (void)ensureRenderer {
    if (!_running || _attempted || !NSThread.isMainThread || !self.window) return;
    NSScreen *screen = self.window.screen;
    if (!screen && !self.isPreview) return; // lazy init after host attaches the view
    NSSize pixels = [self drawablePixels];
    if (!(pixels.width > 0 && pixels.height > 0 && pixels.width <= UINT32_MAX && pixels.height <= UINT32_MAX)) return;
    _attempted = YES;
    NSArray<NSScreen *> *screens = NSScreen.screens;
    MathSaverScreen native[64];
    size_t count = MIN(screens.count, 64);
    for (size_t i = 0; i < count; ++i) {
        native[i].id = screenID(screens[i]);
        native[i].scale = screens[i].backingScaleFactor;
    }
    if (!mathsaver_should_render(screenID(screen), native, count, self.isPreview ? 1 : 0)) {
        // Black secondary views get no surface, GPU or redraw loop.
        [self setAnimationTimeInterval:1.0];
        return;
    }
    [self updateAnimationInterval:screen];
    _metal = [CAMetalLayer layer];
    _metal.opaque = YES;
    _metal.backgroundColor = NSColor.blackColor.CGColor;
    _metal.contentsScale = self.window.backingScaleFactor;
    _metal.drawableSize = pixels;
    self.layer = _metal;
    _renderer = mathsaver_create((__bridge void *)_metal, (uint32_t)pixels.width, (uint32_t)pixels.height);
    if (!_renderer) [self releaseRenderer]; // fail black, no retry loop
}

- (void)screenChanged:(NSNotification *)notification {
    (void)notification;
    if (!_running) return;
    [self releaseRenderer];
    _attempted = NO;
    [self ensureRenderer];
}

- (void)viewDidMoveToWindow {
    [super viewDidMoveToWindow];
    [NSNotificationCenter.defaultCenter removeObserver:self name:NSWindowDidChangeScreenNotification object:nil];
    if (_running && self.window) {
        [NSNotificationCenter.defaultCenter addObserver:self selector:@selector(screenChanged:) name:NSWindowDidChangeScreenNotification object:self.window];
        [self screenChanged:nil];
    } else if (_running) {
        [self releaseRenderer];
        _attempted = NO;
    }
}

- (void)startAnimation {
    if (_running) return;
    [super startAnimation];
    _running = YES;
    _attempted = NO;
    if (self.window) [NSNotificationCenter.defaultCenter addObserver:self selector:@selector(screenChanged:) name:NSWindowDidChangeScreenNotification object:self.window];
    [self ensureRenderer];
}

- (void)animateOneFrame {
    @autoreleasepool {
        if (!_running || !NSThread.isMainThread) return;
        [self ensureRenderer];
        if (!_renderer) return;
        NSSize pixels = [self drawablePixels];
        if (!(pixels.width > 0 && pixels.height > 0 && pixels.width <= UINT32_MAX && pixels.height <= UINT32_MAX)) return;
        _metal.contentsScale = self.window.backingScaleFactor;
        if (!mathsaver_draw(_renderer,(uint32_t)pixels.width,(uint32_t)pixels.height)) {
            [self releaseRenderer];
            // No recovery spin for a fatal renderer error; host can restart normally.
            [self setAnimationTimeInterval:1.0];
        }
    }
}

- (void)stopAnimation {
    _running = NO;
    [NSNotificationCenter.defaultCenter removeObserver:self name:NSWindowDidChangeScreenNotification object:nil];
    [self releaseRenderer];
    [super stopAnimation];
}

- (void)dealloc {
    [NSNotificationCenter.defaultCenter removeObserver:self];
    if (_renderer) { mathsaver_destroy(_renderer); _renderer = NULL; }
}

- (BOOL)hasConfigureSheet { return YES; }
- (NSWindow *)configureSheet {
    if (!_settingsSheet) {
        _settingsSheet = [[NSWindow alloc] initWithContentRect:NSMakeRect(0,0,440,178)
            styleMask:NSWindowStyleMaskTitled backing:NSBackingStoreBuffered defer:NO];
        _settingsSheet.title = @"MathSaver";
        NSView *content = _settingsSheet.contentView;
        NSTextField *description = [NSTextField wrappingLabelWithString:@"Choose the formula, palette, effect, speed and screen in the MathSaver application. The system saver reads the same saved profile on its next start."];
        description.frame = NSMakeRect(20,94,400,64);
        [content addSubview:description];
        _statusLabel = [NSTextField wrappingLabelWithString:@""];
        _statusLabel.frame = NSMakeRect(20,50,400,42);
        [content addSubview:_statusLabel];
        NSButton *launch = [NSButton buttonWithTitle:@"Open MathSaver" target:self action:@selector(openMathSaver:)];
        launch.frame = NSMakeRect(20,14,146,30);
        [content addSubview:launch];
        NSButton *done = [NSButton buttonWithTitle:@"Done" target:self action:@selector(closeSettings:)];
        done.frame = NSMakeRect(326,14,94,30);
        done.keyEquivalent = @"\r";
        [content addSubview:done];
    }
    _statusLabel.stringValue = @"";
    return _settingsSheet;
}
- (void)openMathSaver:(id)sender {
    (void)sender;
    NSURL *url = [NSWorkspace.sharedWorkspace URLForApplicationWithBundleIdentifier:@"io.HerrIves.MathSaver"];
    if (!url) { _statusLabel.stringValue = @"MathSaver.app has not been installed. Open the built app to change settings."; return; }
    NSWorkspaceOpenConfiguration *config = [NSWorkspaceOpenConfiguration configuration];
    config.arguments = @[@"--configure"];
    config.createsNewApplicationInstance = YES;
    [NSWorkspace.sharedWorkspace openApplicationAtURL:url configuration:config completionHandler:^(NSRunningApplication *app, NSError *error) {
        (void)app;
        if (error) dispatch_async(dispatch_get_main_queue(), ^{ self->_statusLabel.stringValue = @"Open MathSaver.app directly to change settings."; });
    }];
}
- (void)closeSettings:(id)sender {
    (void)sender;
    [NSApp endSheet:_settingsSheet];
}
@end
