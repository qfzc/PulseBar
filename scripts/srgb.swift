import Foundation
import CoreGraphics
import ImageIO

// Decode the supplied child-window screenshot to device-independent sRGB.
let url = URL(fileURLWithPath: CommandLine.arguments[1])
guard let source = CGImageSourceCreateWithURL(url as CFURL,nil),
      let image = CGImageSourceCreateImageAtIndex(source,0,nil) else { exit(2) }
let width = image.width, height = image.height
var pixels = [UInt8](repeating:0,count:width*height*4)
pixels.withUnsafeMutableBytes { bytes in
    let context = CGContext(data:bytes.baseAddress,width:width,height:height,
      bitsPerComponent:8,bytesPerRow:width*4,space:CGColorSpace(name:CGColorSpace.sRGB)!,
      bitmapInfo:CGImageAlphaInfo.premultipliedLast.rawValue)!
    context.draw(image,in:CGRect(x:0,y:0,width:width,height:height))
}
FileHandle.standardOutput.write(Data("\(width) \(height)\n".utf8))
FileHandle.standardOutput.write(Data(pixels))
