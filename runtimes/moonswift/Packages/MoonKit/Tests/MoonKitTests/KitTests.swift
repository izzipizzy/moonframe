import CoreGraphics
import Testing

import MoonKit
@testable import MoonUI

@Suite("Tables and charts")
struct KitTests {
    private func table(_ rows: [LuauValue], columns: [LuauValue]) -> TableModel {
        TableModel(Node(.fields([
            "type": .string("table"), "columns": .table(array: columns, fields: [:]), "rows": .table(array: rows, fields: [:]),
        ])))
    }

    @Test func shortCellsStayWholeAndLongOnesTakeTheRest() {
        let cells: [LuauValue] = [
            .string("#2101"), .string("Answer vault requests"),
            .fields(["type": .string("badge"), "text": .string("Running")]),
        ]
        let model = table([.fields(["cells": .table(array: cells, fields: [:])])], columns: ["PR", "Title", "CI"].map(LuauValue.string))
        let rooms = model.columns.indices.map(model.room)
        #expect(rooms[0] == .init(floor: 5 * 0.68, share: 0.05))
        #expect(rooms[1] == .init(floor: 8 * 0.68, share: 1))
        #expect(rooms[2] == .init(floor: 7 * 0.68 + 1, share: 0.05))
        #expect(!model.checks)
    }

    @Test func everyRowSharesItsWidthTheSameWay() {
        let columns: [TableRowLayout.Column] = [.init(floor: 40, share: 0.2), .init(floor: 60, share: 1.8)]
        let widths = TableRowLayout.widths(columns, in: 310)
        #expect(widths == [60, 240])
        // Too narrow for the floors: each gives up the same part.
        #expect(TableRowLayout.widths(columns, in: 60) == [20, 30])
        #expect(TableRowLayout.widths([], in: 100).isEmpty)
    }

    @Test func aChartTakesOnlyNumbers() {
        let points = ChartNode.points(Node(.fields(["type": .string("chart"), "points": .table(array: [
            .fields(["label": .string("a"), "value": .number(-3)]),
            .fields(["label": .string("b"), "value": .number(.nan)]),
            .fields(["label": .string("c"), "value": .number(4), "tone": .string("danger")]),
        ], fields: [:])])))
        #expect(points.map(\.value) == [0, 4])
        #expect(points.last?.tone == "danger")
        #expect(ChartNode.text(4, unit: "min") == "4 min")
        // The person's own decimal mark.
        #expect(ChartNode.text(1.5, unit: nil) == 1.5.formatted())
    }
}
