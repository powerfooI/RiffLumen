// Render the Finder background at both display scales with the desktop's pick mark.
import AppKit

// Fill the entire window from layout.py, including the area exposed when
// Finder hides the path bar.
let width = 660, height = 422
let mark = NSImage(contentsOfFile: CommandLine.arguments[1])!
let amber = color(0xffb456), blue = color(0x66bfff)

func color(_ hex: Int, _ alpha: CGFloat = 1) -> NSColor {
    NSColor(srgbRed: CGFloat(hex >> 16) / 255, green: CGFloat((hex >> 8) & 255) / 255,
            blue: CGFloat(hex & 255) / 255, alpha: alpha)
}

func text(_ string: String, at y: CGFloat, size: CGFloat, weight: NSFont.Weight,
          ink: NSColor, offset: CGFloat = 0) {
    let attributes: [NSAttributedString.Key: Any] = [
        .font: NSFont.systemFont(ofSize: size, weight: weight), .foregroundColor: ink,
    ]
    let label = NSAttributedString(string: string, attributes: attributes)
    label.draw(at: NSPoint(x: (CGFloat(width) - label.size().width) / 2 + offset, y: y - label.size().height / 2))
}

func draw(_ context: CGContext) {
    let canvas = CGRect(x: 0, y: 0, width: width, height: height)
    NSGradient(starting: color(0x1c2027), ending: color(0x101216))!.draw(in: canvas, angle: 90)
    for x in [20, width - 20] {
        for y in [20, 342] {
            let head = NSRect(x: x - 4, y: y - 4, width: 8, height: 8)
            color(0x080a0d).setFill()
            NSBezierPath(ovalIn: head).fill()
            color(0xffffff, 0.16).setStroke()
            NSBezierPath(ovalIn: head).stroke()
            NSBezierPath.strokeLine(from: NSPoint(x: x - 2, y: y + 2), to: NSPoint(x: x + 2, y: y - 2))
        }
    }
    let axis: CGFloat = 170
    context.setLineCap(.round)
    for (x, accent) in [(165.0, amber), (495.0, blue)] {
        let center = CGPoint(x: x, y: axis)
        NSGradient(starting: accent.withAlphaComponent(0.19), ending: accent.withAlphaComponent(0))!
            .draw(fromCenter: center, radius: 30, toCenter: center, radius: 178, options: [.drawsBeforeStartingLocation])

        // String traces taper into the two dials from opposite ends of the window.
        context.saveGState()
        if x > 330 {
            context.translateBy(x: CGFloat(width), y: axis * 2)
            context.scaleBy(x: -1, y: -1)
        }
        for i in 0...15 {
            let t = CGFloat(i) / 15
            context.move(to: CGPoint(x: -4, y: axis - 54 + t * 97))
            context.addCurve(to: CGPoint(x: 78, y: axis),
                             control1: CGPoint(x: 34, y: axis + 110 - t * 156),
                             control2: CGPoint(x: 45 + 14 * t, y: axis - 74 + t * 94))
            context.setStrokeColor(accent.withAlphaComponent(0.12 + t * 0.32).cgColor)
            context.setLineWidth(0.7)
            context.strokePath()
        }
        context.restoreGState()

        for i in 0...40 {
            let a = (142 + CGFloat(i) * 6.4) * .pi / 180
            let major = i % 5 == 0
            let r: CGFloat = major ? 82 : 78
            context.move(to: CGPoint(x: x + 74 * cos(a), y: axis + 74 * sin(a)))
            context.addLine(to: CGPoint(x: x + r * cos(a), y: axis + r * sin(a)))
            context.setLineWidth(major ? 1.6 : 1)
            context.setStrokeColor(accent.withAlphaComponent(major ? 0.9 : 0.38).cgColor)
            context.strokePath()
        }
        context.addArc(center: center, radius: 69, startAngle: 142 * .pi / 180,
                       endAngle: 398 * .pi / 180, clockwise: false)
        context.setStrokeColor(accent.cgColor)
        context.setLineWidth(2.5)
        context.strokePath()

        // Finder owns the filenames. Give them a neutral backing in either appearance.
        let plate = NSRect(x: x - 65, y: axis + 61, width: 130, height: 26)
        let path = NSBezierPath(roundedRect: plate, xRadius: 5, yRadius: 5)
        NSGradient(starting: color(0x9199a5), ending: color(0x757d89))!.draw(in: path, angle: 90)
    }

    mark.draw(in: NSRect(x: 229, y: 27, width: 44, height: 44), from: .zero, operation: .sourceOver,
              fraction: 1, respectFlipped: true, hints: nil)
    text("RiffLumen", at: 49, size: 31, weight: .bold, ink: color(0xf5f6f8), offset: 22)

    // A short signal waveform leads into the direction of the drag.
    context.setStrokeColor(amber.cgColor)
    context.setLineWidth(3)
    for (i, h) in [1, 3, 6, 3, 8, 16, 10, 5, 12, 22, 15, 8, 4, 9, 6, 3, 1].enumerated() {
        let x = CGFloat(268 + i * 6)
        context.move(to: CGPoint(x: x, y: axis - CGFloat(h)))
        context.addLine(to: CGPoint(x: x, y: axis + CGFloat(h)))
    }
    context.strokePath()
    context.setLineWidth(4)
    context.setLineJoin(.round)
    context.move(to: CGPoint(x: 372, y: axis))
    context.addLine(to: CGPoint(x: 392, y: axis))
    context.move(to: CGPoint(x: 381, y: axis - 11))
    context.addLine(to: CGPoint(x: 392, y: axis))
    context.addLine(to: CGPoint(x: 381, y: axis + 11))
    context.strokePath()

    text("Drag RiffLumen to Applications", at: 294, size: 18, weight: .semibold, ink: color(0xf5f6f8))
    text("将 RiffLumen 拖入“应用程序”文件夹", at: 320, size: 14, weight: .medium, ink: color(0xabb4c2))
}

let images = [1, 2].map { scale -> NSBitmapImageRep in
    let bitmap = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: width * scale, pixelsHigh: height * scale,
                                  bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
                                  colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
    let context = NSGraphicsContext(bitmapImageRep: bitmap)!.cgContext
    context.translateBy(x: 0, y: CGFloat(height * scale))
    context.scaleBy(x: CGFloat(scale), y: -CGFloat(scale))
    NSGraphicsContext.current = NSGraphicsContext(cgContext: context, flipped: true)
    draw(context)
    NSGraphicsContext.current = nil
    bitmap.size = NSSize(width: width, height: height)
    return bitmap
}
let data = NSBitmapImageRep.representationOfImageReps(
    in: images, using: .tiff,
    properties: [.compressionMethod: NSBitmapImageRep.TIFFCompression.lzw.rawValue]
)!
try data.write(to: URL(fileURLWithPath: CommandLine.arguments[2]))
