#if os(iOS)
import MoonKit
import Observation
import SwiftUI
import UIKit

extension MoonTableViewController {
    struct SectionModel {
        let id: String
        let node: Node? // nil for implicit section directly under ui.list
        let scope: Scope
        let staticChildren: [Identified]
        let lazy: (count: Int, function: Int)?
        let headerNode: Node?
        let headerTitle: String?
        let footerTitle: String?
        let indexTitle: String?
        let edgeLetter: String?
        let edgeDots: [String]
        let collapsed: Bool
        let editingOwner: Node

        var rowCount: Int {
            collapsed ? 0 : staticChildren.count + (lazy?.count ?? 0)
        }
    }

    // MARK: - Section Parsing

    static func buildSections(from listNode: Node, scope: Scope) -> [SectionModel] {
        var result: [SectionModel] = []
        var loose: [Identified] = []
        let children = Identified.of(listNode.children)

        func flushLoose() {
            guard !loose.isEmpty else { return }
            result.append(SectionModel(
                id: "__loose_\(result.count)", node: nil, scope: scope, staticChildren: loose,
                lazy: nil, headerNode: nil, headerTitle: nil, footerTitle: nil,
                indexTitle: nil, edgeLetter: nil, edgeDots: [], collapsed: false, editingOwner: listNode
            ))
            loose.removeAll(keepingCapacity: true)
        }

        for child in children {
            if child.node.kind == .section {
                flushLoose()
                let secNode = child.node
                let secScope = scope.child(child.id)
                let lazy = secNode.lazyRows
                let collapsed = secNode.props["change"] != nil && secNode.flag("collapsed")
                var edgeLetter: String?
                var edgeDots: [String] = []
                if case .table(_, let edge)? = secNode.props["edge"] {
                    edgeLetter = edge["letter"]?.string
                        ?? secNode.string("title").flatMap { $0.first.map { String($0).uppercased() } }
                        ?? "•"
                    let count = lazy?.count ?? 0
                    edgeDots = (edge["dots"]?.array ?? []).prefix(count).map { $0.string ?? "secondary" }
                }
                result.append(SectionModel(
                    id: child.id, node: secNode, scope: secScope,
                    staticChildren: Identified.of(secNode.children), lazy: lazy,
                    headerNode: secNode.elements("header").first,
                    headerTitle: secNode.string("title"),
                    footerTitle: secNode.string("footer"),
                    indexTitle: secNode.string("index"),
                    edgeLetter: edgeLetter, edgeDots: edgeDots,
                    collapsed: collapsed, editingOwner: secNode
                ))
            } else {
                loose.append(child)
            }
        }
        flushLoose()

        if let lazy = listNode.lazyRows {
            result.append(SectionModel(
                id: "__lazy", node: nil, scope: scope, staticChildren: [], lazy: lazy,
                headerNode: nil, headerTitle: nil, footerTitle: nil,
                indexTitle: nil, edgeLetter: nil, edgeDots: [], collapsed: false, editingOwner: listNode
            ))
        }
        return result
    }

    static func sameStructure(_ a: [SectionModel], _ b: [SectionModel]) -> Bool {
        guard a.count == b.count else { return false }
        for i in a.indices {
            if a[i].id != b[i].id || a[i].rowCount != b[i].rowCount || a[i].collapsed != b[i].collapsed {
                return false
            }
            if a[i].headerNode?.digest != b[i].headerNode?.digest
                || a[i].headerTitle != b[i].headerTitle
                || a[i].footerTitle != b[i].footerTitle {
                return false
            }
            if a[i].staticChildren.count != b[i].staticChildren.count { return false }
            for j in a[i].staticChildren.indices where a[i].staticChildren[j].id != b[i].staticChildren[j].id {
                return false
            }
        }
        return true
    }

}
#endif
