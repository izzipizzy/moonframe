import MoonKit
import SwiftUI

/// The app Luau lays out, and all a store build shows.
public struct MoonCanvas: View {
    public nonisolated static let space = "moon.canvas"

    @Environment(Workspace.self) private var workspace
    @Environment(\.colorScheme) private var scheme
    @Environment(\.scenePhase) private var phase

    public init() {}

    public var body: some View {
        let ground = workspace.stylesheet.paint("ground", dark: scheme == .dark)
        ModView(name: Workspace.shell)
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
            .coordinateSpace(.named(Self.space))
            .modifier(CanvasGround(color: ground))
            .onGeometryChange(for: CGSize.self, of: \.size) { size in
                var next = workspace.context
                next.width = size.width
                next.height = size.height
                if next != workspace.context { workspace.context = next }
            }
            .onChange(of: scheme, initial: true) { _, scheme in
                let isDark = scheme == .dark
                if workspace.context.dark != isDark { workspace.context.dark = isDark }
            }
            .onChange(of: phase, initial: true) { _, phase in
                let nextPhase = switch phase {
                case .background: "background"
                case .inactive: "inactive"
                default: "active"
                }
                if workspace.context.phase != nextPhase { workspace.context.phase = nextPhase }
            }
    }
}

/// One workspace's `main.luau` at its own height, to place among an app's own
/// views, as a component in a chat's message. Unlike `MoonCanvas` it paints no
/// ground and tells the Luau nothing of its size or the app's phase.
///
/// Its elements may still ask the system around them for a sheet, an alert or
/// a title. Run a program you don't trust in a `Dialect` that takes `ui` away
/// and builds the elements itself, from data it checked.
public struct MoonInline: View {
    @Environment(Workspace.self) private var workspace

    public init() {}

    public var body: some View {
        ModView(name: Workspace.shell)
            .frame(maxWidth: .infinity, alignment: .topLeading)
            .coordinateSpace(.named(MoonCanvas.space))
    }
}

private struct CanvasGround: ViewModifier {
    let color: Color?

    func body(content: Content) -> some View {
        if let color {
            content.background(alignment: .center) { color.ignoresSafeArea() }
        } else {
            content
        }
    }
}
