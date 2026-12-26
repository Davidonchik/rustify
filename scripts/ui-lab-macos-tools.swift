// Stands in for `rsvg-convert` and ImageMagick, which `ui-lab-covers.py` calls, so the UI lab
// needs nothing on macOS that is not there already. Only what that script asks for works.
//
//   rsvg-convert -w W -h H -o OUT.png IN.svg
//   magick IN.png -quality Q OUT.jpg
//   magick montage A B C D -tile 2x2 -geometry 320x320+0+0 -quality Q OUT.jpg
import AppKit

func fail(_ why: String) -> Never {
    FileHandle.standardError.write(Data("ui-lab-macos-tools: \(why)\n".utf8))
    exit(1)
}

func canvas(_ width: Int, _ height: Int, _ draw: () -> Void) -> NSBitmapImageRep {
    guard let rep = NSBitmapImageRep(
        bitmapDataPlanes: nil, pixelsWide: width, pixelsHigh: height, bitsPerSample: 8, samplesPerPixel: 4,
        hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)
    else { fail("no bitmap") }
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
    draw()
    NSGraphicsContext.restoreGraphicsState()
    return rep
}

func write(_ rep: NSBitmapImageRep, _ path: String) {
    let jpeg = path.hasSuffix(".jpg")
    let data = rep.representation(using: jpeg ? .jpeg : .png, properties: jpeg ? [.compressionFactor: 0.9] : [:])
    do {
        guard let data else { fail("cannot encode \(path)") }
        try data.write(to: URL(fileURLWithPath: path))
    } catch { fail("\(error)") }
}

func image(_ path: String) -> NSImage {
    guard let image = NSImage(contentsOfFile: path) else { fail("cannot read \(path)") }
    return image
}

var args = Array(CommandLine.arguments.dropFirst())
let tool = URL(fileURLWithPath: CommandLine.arguments[0]).lastPathComponent

/// Takes an option and its value out of the arguments.
func option(_ name: String) -> String? {
    guard let at = args.firstIndex(of: name), at + 1 < args.count else { return nil }
    let value = args[at + 1]
    args.removeSubrange(at...(at + 1))
    return value
}

if tool == "rsvg-convert" {
    guard let w = option("-w").flatMap(Int.init), let h = option("-h").flatMap(Int.init), let out = option("-o"),
        let source = args.first, var svg = try? String(contentsOfFile: source, encoding: .utf8)
    else { fail("usage: rsvg-convert -w W -h H -o OUT IN") }
    // AppKit draws no filters, and the grain is a black square without its filter.
    svg = svg.replacingOccurrences(of: "<rect width=\"640\" height=\"640\" filter=\"url(#g)\"/>", with: "")
    svg = svg.replacingOccurrences(of: " filter=\"url(#soft)\"", with: "")
    svg = svg.replacingOccurrences(of: "<filter[\\s\\S]*?</filter>", with: "", options: .regularExpression)
    guard let picture = NSImage(data: Data(svg.utf8)) else { fail("cannot read \(source)") }
    write(canvas(w, h) { picture.draw(in: NSRect(x: 0, y: 0, width: w, height: h)) }, out)
} else {
    _ = option("-quality")
    if args.first == "montage" {
        args.removeFirst()
        _ = option("-tile")
        _ = option("-geometry")
        guard args.count == 5 else { fail("montage takes four pictures") }
        write(canvas(640, 640) {
            for (n, path) in args.prefix(4).enumerated() {
                image(path).draw(in: NSRect(x: n % 2 * 320, y: n < 2 ? 320 : 0, width: 320, height: 320))
            }
        }, args[4])
    } else {
        guard args.count == 2 else { fail("usage: magick IN OUT") }
        let picture = image(args[0])
        write(canvas(640, 640) { picture.draw(in: NSRect(x: 0, y: 0, width: 640, height: 640)) }, args[1])
    }
}
