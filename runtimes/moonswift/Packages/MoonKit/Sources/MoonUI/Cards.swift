import MoonKit
import SwiftUI

/// How a `ui.card` draws, and everything in it.
enum CardLook: String {
    /// No frame: hairlines and type.
    case quiet
    /// One bordered card with a title bar and a footer.
    case card
    /// Filled tiles, with large numbers.
    case tiles
    /// A dense square grid, monospaced.
    case instrument

    var radius: CGFloat { self == .instrument ? 0 : 12 }
    var inset: CGFloat {
        switch self {
        case .quiet: 0
        case .card, .tiles: 12
        case .instrument: 8
        }
    }
}

extension EnvironmentValues {
    /// The look of the card around an element, `quiet` outside any.
    @Entry var cardLook = CardLook.quiet
}

/// `ui.card { title = "Ready", icon = "git-merge", look = "tiles", footer =
/// { ... }, ... }`: what belongs together, framed as `look` says, with its
/// actions in the footer. A table in it runs edge to edge.
struct CardNode: View {
    let node: Node
    let scope: Scope

    private var look: CardLook { node.string("look").flatMap(CardLook.init) ?? .card }

    var body: some View {
        let footer = node.elements("footer")
        Group {
            switch look {
            case .quiet:
                VStack(alignment: .leading, spacing: 12) {
                    title(.headline)
                    parts { $0 }
                    footing(footer)
                }
            case .card:
                VStack(alignment: .leading, spacing: 0) {
                    if hasTitle {
                        title(.subheadline.weight(.semibold))
                            .padding(.horizontal, 12).padding(.vertical, 10)
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .background(.fill.quaternary)
                        Divider()
                    }
                    parts { part in
                        part.padding(.horizontal, 12).padding(.vertical, 10)
                    }
                    if !footer.isEmpty {
                        Divider()
                        footing(footer).padding(10)
                            .frame(maxWidth: .infinity)
                            .background(.fill.quaternary)
                    }
                }
                .clipShape(.rect(cornerRadius: look.radius, style: .continuous))
                .overlay { RoundedRectangle(cornerRadius: look.radius, style: .continuous).strokeBorder(.separator) }
            case .tiles:
                VStack(alignment: .leading, spacing: 8) {
                    title(.headline)
                    parts { part in
                        part.padding(12)
                            .background(.fill.tertiary, in: .rect(cornerRadius: look.radius, style: .continuous))
                    }
                    if !footer.isEmpty {
                        footing(footer).padding(8)
                            .frame(maxWidth: .infinity)
                            .background(.fill.tertiary, in: .rect(cornerRadius: look.radius, style: .continuous))
                    }
                }
            case .instrument:
                VStack(alignment: .leading, spacing: 8) {
                    title(.subheadline.weight(.semibold))
                    VStack(alignment: .leading, spacing: 0) {
                        parts { part in part.padding(.horizontal, 8).padding(.vertical, 6) }
                    }
                    .overlay { Rectangle().strokeBorder(.separator) }
                    footing(footer)
                }
                .fontDesign(.monospaced)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .environment(\.cardLook, look)
    }

    private var hasTitle: Bool { node.string("title") != nil || node.string("icon") != nil }

    @ViewBuilder
    private func title(_ font: Font) -> some View {
        if hasTitle {
            HStack(spacing: 8) {
                if let icon = node.string("icon") {
                    Image(systemName: Icons.symbol(or: icon, default: "square.grid.2x2"))
                        .foregroundStyle(.tint)
                        .accessibilityHidden(true)
                }
                Text(verbatim: node.string("title") ?? "")
            }
            .font(font)
            .accessibilityAddTraits(.isHeader)
        }
    }

    /// Each child in its `box`, but a table edge to edge under its own
    /// line, and in tiles what is a tile or stands on the ground itself.
    @ViewBuilder
    private func parts(_ box: @escaping (AnyView) -> some View) -> some View {
        ForEach(Identified.of(node.children)) { child in
            let drawn = AnyView(
                NodeView.one(child.node, scope.child(child.id)).frame(maxWidth: .infinity, alignment: .leading)
            )
            if child.node.kind == .table, look != .quiet {
                if look == .tiles {
                    drawn.background(.fill.tertiary, in: .rect(cornerRadius: look.radius, style: .continuous))
                        .clipShape(.rect(cornerRadius: look.radius, style: .continuous))
                } else {
                    VStack(spacing: 0) {
                        if child.id != Identified.of(node.children).first?.id { Divider() }
                        drawn
                    }
                }
            } else if look == .tiles, Self.bare(child.node) {
                drawn
            } else {
                box(drawn)
            }
        }
    }

    private static func bare(_ node: Node) -> Bool {
        switch node.kind {
        case .card, .divider, .metric, .text: true
        case .picker: node.string("variant") == "segmented"
        case .row, .grid: node.children.contains { $0.kind == .metric }
        default: false
        }
    }

    /// Fields take a line of their own where the rest wouldn't fit beside
    /// them, as on a phone; the buttons then share the next one.
    @ViewBuilder
    private func footing(_ nodes: [Node]) -> some View {
        if !nodes.isEmpty {
            let parts = Identified.of(nodes)
            let fields = parts.filter { $0.node.kind == .input }, rest = parts.filter { $0.node.kind != .input }
            let scope = scope.child("footer")
            ViewThatFits(in: .horizontal) {
                HStack(spacing: 8) {
                    if fields.isEmpty { Spacer(minLength: 0) }
                    ForEach(parts) { part in
                        NodeView.one(part.node, scope.child(part.id))
                            .frame(minWidth: part.node.kind == .input ? 150 : nil)
                            .fixedSize(horizontal: part.node.kind != .input, vertical: false)
                    }
                }
                VStack(spacing: 8) {
                    ForEach(fields) { NodeView.one($0.node, scope.child($0.id)) }
                    FlowLayout(spacing: 8) {
                        ForEach(rest) { NodeView.one($0.node, scope.child($0.id)) }
                    }
                    .frame(maxWidth: .infinity, alignment: .trailing)
                }
            }
        }
    }
}

/// `ui.metric { value = 12, label = "passed", tone = "success" }`: a number
/// and what it counts. Large on a tile of its own in a `tiles` card.
struct MetricNode: View {
    let node: Node
    let color: Color?

    @Environment(\.cardLook) private var look

    var body: some View {
        let value = Text(verbatim: node.props["value"]?.plain ?? "").monospacedDigit()
        let label = Text(verbatim: node.string("label") ?? "")
        Group {
            if look == .tiles {
                VStack(alignment: .leading, spacing: 2) {
                    value.font(.title.weight(.semibold)).minimumScaleFactor(0.6).lineLimit(1)
                        .foregroundStyle(color ?? .primary)
                    label.font(.caption).foregroundStyle(.secondary)
                }
                .padding(.horizontal, 12).padding(.vertical, 10)
                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
                .background(.fill.tertiary, in: .rect(cornerRadius: look.radius, style: .continuous))
            } else {
                let number = value.font(.subheadline.weight(.semibold)).foregroundStyle(color ?? .primary).lineLimit(1)
                let what = label.font(.subheadline).foregroundStyle(.secondary).lineLimit(1)
                // Large text stacks rather than breaks either.
                ViewThatFits(in: .horizontal) {
                    HStack(alignment: .firstTextBaseline, spacing: 5) { number; what }
                    VStack(alignment: .leading, spacing: 0) { number; what }.minimumScaleFactor(0.5)
                }
            }
        }
        // The tone is the value's alone, not its label's.
        .foregroundStyle(Color.primary)
        .accessibilityElement(children: .combine)
    }
}

/// `ui.code { text = "just ci", language = "sh" }`: lines as they are, which
/// scroll sideways rather than wrap, with a copy button.
struct CodeNode: View {
    let node: Node

    @Environment(\.cardLook) private var look
    @State private var copied = false

    var body: some View {
        let text = node.string("text") ?? ""
        VStack(alignment: .leading, spacing: 6) {
            HStack {
                Text(verbatim: node.string("language") ?? "").font(.caption).foregroundStyle(.secondary)
                Spacer(minLength: 0)
                Button {
                    SystemProvider.copy(text)
                    copied = true
                } label: {
                    Image(systemName: copied ? "checkmark" : "doc.on.doc")
                        .font(.footnote)
                        .frame(minWidth: 44, minHeight: 28)
                        .contentShape(.rect)
                }
                .buttonStyle(.borderless)
                .accessibilityLabel(copied ? "Copied" : "Copy")
            }
            ScrollView(.horizontal) {
                Text(verbatim: text).font(.footnote.monospaced()).textSelection(.enabled)
            }
            .scrollBounceBehavior(.basedOnSize, axes: .horizontal)
            .scrollIndicators(.hidden)
        }
        .padding(.leading, 10).padding(.bottom, 10)
        .background(.fill.quaternary, in: .rect(cornerRadius: look == .instrument ? 0 : 8, style: .continuous))
        .task(id: copied) {
            guard copied, (try? await Task.sleep(for: .seconds(1.5))) != nil else { return }
            copied = false
        }
    }
}
