import MoonKit
import SwiftUI

/// `ui.table { columns = { "PR", { title = "Time", align = "end", width =
/// 0.5 } }, rows = { { cells = { ... }, msg = ..., selected = true } } }`: a
/// cell is a string or an element; a row with `msg` is a button, and with
/// `selected` a check box. Short cells stay whole and long ones wrap; a
/// table whose words alone are wider than the screen scrolls sideways.
struct TableNode: View {
    let node: Node
    let scope: Scope
    let send: (LuauValue) -> Void

    @Environment(\.cardLook) private var look
    /// An em of the cells' text, as the person's text size makes it.
    @ScaledMetric(relativeTo: .subheadline) private var em = 15.0

    var body: some View {
        let table = TableModel(node)
        let rooms = table.columns.indices.map(table.room)
        let sides = look.inset * 2 + (table.checks ? Self.check + TableRowLayout.gap : 0)
        let least = rooms.reduce(sides) { $0 + $1.floor * em } + CGFloat(max(0, rooms.count - 1)) * TableRowLayout.gap
        if least > 300 {
            ScrollView(.horizontal) {
                rows(table, rooms).containerRelativeFrame(.horizontal, alignment: .leading) { width, _ in
                    max(width, least)
                }
            }
            .scrollBounceBehavior(.basedOnSize, axes: .horizontal)
        } else {
            rows(table, rooms)
        }
    }

    private static let check: CGFloat = 20

    private func rows(_ table: TableModel, _ rooms: [TableModel.Room]) -> some View {
        VStack(spacing: 0) {
            if table.columns.contains(where: { !$0.title.isEmpty }) {
                line(table, rooms) { index in
                    Text(verbatim: table.columns[index].title).font(.caption).foregroundStyle(.secondary)
                }
                .padding(.vertical, 6)
                .background(look == .instrument ? AnyShapeStyle(.fill.quaternary) : AnyShapeStyle(.clear))
                .accessibilityAddTraits(.isHeader)
                Divider()
            }
            ForEach(table.rows.indices, id: \.self) { index in
                if index > 0 { Divider() }
                row(table, rooms, index)
            }
        }
        .font(.subheadline)
    }

    @ViewBuilder
    private func row(_ table: TableModel, _ rooms: [TableModel.Room], _ index: Int) -> some View {
        let row = table.rows[index]
        let drawn = line(table, rooms, selected: row.selected) { column in
            if row.cells.indices.contains(column) {
                NodeView.one(row.cells[column], scope.child("\(index)-\(column)"))
            }
        }
        .padding(.vertical, look == .instrument ? 5 : 8)
        .frame(minHeight: row.msg == nil ? nil : 44)
        .background(row.selected == true && look != .quiet ? AnyShapeStyle(.tint.opacity(0.1)) : AnyShapeStyle(.clear))
        if let msg = row.msg {
            Button { send(msg) } label: { drawn.contentShape(.rect) }
                .buttonStyle(RowPress())
                .accessibilityAddTraits(row.selected == true ? [.isSelected] : [])
                .accessibilityElement(children: .combine)
        } else {
            drawn.accessibilityElement(children: .combine)
        }
    }

    private func line(
        _ table: TableModel, _ rooms: [TableModel.Room], selected: Bool?? = .none, @ViewBuilder cell: @escaping (Int) -> some View
    ) -> some View {
        HStack(spacing: TableRowLayout.gap) {
            if table.checks {
                Group {
                    if let on = selected ?? nil {
                        Image(systemName: on ? "checkmark.square.fill" : "square")
                            .foregroundStyle(on ? AnyShapeStyle(.tint) : AnyShapeStyle(.secondary))
                    } else {
                        Color.clear
                    }
                }
                .frame(width: Self.check, height: Self.check)
            }
            TableRowLayout(columns: zip(table.columns, rooms).map {
                .init(floor: $1.floor * em, share: $0.width * $1.share, end: $0.align == "end", center: $0.align == "center")
            }) {
                ForEach(table.columns.indices, id: \.self) { index in
                    // One view per column whatever the cell draws.
                    _UnaryViewAdaptor(VStack(spacing: 0) { cell(index) })
                        .multilineTextAlignment(
                            table.columns[index].align == "end" ? .trailing : table.columns[index].align == "center" ? .center : .leading
                        )
                }
            }
        }
        .padding(.horizontal, look.inset)
    }
}

