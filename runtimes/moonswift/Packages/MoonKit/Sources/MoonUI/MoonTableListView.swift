#if os(iOS)
import MoonKit
import Observation
import SwiftUI
import UIKit

/// Reference-compared navigation pusher so storing it in SwiftUI Environment
/// never invalidates dependents on updates.
@MainActor
public final class MoonRoutePusher: Equatable {
    public var push: (LuauValue) -> Void

    public init(_ push: @escaping (LuauValue) -> Void) {
        self.push = push
    }

    public nonisolated static func == (lhs: MoonRoutePusher, rhs: MoonRoutePusher) -> Bool {
        lhs === rhs
    }
}

extension EnvironmentValues {
    /// Pushes a route onto the enclosing `ui.stack` (or host `NavigationStack`).
    @Entry public var moonPushRoute: MoonRoutePusher?
}

/// Fast concrete SwiftUI wrapper for `ui.list` on iOS when the list uses only
/// common screen props (`title`, `titleMode`, `subtitle`, `hidesBar`,
/// `hidesTabBar`, `search`, `refresh`, `edge`, `indexed`). Bypasses
/// `NodeView.general` and nested `Decorations` `AnyView` wrappers so cold-open
/// SwiftUI graph setup matches hand-written native UIKit.
struct FastListScreen: View {
    let node: Node
    let scope: Scope
    let send: (LuauValue) -> Void

    @State private var searchText = ""

    private static let unsupportedKeys: Set<String> = [
        "toolbar", "appear", "disappear", "inset", "scrollTo",
        "context", "tint", "overlay", "transition", "scheme",
        "sheet", "cover", "popover", "alert", "confirm",
    ]

    static func fits(_ node: Node) -> Bool {
        node.kind == .list && !node.props.keys.contains(where: unsupportedKeys.contains)
    }

    var body: some View {
        let base = MoonTableListView(node: node, scope: scope, send: send).ignoresSafeArea()
        if let search = node.props["search"] {
            chrome(base)
                .searchable(text: $searchText, placement: placement(search), prompt: search["prompt"]?.string ?? "Search")
                .onChange(of: search["value"]?.string ?? "", initial: true) { _, value in
                    if value != searchText { searchText = value }
                }
                .onChange(of: searchText) { _, value in
                    if value != search["value"]?.string ?? "" {
                        event(search["change"], value: .string(value)).map(send)
                    }
                }
                .onSubmit(of: .search) {
                    event(search["submit"], value: .string(searchText)).map(send)
                }
        } else {
            chrome(base)
        }
    }

    @ViewBuilder
    private func chrome(_ view: some View) -> some View {
        let mode: NavigationBarItem.TitleDisplayMode = switch node.string("titleMode") {
        case "inline": .inline
        case "large": .large
        default: .automatic
        }
        if let title = node.string("title") {
            if let subtitle = node.string("subtitle") {
                view
                    .navigationTitle(title)
                    .navigationSubtitle(subtitle)
                    .navigationBarTitleDisplayMode(mode)
                    .toolbar(node.flag("hidesBar") ? .hidden : .automatic, for: .navigationBar)
                    .toolbar(node.flag("hidesTabBar") ? .hidden : .automatic, for: .tabBar)
            } else {
                view
                    .navigationTitle(title)
                    .navigationBarTitleDisplayMode(mode)
                    .toolbar(node.flag("hidesBar") ? .hidden : .automatic, for: .navigationBar)
                    .toolbar(node.flag("hidesTabBar") ? .hidden : .automatic, for: .tabBar)
            }
        } else if node.string("titleMode") != nil || node.flag("hidesBar") || node.flag("hidesTabBar") {
            view
                .navigationBarTitleDisplayMode(mode)
                .toolbar(node.flag("hidesBar") ? .hidden : .automatic, for: .navigationBar)
                .toolbar(node.flag("hidesTabBar") ? .hidden : .automatic, for: .tabBar)
        } else {
            view
        }
    }

    private func placement(_ search: LuauValue) -> SearchFieldPlacement {
        switch search["placement"]?.string {
        case "always": .navigationBarDrawer(displayMode: .always)
        case "toolbar": .toolbar
        default: .automatic
        }
    }
}

/// SwiftUI bridge hosting `MoonTableViewController` for `ui.list` on iOS.
struct MoonTableListView: UIViewControllerRepresentable {
    let node: Node
    let scope: Scope
    let send: (LuauValue) -> Void

    @Environment(Workspace.self) private var workspace
    @Environment(\.elementTracker) private var tracker
    @Environment(\.nativeViews) private var nativeViews
    @Environment(\.imageHosts) private var imageHosts
    @Environment(\.editMode) private var editMode
    @Environment(\.moonPushRoute) private var pushRoute

    func makeUIViewController(context: Context) -> MoonTableViewController {
        let style = Self.tableStyle(for: node.string("variant"))
        let controller = MoonTableViewController(style: style)
        let env = MoonHostEnvironment(
            workspace: workspace, tracker: tracker, nativeViews: nativeViews,
            imageHosts: imageHosts, pushRoute: pushRoute
        )
        controller.apply(
            listNode: node, scope: scope, send: send, env: env,
            isEditing: editMode?.wrappedValue.isEditing ?? false
        )
        return controller
    }

    func updateUIViewController(_ controller: MoonTableViewController, context: Context) {
        let env = MoonHostEnvironment(
            workspace: workspace, tracker: tracker, nativeViews: nativeViews,
            imageHosts: imageHosts, pushRoute: pushRoute
        )
        controller.apply(
            listNode: node, scope: scope, send: send, env: env,
            isEditing: editMode?.wrappedValue.isEditing ?? false
        )
    }

    static func dismantleUIViewController(_ controller: MoonTableViewController, coordinator: ()) {
        controller.teardown()
    }

    private static func tableStyle(for variant: String?) -> UITableView.Style {
        switch variant {
        case "plain": .plain
        case "grouped": .grouped
        default: .insetGrouped
        }
    }
}

@MainActor
final class MoonTableView: UITableView {
    var totalRowCount = 0

    override var accessibilityElements: [Any]? {
        get {
            // UIKit's UITableViewAccessibility generates mock elements for every
            // row up to numberOfRowsInSection during XCUITest queries, causing
            // 10,000+ offscreen entries to be snapshotted per gesture. Match
            // SwiftUI List by exposing visible cells for very large lists.
            guard totalRowCount > 200 else { return super.accessibilityElements }
            return visibleCells
        }
        set { super.accessibilityElements = newValue }
    }

    override func accessibilityElementCount() -> Int {
        guard totalRowCount > 200 else { return super.accessibilityElementCount() }
        return visibleCells.count
    }

    override func accessibilityElement(at index: Int) -> Any? {
        guard totalRowCount > 200 else { return super.accessibilityElement(at: index) }
        let cells = visibleCells
        guard index >= 0 && index < cells.count else { return nil }
        return cells[index]
    }

    override func index(ofAccessibilityElement element: Any) -> Int {
        guard totalRowCount > 200 else { return super.index(ofAccessibilityElement: element) }
        guard let view = element as? UITableViewCell else { return NSNotFound }
        return visibleCells.firstIndex(of: view) ?? NSNotFound
    }
}
#endif
