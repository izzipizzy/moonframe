import Charts
import MoonKit
import SwiftUI

/// `ui.chart { kind = "bar", label = "Minutes", unit = "min", points = { {
/// label = "Mon", value = 4, tone = "danger" } } }`: `bar` lays bars on
/// their side with a label and a value each; `column` and `line` are the
/// system's charts, which VoiceOver reads point by point.
struct ChartNode: View {
    let node: Node
    let paint: (String?) -> Color?

    @Environment(\.cardLook) private var look
    @ScaledMetric(relativeTo: .caption) private var height = 130.0

    struct Point: Identifiable, Equatable {
        let id: Int
        let label: String
        let value: Double
        let tone: String?
    }

    static func points(_ node: Node) -> [Point] {
        (node.props["points"]?.array ?? []).enumerated().compactMap { index, point in
            guard let value = point["value"]?.number, value.isFinite else { return nil }
            return Point(id: index, label: point["label"]?.string ?? "", value: max(0, value), tone: point["tone"]?.string)
        }
    }

    /// `4 min`, or `1.5`: whole numbers without a fraction.
    static func text(_ value: Double, unit: String?) -> String {
        let number = value.formatted(.number.precision(.fractionLength(0...2)).grouping(.never))
        return unit.map { "\(number) \($0)" } ?? number
    }

    var body: some View {
        let points = Self.points(node)
        VStack(alignment: .leading, spacing: 8) {
            if let label = node.string("label") {
                Text(verbatim: label).font(.caption).foregroundStyle(.secondary)
            }
            switch node.string("kind") {
            case "column": plot(points, line: false)
            case "line": plot(points, line: true)
            default: bars(points)
            }
        }
        // The tone is the bars' alone.
        .foregroundStyle(Color.primary)
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private func color(_ point: Point?) -> Color {
        paint(point?.tone ?? node.string("tone")) ?? .accentColor
    }

    private func bars(_ points: [Point]) -> some View {
        let peak = points.map(\.value).max().flatMap { $0 > 0 ? $0 : nil } ?? 1
        let thick: CGFloat = look == .instrument ? 11 : 7
        return Grid(alignment: .leading, horizontalSpacing: 10, verticalSpacing: look == .instrument ? 4 : 8) {
            ForEach(points) { point in
                GridRow {
                    AtMost(width: 110) { Text(verbatim: point.label).lineLimit(1) }
                    GeometryReader { space in
                        ZStack(alignment: .leading) {
                            bar.fill(.fill.tertiary)
                            bar.fill(color(point)).frame(width: space.size.width * point.value / peak)
                        }
                    }
                    .frame(height: thick)
                    Text(verbatim: Self.text(point.value, unit: node.string("unit")))
                        .monospacedDigit().foregroundStyle(.secondary).lineLimit(1).fixedSize()
                        .gridColumnAlignment(.trailing)
                }
                .accessibilityElement(children: .combine)
            }
        }
        .font(.footnote)
    }

    private var bar: some Shape { RoundedRectangle(cornerRadius: look == .instrument ? 0 : 3) }

    /// Points sit apart by position, as two may share a label.
    private func plot(_ points: [Point], line: Bool) -> some View {
        let unit = node.string("unit")
        let few = points.count <= 8
        return Chart(points) { point in
            if line {
                LineMark(x: .value("Point", Double(point.id)), y: .value("Value", point.value))
                    .foregroundStyle(color(nil))
                PointMark(x: .value("Point", Double(point.id)), y: .value("Value", point.value))
                    .foregroundStyle(color(point)).symbolSize(26)
                    .accessibilityLabel(point.label)
                    .accessibilityValue(Self.text(point.value, unit: unit))
            } else {
                BarMark(x: .value("Point", Double(point.id)), y: .value("Value", point.value), width: .ratio(0.7))
                    .foregroundStyle(color(point))
                    .cornerRadius(look == .instrument ? 0 : 3)
                    .annotation(position: .top, spacing: 3) {
                        if few {
                            Text(verbatim: Self.text(point.value, unit: nil)).font(.caption2).foregroundStyle(.secondary)
                        }
                    }
                    .accessibilityLabel(point.label)
                    .accessibilityValue(Self.text(point.value, unit: unit))
            }
        }
        .chartXScale(domain: -0.5...(Double(points.count) - 0.5))
        .chartXAxis {
            AxisMarks(values: few ? points.map { Double($0.id) } : [0, Double(points.count - 1)]) { mark in
                AxisValueLabel(anchor: few ? .top : mark.index == 0 ? .topLeading : .topTrailing) {
                    if let index = mark.as(Double.self).map({ Int($0) }), points.indices.contains(index) {
                        Text(verbatim: points[index].label).lineLimit(1)
                    }
                }
            }
        }
        .chartYAxis {
            AxisMarks(position: .trailing, values: .automatic(desiredCount: 3)) { mark in
                AxisGridLine()
                AxisValueLabel {
                    if let value = mark.as(Double.self) { Text(verbatim: Self.text(value, unit: unit)) }
                }
            }
        }
        .frame(height: height)
    }
}

/// One view at its own width, cut at `width`: a `maxWidth` frame would take
/// all of it.
private struct AtMost: Layout {
    let width: CGFloat

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        guard let view = subviews.first else { return .zero }
        let natural = view.sizeThatFits(.unspecified)
        return CGSize(width: min(natural.width, width), height: natural.height)
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        subviews.first?.place(at: bounds.origin, proposal: ProposedViewSize(bounds.size))
    }
}
