// Only return a live panel or native popup menu belonging to the child.
import CoreGraphics
import Foundation
import ImageIO

if let pid = Int(CommandLine.arguments[1]) {
    let windows = CGWindowListCopyWindowInfo([.optionOnScreenOnly], 0) as? [[String: Any]] ?? []
    let menu = CommandLine.arguments.contains("--menu")
    for w in windows where w["kCGWindowOwnerPID"] as? Int == pid {
        guard let box = w["kCGWindowBounds"] as? [String: Double],
              let height = box["Height"], let width = box["Width"],
              (menu ? ((w["kCGWindowLayer"] as? Int ?? 0) >= 100 && (60...300).contains(height) && (110...420).contains(width)) : ((179...481).contains(height) && [352.0,344,320,360].contains {abs(width-$0)<=1})),
              let number = w["kCGWindowNumber"] as? Int else { continue }
        print(number)
        exit(0)
    }
    exit(1)
}

// Count high-contrast horizontal pixel transitions inside the panel,
// away from the rounded edges. A blank material fails both regions.
let url = URL(fileURLWithPath: CommandLine.arguments[1])
guard let source = CGImageSourceCreateWithURL(url as CFURL, nil),
      let image = CGImageSourceCreateImageAtIndex(source, 0, nil) else {exit(2)}
let width = image.width, height = image.height
var pixels = [UInt8](repeating: 0, count: width * height)
pixels.withUnsafeMutableBytes { buffer in
    let context = CGContext(data: buffer.baseAddress, width: width, height: height,
                            bitsPerComponent: 8, bytesPerRow: width,
                            space: CGColorSpaceCreateDeviceGray(), bitmapInfo: 0)!
    context.draw(image, in: CGRect(x: 0, y: 0, width: width, height: height))
}
var header = 0, body = 0
for y in (height/32)..<(height*19/20) {
    for x in (width/12)..<(width*11/12) {
        let i = y * width + x
        if abs(Int(pixels[i]) - Int(pixels[i-1])) > 55 {
            if y < width * 56 / 344 {header += 1} else {body += 1}
        }
    }
}
print("Contrast edges header=\(header) body=\(body)")
exit(header >= 70 && body >= 200 ? 0 : 3)
