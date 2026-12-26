// Run from the repository root: swift scripts/render-dmg-background.swift
// Real app and Applications icons are positioned by tauri.macos.conf.json.
import AppKit
import Foundation

let width = 720, height = 460
let bitmap = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: width, pixelsHigh: height,
    bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
    colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
NSGraphicsContext.saveGraphicsState()
NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: bitmap)
let rect = NSRect(x: 0, y: 0, width: width, height: height)
NSGradient(starting: NSColor(calibratedRed: 0.985, green: 0.99, blue: 1, alpha: 1),
    ending: NSColor(calibratedRed: 0.92, green: 0.95, blue: 1, alpha: 1))!.draw(in: rect, angle: -90)
func text(_ value: String, top: CGFloat, size: CGFloat, weight: NSFont.Weight, color: NSColor) {
    let attributes: [NSAttributedString.Key: Any] = [.font: NSFont.systemFont(ofSize: size, weight: weight), .foregroundColor: color]
    let string = NSAttributedString(string: value, attributes: attributes)
    let bounds = string.size()
    string.draw(at: NSPoint(x: (CGFloat(width) - bounds.width) / 2, y: CGFloat(height) - top - bounds.height))
}
let ink = NSColor(calibratedRed: 0.07, green: 0.13, blue: 0.24, alpha: 1)
let secondary = NSColor(calibratedRed: 0.32, green: 0.40, blue: 0.53, alpha: 1)
text("Dictate", top: 42, size: 42, weight: .semibold, color: ink)
text("Speak naturally. Write effortlessly.", top: 102, size: 17, weight: .medium, color: secondary)
// Chevron between the two real Finder icons. Coordinates use bottom-left origin.
let arrow = NSBezierPath()
arrow.move(to: NSPoint(x: 351, y: 232)); arrow.line(to: NSPoint(x: 368, y: 215)); arrow.line(to: NSPoint(x: 351, y: 198))
arrow.lineWidth = 4; arrow.lineCapStyle = .round; arrow.lineJoinStyle = .round
NSColor(calibratedRed: 0.49, green: 0.60, blue: 0.76, alpha: 1).setStroke(); arrow.stroke()
text("Drag Dictate into your Applications folder", top: 355, size: 16, weight: .medium, color: secondary)
NSGraphicsContext.restoreGraphicsState()
let destination = URL(fileURLWithPath: CommandLine.arguments.dropFirst().first ?? "src-tauri/dmg/background.png")
try bitmap.representation(using: .png, properties: [:])!.write(to: destination)
print("Created \(destination.path)")
