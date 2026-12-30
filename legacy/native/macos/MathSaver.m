#import <ScreenSaver/ScreenSaver.h>
#import <WebKit/WebKit.h>

@interface MathSaverView : ScreenSaverView
@property(nonatomic,strong) WKWebView *scene;
@end

@implementation MathSaverView
- (void)startAnimation {
    [super startAnimation];
    if(self.scene)return;
    NSURL *url = [[NSBundle bundleForClass:self.class] URLForResource:@"preview" withExtension:@"html"];
    if(!url)return;
    WKWebViewConfiguration *config = [WKWebViewConfiguration new];
    self.scene = [[WKWebView alloc] initWithFrame:self.bounds configuration:config];
    self.scene.autoresizingMask = NSViewWidthSizable | NSViewHeightSizable;
    [self addSubview:self.scene];
    [self.scene loadFileURL:url allowingReadAccessToURL:url];
}
- (void)stopAnimation {
    [self.scene stopLoading];
    [self.scene removeFromSuperview];
    self.scene = nil;
    [super stopAnimation];
}
- (void)animateOneFrame {}
@end
