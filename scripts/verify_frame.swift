// Verify only one child window in the same coordinate space as visibleFrame.
import AppKit
import CoreGraphics
let pid = Int(CommandLine.arguments[1])!
let windows = CGWindowListCopyWindowInfo([.optionOnScreenOnly], 0) as? [[String:Any]] ?? []
let screens = NSScreen.screens
let top = screens[0].frame.maxY
for w in windows where w["kCGWindowOwnerPID"] as? Int == pid {
    guard let box = w["kCGWindowBounds"] as? [String:Double],
          let x=box["X"],let y=box["Y"],let width=box["Width"],let height=box["Height"],
          (abs(width-344) < 1 || abs(width-352) < 1), height > 179 else {continue}
    let rect = CGRect(x:x,y:top-y-height,width:width,height:height)
    for s in screens where s.visibleFrame.contains(rect) {
        print("Inside work area, size",width,height,"top inset",s.visibleFrame.maxY-rect.maxY,"scale",s.backingScaleFactor)
        exit(0)
    }
    exit(2)
}
exit(1)
