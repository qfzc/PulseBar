// Compile with clang -O2 -fobjc-arc -framework Cocoa -framework QuartzCore -framework IOSurface.
#import <Cocoa/Cocoa.h>
#import <QuartzCore/QuartzCore.h>
#import <IOSurface/IOSurface.h>
#import <sys/resource.h>
#import <libproc.h>
static void drain(double secs) {
  @autoreleasepool {
    [[NSRunLoop currentRunLoop] runUntilDate:[NSDate dateWithTimeIntervalSinceNow:secs]];
  }
}
static void sample(const char *stage) {
  struct rusage_info_v0 u={0};
  if(proc_pid_rusage(getpid(),0,(rusage_info_t *)&u)) abort();
  printf("%s %.3f %.3f\n",stage,u.ri_resident_size/1048576.,u.ri_phys_footprint/1048576.);
  fflush(stdout);
}
static void releasePixels(void *unused,const void *data,size_t size){free((void*)data);}
static void render(BOOL direct) {
  NSWindow *window=[[NSWindow alloc] initWithContentRect:NSMakeRect(100,100,344,480) styleMask:NSWindowStyleMaskBorderless backing:NSBackingStoreBuffered defer:NO];
  window.releasedWhenClosed=NO;
  window.opaque=NO;
  window.backgroundColor=NSColor.clearColor;
  window.contentView.wantsLayer=YES;
  CALayer *layer=[CALayer layer];
  layer.frame=window.contentView.bounds;
  layer.contentsScale=window.backingScaleFactor;
  [window.contentView.layer addSublayer:layer];
  [window orderFrontRegardless];
  size_t w=344*layer.contentsScale,h=480*layer.contentsScale;
  for(int i=0;i<10;i++) {
    @autoreleasepool {
      size_t stride=w*4;
      IOSurfaceRef surf=NULL;
      void *p;
      if(direct) {
        surf=IOSurfaceCreate((__bridge CFDictionaryRef)@{(__bridge NSString*)kIOSurfaceWidth:@(w),(__bridge NSString*)kIOSurfaceHeight:@(h),(__bridge NSString*)kIOSurfaceBytesPerElement:@4,(__bridge NSString*)kIOSurfacePixelFormat:@((uint32_t)'BGRA')});
        if(!surf||IOSurfaceLock(surf,0,NULL)) abort();
        stride=IOSurfaceGetBytesPerRow(surf);
        p=IOSurfaceGetBaseAddress(surf);
        if(!p||stride<w*4) abort();
      } else p=calloc(h,stride);
      for(size_t y=0;y<h;y++) for(size_t x=0;x<w;x++) ((uint32_t*)(p+y*stride))[x]=0xff304050+i;
      [CATransaction begin];
      [CATransaction setDisableActions:YES];
      if(direct) {
        if(IOSurfaceUnlock(surf,0,NULL)) abort();
        layer.contents=(__bridge id)surf;
        CFRelease(surf);
      } else {
        CGDataProviderRef src=CGDataProviderCreateWithData(NULL,p,h*stride,releasePixels);
        CGColorSpaceRef cs=CGColorSpaceCreateDeviceRGB();
        CGImageRef image=CGImageCreate(w,h,8,32,stride,cs,kCGImageAlphaNoneSkipFirst|kCGBitmapByteOrder32Little,src,NULL,false,kCGRenderingIntentDefault);
        layer.contents=(__bridge id)image;
        CGImageRelease(image);CGColorSpaceRelease(cs);CGDataProviderRelease(src);
      }
      [CATransaction commit];
    }
    drain(.07);
  }
  sample("open");
  layer.contents=nil;
  [layer removeFromSuperlayer];
  [window close];
}
int main(int argc,char **argv) {
  @autoreleasepool {
    [NSApplication sharedApplication];
    [NSApp setActivationPolicy:NSApplicationActivationPolicyAccessory];
    [NSApp finishLaunching];
    drain(.5);sample("hidden");
    for(int n=0;n<3;n++) {
      @autoreleasepool {render(argc>1);}
      drain(.5);sample("closed");
    }
    drain(1);sample("rest");
  }
}