/// A row that darkens while pressed, so a touch shows at once.
private struct RowPress: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .background(configuration.isPressed ? AnyShapeStyle(.fill.secondary) : AnyShapeStyle(.clear))
    }
}

/// A table's props, read once.
struct TableModel {
    struct Column {
        let title: String
        let align: String
        let width: Double
    }

    struct Row {
        let cells: [Node]
        let msg: LuauValue?
        let selected: Bool?
    }

    /// How wide a column is made, before its own `width`.
    struct Room: Equatable {
        /// Taken first, in ems.
        let floor: Double
        /// How much of what is left its `width` counts for.
        let share: Double
    }

    let columns: [Column]
    let rows: [Row]
    var checks: Bool { rows.contains { $0.selected != nil } }

    init(_ node: Node) {
        columns = (node.props["columns"]?.array ?? []).map { column in
            Column(
                title: column.string ?? column["title"]?.string ?? "",
                align: column["align"]?.string ?? "start",
                width: column["width"]?.number.map { $0.isFinite ? min(max(0.1, $0), 100) : 1 } ?? 1
            )
        }
        rows = (node.props["rows"]?.array ?? []).map { row in
            Row(
                cells: (row["cells"]?.array ?? row.array ?? []).map { cell in
                    cell.string.map { Node(.fields(["type": .string("text"), "text": .string($0)])) } ?? Node(cell)
                },
                msg: row["msg"], selected: row["selected"]?.bool
            )
        }
    }

    /// Room for a column's short cells whole and for the words of its
    /// longer ones, so a narrow screen wraps titles rather than breaking
    /// "#2101"; what is left goes mostly to the columns with longer cells.
    func room(_ index: Int) -> Room {
        var floor = 0.0, fits = true
        func take(_ text: String, padding: Double = 0) {
            let whole = text.count
            let longest = text.split(whereSeparator: \.isWhitespace).map(\.count).max() ?? 0
            let held = whole <= 8 ? whole : min(longest, 14)
            floor = max(floor, Double(held) * 0.68 + padding)
            if whole > 8, whole != longest || whole > 14 { fits = false }
        }
        take(columns[index].title)
        for row in rows where row.cells.indices.contains(index) {
            let cell = row.cells[index]
            switch cell.kind {
            case .text, .link: take(cell.text ?? "")
            case .badge: take(cell.text ?? "", padding: 1)
            // Sized by itself, so it may need whatever there is.
            default: fits = false
            }
        }
        return Room(floor: floor, share: fits ? 0.05 : 1)
    }
}

/// Cells side by side, each its column's width, which every row works out
/// the same way from the width it is given.
struct TableRowLayout: Layout {
    static let gap: CGFloat = 10

    struct Column: Equatable {
        let floor: CGFloat
        let share: CGFloat
        var end = false
        var center = false
    }

    let columns: [Column]

    /// Each column's floor and its share of the rest, or, when the floors
    /// alone don't fit, the same part of each.
    static func widths(_ columns: [Column], in width: CGFloat) -> [CGFloat] {
        let room = max(0, width - gap * CGFloat(max(0, columns.count - 1)))
        let floors = columns.reduce(0) { $0 + $1.floor }, shares = columns.reduce(0) { $0 + $1.share }
        if floors >= room, floors > 0 { return columns.map { $0.floor * room / floors } }
        guard shares > 0 else { return columns.map(\.floor) }
        return columns.map { $0.floor + (room - floors) * $0.share / shares }
    }

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let natural = columns.reduce(0) { $0 + $1.floor } + Self.gap * CGFloat(max(0, columns.count - 1))
        let width = proposal.width.map { $0.isFinite ? $0 : natural } ?? natural
        let widths = Self.widths(columns, in: width)
        let height = zip(subviews, widths).map { $0.sizeThatFits(ProposedViewSize(width: $1, height: nil)).height }.max()
        return CGSize(width: width, height: height ?? 0)
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        var x = bounds.minX
        for (index, width) in Self.widths(columns, in: bounds.width).enumerated() where subviews.indices.contains(index) {
            let column = columns[index]
            let anchor: UnitPoint = column.end ? .trailing : column.center ? .center : .leading
            let at = column.end ? x + width : column.center ? x + width / 2 : x
            subviews[index].place(
                at: CGPoint(x: at, y: bounds.midY), anchor: anchor, proposal: ProposedViewSize(width: width, height: nil)
            )
            x += width + Self.gap
        }
    }
}
