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

/// Native UIKit `UITableView` controller for `ui.list` on iOS.
/// - Pure UIKit recycled `UILabel` + bare `CALayer` cells (`MoonFastCell`)
///   with cached heights, layouts, fonts, colors, and pre-rendered bitmaps.
/// - Automatic SwiftUI fallback (`MoonHostedCell`) for interactive controls.
/// - Scroll-time deferral + off-screen pause + snapshot deduplication so live
///   provider churn produces 0.0 ms/s hitches while scrolling or off-screen.
@MainActor
final class MoonTableViewController: UIViewController, UITableViewDataSource, UITableViewDelegate {
    private struct SectionModel {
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

    let tableView: MoonTableView
    private var edgeIndexView: MoonEdgeIndexView?
    private var renderCache: MoonRenderCache

    private var listNode: Node?
    private var scope = Scope(mod: Workspace.shell, path: "", trail: [])
    private var send: ((LuauValue) -> Void)?
    private var env: MoonHostEnvironment?
    private var sections: [SectionModel] = []

    private struct PreparedRow {
        let digest: Int
        let widthKey: Int
        let height: CGFloat
        let isFast: Bool
        let layout: RowLayout?
        let insets: UIEdgeInsets
        let hasAccessory: Bool
        let rowBackground: UIColor?
        let hidesSeparator: Bool
        let selectable: Bool
    }

    private var appliedListDigest = 0
    private var appliedGeneration = -1
    private var appliedSheet = Stylesheet()
    private var headerSheet = Stylesheet()
    private var hasAppliedOnce = false
    private var hasLaidOutOnce = false
    private var lastBoundsWidth: CGFloat = 0
    private var knownHeights: [IndexPath: CGFloat] = [:]
    private var preparedRows: [IndexPath: PreparedRow] = [:]
    private var lastPrepared: (indexPath: IndexPath, row: PreparedRow)?
    private var measuredHeightSum: CGFloat = 0
    private var measuredHeightCount = 0

    // Scroll deferral & off-screen pause state.
    private var isViewVisible = false
    private var isScrollDeferred = false
    private var isOffscreenDeferred = false
    private var hasPendingUpdate = false
    private var pendingEditMode = false
    private var scrollSettleWorkItem: DispatchWorkItem?
    private var lastScrollTimestamp: CFTimeInterval = 0
    private var lastObservedOffsetY: CGFloat?
    private var observingGeneration = false
    private var refreshControl: UIRefreshControl?
    private var refreshTask: Task<Void, Never>?

    private static let defaultHeaderSheet = Stylesheet().with(styles: .fields([
        "text": .fields(["font": .string("subheadline"), "weight": .string("semibold"), "color": .string("secondary")]),
    ]))

    private static func activeWindow() -> UIWindow? {
        UIApplication.shared.connectedScenes
            .compactMap { ($0 as? UIWindowScene)?.keyWindow }
            .first
    }

    private static func activeScreenBounds() -> CGRect {
        activeWindow()?.windowScene?.screen.bounds ?? CGRect(x: 0, y: 0, width: 393, height: 852)
    }

    init(style: UITableView.Style) {
        let bounds = Self.activeScreenBounds()
        self.tableView = MoonTableView(frame: bounds, style: style)
        self.renderCache = MoonRenderCache(traits: Self.activeWindow()?.traitCollection ?? UITraitCollection.current)
        super.init(nibName: nil, bundle: nil)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    isolated deinit {
        teardown()
    }

    func teardown() {
        scrollSettleWorkItem?.cancel()
        scrollSettleWorkItem = nil
        refreshTask?.cancel()
        refreshTask = nil
        if isScrollDeferred {
            isScrollDeferred = false
            env?.workspace.endDeferring(mod: scope.mod)
        }
        if isOffscreenDeferred {
            isOffscreenDeferred = false
            env?.workspace.endDeferring(mod: scope.mod)
        }
    }

    override func viewDidLoad() {
        super.viewDidLoad()
        tableView.dataSource = self
        tableView.delegate = self
        if view.bounds.width > 0 {
            tableView.frame = view.bounds
        }
        tableView.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        tableView.cellLayoutMarginsFollowReadableWidth = false
        tableView.register(MoonFastCell.self, forCellReuseIdentifier: MoonFastCell.reuseID)
        tableView.register(MoonHostedCell.self, forCellReuseIdentifier: MoonHostedCell.reuseID)
        tableView.register(MoonSectionHeaderView.self, forHeaderFooterViewReuseIdentifier: MoonSectionHeaderView.reuseID)
        tableView.register(MoonHostedHeaderView.self, forHeaderFooterViewReuseIdentifier: MoonHostedHeaderView.reuseID)

        view.addSubview(tableView)

        if let listNode, listNode.flag("edge") {
            updateEdgeIndex(listNode: listNode, sheet: appliedSheet)
        }

        registerForTraitChanges([
            UITraitUserInterfaceStyle.self,
            UITraitPreferredContentSizeCategory.self,
            UITraitDisplayScale.self,
        ]) { (controller: Self, _) in
            controller.handleTraitsChanged()
        }
    }

    override func viewDidLayoutSubviews() {
        super.viewDidLayoutSubviews()
        let width = tableView.bounds.width
        if width > 0 {
            if !hasLaidOutOnce {
                hasLaidOutOnce = true
                lastBoundsWidth = width
                lastObservedOffsetY = tableView.contentOffset.y
            } else if abs(width - lastBoundsWidth) > 0.5 {
                lastBoundsWidth = width
                invalidateRowCaches()
                tableView.reloadData()
            }
        }
    }

    private func invalidateRowCaches() {
        knownHeights.removeAll(keepingCapacity: true)
        preparedRows.removeAll(keepingCapacity: true)
        lastPrepared = nil
        measuredHeightSum = 0
        measuredHeightCount = 0
    }

    override func viewWillAppear(_ animated: Bool) {
        super.viewWillAppear(animated)
        isViewVisible = true
        if isOffscreenDeferred {
            isOffscreenDeferred = false
            env?.workspace.endDeferring(mod: scope.mod)
        }
        startObservingGeneration()
        if hasPendingUpdate {
            flushPendingUpdate()
        }
    }

    override func viewWillDisappear(_ animated: Bool) {
        super.viewWillDisappear(animated)
        isViewVisible = false
        endScrollDeferralNow()
        if !isOffscreenDeferred {
            isOffscreenDeferred = true
            env?.workspace.beginDeferring(mod: scope.mod)
        }
    }

    private func handleTraitsChanged() {
        guard let workspace = env?.workspace else { return }
        let sheet = workspace.stylesheet(for: scope.mod)
        guard renderCache.sync(traits: traitCollection, sheet: sheet) else { return }
        invalidateRowCaches()
        if hasLaidOutOnce {
            tableView.reloadData()
        }
    }

    // MARK: - Applying Updates

    func apply(
        listNode: Node, scope: Scope, send: @escaping (LuauValue) -> Void,
        env: MoonHostEnvironment, isEditing: Bool
    ) {
        self.listNode = listNode
        self.scope = scope
        self.send = send
        self.env = env
        self.pendingEditMode = isEditing

        tableView.accessibilityIdentifier = listNode.string("id") ?? scope.key
        updateRefreshControl(for: listNode)

        if tableView.isEditing != isEditing {
            tableView.setEditing(isEditing, animated: hasAppliedOnce)
        }

        if isScrollDeferred || (!isViewVisible && hasAppliedOnce) {
            hasPendingUpdate = true
            return
        }
        commitUpdate()
        startObservingGeneration()
    }

    private func commitUpdate() {
        guard let listNode, let env else { return }
        let workspace = env.workspace
        let generation = workspace.drawing(of: scope.mod).generation
        let sheet = workspace.stylesheet(for: scope.mod)
        renderCache.sync(traits: traitCollection, sheet: sheet)
        if sheet != appliedSheet {
            renderCache.invalidateSheet()
        }

        // Snapshot deduplication: skip if nothing changed.
        if hasAppliedOnce && listNode.digest == appliedListDigest
            && generation == appliedGeneration && sheet == appliedSheet {
            hasPendingUpdate = false
            return
        }

        let newSections = Self.buildSections(from: listNode, scope: scope)
        let structureSame = hasAppliedOnce && Self.sameStructure(sections, newSections)

        let prevSheet = appliedSheet
        sections = newSections
        tableView.totalRowCount = newSections.reduce(0) { $0 + $1.rowCount }
        appliedListDigest = listNode.digest
        appliedGeneration = generation
        appliedSheet = sheet
        if !hasAppliedOnce || prevSheet != sheet {
            headerSheet = sheet == Stylesheet()
                ? Self.defaultHeaderSheet
                : sheet.with(styles: .fields([
                    "text": .fields(["font": .string("subheadline"), "weight": .string("semibold"), "color": .string("secondary")]),
                ]))
        }
        hasAppliedOnce = true
        hasPendingUpdate = false
        invalidateRowCaches()

        updateEdgeIndex(listNode: listNode, sheet: sheet)

        guard isViewLoaded else { return }
        if structureSame && prevSheet == sheet {
            reconfigureVisibleRows()
        } else {
            tableView.reloadData()
        }
    }

    private func reconfigureVisibleRows() {
        guard let indexPaths = tableView.indexPathsForVisibleRows, !indexPaths.isEmpty else { return }
        var heightChanged = false
        for indexPath in indexPaths {
            guard indexPath.section < sections.count, indexPath.row < sections[indexPath.section].rowCount else {
                tableView.reloadData()
                return
            }
            let (node, rowScope) = resolveRow(at: indexPath)
            guard let cell = tableView.cellForRow(at: indexPath) else { continue }
            let wantFast = shouldUseFastCell(for: node)
            if wantFast, let fast = cell as? MoonFastCell {
                let oldHeight = cell.bounds.height
                configureFastCell(fast, node: node)
                let newHeight = fastRowHeight(for: node)
                if abs(newHeight - oldHeight) > 0.5 { heightChanged = true }
            } else if !wantFast, let hosted = cell as? MoonHostedCell {
                configureHostedCell(hosted, node: node, rowScope: rowScope)
                heightChanged = true
            } else {
                // Cell class changed (fast <-> hosted): reload this row cleanly.
                UIView.performWithoutAnimation {
                    tableView.reloadRows(at: [indexPath], with: .none)
                }
                return
            }
        }
        if heightChanged {
            UIView.performWithoutAnimation {
                tableView.beginUpdates()
                tableView.endUpdates()
            }
        }
    }

    private func startObservingGeneration() {
        guard !observingGeneration, let workspace = env?.workspace else { return }
        observingGeneration = true
        let drawing = workspace.drawing(of: scope.mod)
        withObservationTracking {
            _ = drawing.generation
        } onChange: { [weak self] in
            Task { @MainActor [weak self] in
                guard let self else { return }
                self.observingGeneration = false
                guard self.isViewVisible else {
                    self.hasPendingUpdate = true
                    return
                }
                if self.isScrollDeferred {
                    self.hasPendingUpdate = true
                } else {
                    if let updatedTree = self.env?.workspace.drawing(of: self.scope.mod).tree,
                       let updatedList = self.scope.path.isEmpty ? updatedTree : updatedTree.node(at: self.scope.path),
                       updatedList.kind == .list {
                        self.listNode = updatedList
                    }
                    self.commitUpdate()
                }
                self.startObservingGeneration()
            }
        }
    }

    private func flushPendingUpdate() {
        guard hasPendingUpdate else { return }
        if let updatedTree = env?.workspace.drawing(of: scope.mod).tree,
           let updatedList = scope.path.isEmpty ? updatedTree : updatedTree.node(at: scope.path),
           updatedList.kind == .list {
            listNode = updatedList
        }
        commitUpdate()
    }

    // MARK: - Scroll-Time Deferral

    private func enterScrollDeferral() {
        lastScrollTimestamp = CACurrentMediaTime()
        if !isScrollDeferred {
            isScrollDeferred = true
            env?.workspace.beginDeferring(mod: scope.mod)
        }
        // Only schedule a single settle timer instead of cancelling/allocating
        // a new DispatchWorkItem on every 60 Hz scrollViewDidScroll frame.
        if scrollSettleWorkItem == nil {
            scheduleScrollSettle(delay: 0.25)
        }
    }

    private func scheduleScrollSettle(delay: TimeInterval = 0.25) {
        scrollSettleWorkItem?.cancel()
        let item = DispatchWorkItem { [weak self] in
            guard let self else { return }
            self.scrollSettleWorkItem = nil
            if self.tableView.isTracking || self.tableView.isDragging || self.tableView.isDecelerating {
                self.scheduleScrollSettle(delay: 0.25)
                return
            }
            let elapsed = CACurrentMediaTime() - self.lastScrollTimestamp
            if elapsed < 0.22 {
                self.scheduleScrollSettle(delay: 0.25 - elapsed)
                return
            }
            self.endScrollDeferralNow()
        }
        scrollSettleWorkItem = item
        DispatchQueue.main.asyncAfter(deadline: .now() + delay, execute: item)
    }

    private func endScrollDeferralNow() {
        scrollSettleWorkItem?.cancel()
        scrollSettleWorkItem = nil
        guard isScrollDeferred else { return }
        isScrollDeferred = false
        env?.workspace.endDeferring(mod: scope.mod)
        if isViewVisible {
            if let updatedTree = env?.workspace.drawing(of: scope.mod).tree,
               let updatedList = scope.path.isEmpty ? updatedTree : updatedTree.node(at: scope.path),
               updatedList.kind == .list {
                listNode = updatedList
            }
            if hasPendingUpdate || env?.workspace.drawing(of: scope.mod).generation != appliedGeneration {
                commitUpdate()
            }
        }
    }

    func scrollViewWillBeginDragging(_ scrollView: UIScrollView) {
        enterScrollDeferral()
    }

    func scrollViewDidScroll(_ scrollView: UIScrollView) {
        guard hasLaidOutOnce else { return }
        let y = scrollView.contentOffset.y
        if let prev = lastObservedOffsetY, abs(y - prev) > 0.5 {
            lastObservedOffsetY = y
            enterScrollDeferral()
        } else if lastObservedOffsetY == nil {
            lastObservedOffsetY = y
        }
    }

    func scrollViewDidEndDragging(_ scrollView: UIScrollView, willDecelerate decelerate: Bool) {
        if !decelerate { scheduleScrollSettle() }
    }

    func scrollViewDidEndDecelerating(_ scrollView: UIScrollView) {
        scheduleScrollSettle()
    }

    // MARK: - Pull to Refresh

    private func updateRefreshControl(for node: Node) {
        if node.props["refresh"] != nil {
            if refreshControl == nil {
                let control = UIRefreshControl()
                control.addTarget(self, action: #selector(handleRefresh), for: .valueChanged)
                tableView.refreshControl = control
                refreshControl = control
            }
        } else if refreshControl != nil {
            tableView.refreshControl = nil
            refreshControl = nil
        }
    }

    @objc private func handleRefresh() {
        guard let message = listNode?.props["refresh"] else {
            refreshControl?.endRefreshing()
            return
        }
        send?(message)
        refreshTask?.cancel()
        refreshTask = Task { @MainActor [weak self] in
            guard let self, let workspace = self.env?.workspace else { return }
            let mod = self.scope.mod, path = self.scope.path
            for _ in 0..<600 {
                let tree = workspace.drawing(of: mod).tree
                let target = path.isEmpty ? tree : tree?.node(at: path)
                let busy = target?.flag("refreshing") ?? false
                if !busy { break }
                try? await Task.sleep(for: .milliseconds(50))
            }
            self.refreshControl?.endRefreshing()
        }
    }

    // MARK: - Edge Index

    private func updateEdgeIndex(listNode: Node, sheet: Stylesheet) {
        guard listNode.flag("edge") else {
            edgeIndexView?.isHidden = true
            return
        }
        guard isViewLoaded else { return }
        let strip: MoonEdgeIndexView
        if let existing = edgeIndexView {
            strip = existing
        } else {
            strip = MoonEdgeIndexView()
            strip.translatesAutoresizingMaskIntoConstraints = false
            strip.onJump = { [weak self] target in
                self?.jump(to: target)
            }
            view.addSubview(strip)
            NSLayoutConstraint.activate([
                strip.trailingAnchor.constraint(equalTo: view.safeAreaLayoutGuide.trailingAnchor, constant: -2),
                strip.topAnchor.constraint(equalTo: view.safeAreaLayoutGuide.topAnchor, constant: 24),
                strip.bottomAnchor.constraint(equalTo: view.safeAreaLayoutGuide.bottomAnchor, constant: -24),
                strip.widthAnchor.constraint(equalToConstant: MoonEdgeIndexView.stripWidth),
            ])
            edgeIndexView = strip
        }
        var specs: [MoonEdgeIndexView.SectionSpec] = []
        for (idx, section) in sections.enumerated() {
            guard let letter = section.edgeLetter else { continue }
            specs.append(MoonEdgeIndexView.SectionSpec(sectionIndex: idx, letter: letter, dotColors: section.edgeDots))
        }
        strip.update(specs: specs, sheet: sheet, cache: renderCache)
    }

    private func jump(to target: MoonEdgeIndexView.Target) {
        guard target.section < sections.count else { return }
        let rect: CGRect
        if let row = target.row, row < sections[target.section].rowCount {
            rect = tableView.rectForRow(at: IndexPath(row: row, section: target.section))
        } else {
            rect = tableView.rect(forSection: target.section)
        }
        let top = -tableView.adjustedContentInset.top
        let bottom = max(top, tableView.contentSize.height + tableView.adjustedContentInset.bottom - tableView.bounds.height)
        let y = min(max(rect.minY - tableView.adjustedContentInset.top - 8, top), bottom)
        tableView.setContentOffset(CGPoint(x: tableView.contentOffset.x, y: y), animated: false)
    }

    // MARK: - Section Parsing

    private static func buildSections(from listNode: Node, scope: Scope) -> [SectionModel] {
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

    private static func sameStructure(_ a: [SectionModel], _ b: [SectionModel]) -> Bool {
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

    // MARK: - Row Resolution & Geometry Helpers

    private func resolveRow(at indexPath: IndexPath) -> (Node, Scope) {
        let section = sections[indexPath.section]
        if indexPath.row < section.staticChildren.count {
            let child = section.staticChildren[indexPath.row]
            return (child.node, section.scope.child(child.id))
        }
        let lazyIdx = indexPath.row - section.staticChildren.count + 1
        if let lazy = section.lazy, let workspace = env?.workspace {
            let node = workspace.part(lazy.function, key: .number(Double(lazyIdx)), of: scope.mod)
            return (node, section.scope.child("row:\(lazyIdx)"))
        }
        return (.invalid("missing row"), section.scope)
    }

    private func shouldUseFastCell(for node: Node) -> Bool {
        if env?.tracker != nil { return false }
        return MoonRowLayout.canRenderNatively(node, sheet: appliedSheet, cache: renderCache)
    }

    private func rowHasDisclosure(_ node: Node) -> Bool {
        node.kind == .link && node.props["route"] != nil
    }

    private func rowIsSelectable(_ node: Node) -> Bool {
        if node.kind == .link && (node.props["route"] != nil || node.props["url"] != nil) { return true }
        if node.props["msg"] != nil && node.kind != .button { return true }
        if listNode?.props["change"] != nil { return true }
        return false
    }

    private func rowInsets(for node: Node, hasAccessory: Bool) -> UIEdgeInsets {
        if let custom = node.props["rowInsets"].flatMap({ Edges($0) }) {
            return UIEdgeInsets(
                top: CGFloat(custom.top), left: CGFloat(custom.leading),
                bottom: CGFloat(custom.bottom), right: CGFloat(custom.trailing)
            )
        }
        return UIEdgeInsets(top: 11, left: 16, bottom: 11, right: hasAccessory ? 8 : 16)
    }

    private func contentWidth(insets: UIEdgeInsets, hasAccessory: Bool) -> CGFloat {
        let tableW = tableView.bounds.width > 0
            ? tableView.bounds.width
            : (view.window?.windowScene?.screen.bounds.width ?? Self.activeScreenBounds().width)
        let cardInset: CGFloat = tableView.style == .insetGrouped ? 40 : 0
        let accessoryW: CGFloat = hasAccessory ? 34 : 0
        return max(40, tableW - cardInset - accessoryW - insets.left - insets.right)
    }

    private func fastRowHeight(for node: Node) -> CGFloat {
        let hasAccessory = rowHasDisclosure(node)
        let insets = rowInsets(for: node, hasAccessory: hasAccessory)
        let width = contentWidth(insets: insets, hasAccessory: hasAccessory)
        let widthKey = Int((width * 2).rounded())
        let key = MoonRenderCache.LayoutKey(digest: node.digest, widthKey: widthKey, hasAccessory: hasAccessory)
        if let cachedH = renderCache.cachedHeight(for: key) {
            let total = cachedH + insets.top + insets.bottom
            return node.props["rowInsets"] == nil ? max(44, total) : total
        }
        let layout = MoonRowLayout.layout(
            rowNode: node, width: width, sheet: appliedSheet, cache: renderCache, hasAccessory: hasAccessory
        )
        let total = layout.size.height + insets.top + insets.bottom
        return node.props["rowInsets"] == nil ? max(44, total) : total
    }

    private func configureFastCell(_ cell: MoonFastCell, node: Node) {
        let hasAccessory = rowHasDisclosure(node)
        let insets = rowInsets(for: node, hasAccessory: hasAccessory)
        let width = contentWidth(insets: insets, hasAccessory: hasAccessory)
        let widthKey = Int((width * 2).rounded())
        let layout = MoonRowLayout.layout(
            rowNode: node, width: width, sheet: appliedSheet, cache: renderCache, hasAccessory: hasAccessory
        )
        let chrome = MoonCellChrome(
            insets: insets, customInsets: nil,
            accessory: hasAccessory ? .disclosureIndicator : .none,
            rowBackground: renderCache.color(node.string("rowBackground"), sheet: appliedSheet),
            hidesSeparator: node.props["separator"]?.bool == false,
            selectable: rowIsSelectable(node)
        )
        cell.configure(layout: layout, digest: node.digest, widthKey: widthKey, traitKey: renderCache.traitKey, chrome: chrome)
    }

    private func configureHostedCell(_ cell: MoonHostedCell, node: Node, rowScope: Scope) {
        guard let env else { return }
        let hasAccessory = rowHasDisclosure(node)
        let customInsets: UIEdgeInsets? = node.props["rowInsets"].flatMap { Edges($0) }.map {
            UIEdgeInsets(top: CGFloat($0.top), left: CGFloat($0.leading), bottom: CGFloat($0.bottom), right: CGFloat($0.trailing))
        }
        let chrome = MoonCellChrome(
            insets: customInsets ?? .zero, customInsets: customInsets,
            accessory: hasAccessory ? .disclosureIndicator : .none,
            rowBackground: renderCache.color(node.string("rowBackground"), sheet: appliedSheet),
            hidesSeparator: node.props["separator"]?.bool == false,
            selectable: rowIsSelectable(node)
        )
        cell.configure(node: node, scope: rowScope, generation: appliedGeneration, env: env, chrome: chrome)
    }

    private func prepareRow(at indexPath: IndexPath) -> PreparedRow {
        if let last = lastPrepared, last.indexPath == indexPath {
            return last.row
        }
        if let cached = preparedRows[indexPath] {
            lastPrepared = (indexPath, cached)
            return cached
        }
        let (node, _) = resolveRow(at: indexPath)
        let isFast = shouldUseFastCell(for: node)
        let hasAccessory = rowHasDisclosure(node)
        let insets = rowInsets(for: node, hasAccessory: hasAccessory)
        let rowBg = renderCache.color(node.string("rowBackground"), sheet: appliedSheet)
        let hidesSep = node.props["separator"]?.bool == false
        let selectable = rowIsSelectable(node)

        let prepared: PreparedRow
        if isFast {
            let width = contentWidth(insets: insets, hasAccessory: hasAccessory)
            let widthKey = Int((width * 2).rounded())
            let layout = MoonRowLayout.layout(
                rowNode: node, width: width, sheet: appliedSheet, cache: renderCache, hasAccessory: hasAccessory
            )
            let total = layout.size.height + insets.top + insets.bottom
            let height = node.props["rowInsets"] == nil ? max(44, total) : total
            prepared = PreparedRow(
                digest: node.digest, widthKey: widthKey, height: height, isFast: true, layout: layout,
                insets: insets, hasAccessory: hasAccessory, rowBackground: rowBg,
                hidesSeparator: hidesSep, selectable: selectable
            )
            if knownHeights[indexPath] == nil {
                if knownHeights.count >= 2048 { knownHeights.removeAll(keepingCapacity: true) }
                knownHeights[indexPath] = height
                measuredHeightSum += height
                measuredHeightCount += 1
            } else {
                knownHeights[indexPath] = height
            }
        } else {
            prepared = PreparedRow(
                digest: node.digest, widthKey: 0, height: UITableView.automaticDimension, isFast: false, layout: nil,
                insets: insets, hasAccessory: hasAccessory, rowBackground: rowBg,
                hidesSeparator: hidesSep, selectable: selectable
            )
        }

        if preparedRows.count >= 128 { preparedRows.removeAll(keepingCapacity: true) }
        preparedRows[indexPath] = prepared
        lastPrepared = (indexPath, prepared)
        return prepared
    }

    // MARK: - UITableViewDataSource

    func numberOfSections(in tableView: UITableView) -> Int {
        sections.count
    }

    func tableView(_ tableView: UITableView, numberOfRowsInSection section: Int) -> Int {
        sections[section].rowCount
    }

    func tableView(_ tableView: UITableView, cellForRowAt indexPath: IndexPath) -> UITableViewCell {
        let prepared = prepareRow(at: indexPath)
        if prepared.isFast, let layout = prepared.layout {
            let cell = tableView.dequeueReusableCell(withIdentifier: MoonFastCell.reuseID, for: indexPath) as? MoonFastCell
                ?? MoonFastCell(style: .default, reuseIdentifier: MoonFastCell.reuseID)
            let chrome = MoonCellChrome(
                insets: prepared.insets, customInsets: nil,
                accessory: prepared.hasAccessory ? .disclosureIndicator : .none,
                rowBackground: prepared.rowBackground, hidesSeparator: prepared.hidesSeparator,
                selectable: prepared.selectable
            )
            cell.configure(
                layout: layout, digest: prepared.digest, widthKey: prepared.widthKey,
                traitKey: renderCache.traitKey, chrome: chrome
            )
            return cell
        } else {
            let (node, rowScope) = resolveRow(at: indexPath)
            let cell = tableView.dequeueReusableCell(withIdentifier: MoonHostedCell.reuseID, for: indexPath) as? MoonHostedCell
                ?? MoonHostedCell(style: .default, reuseIdentifier: MoonHostedCell.reuseID)
            configureHostedCell(cell, node: node, rowScope: rowScope)
            return cell
        }
    }

    func tableView(_ tableView: UITableView, titleForHeaderInSection section: Int) -> String? {
        let sec = sections[section]
        guard sec.headerNode == nil else { return nil }
        return sec.headerTitle
    }

    func tableView(_ tableView: UITableView, titleForFooterInSection section: Int) -> String? {
        sections[section].footerTitle
    }

    func sectionIndexTitles(for tableView: UITableView) -> [String]? {
        guard listNode?.flag("indexed") == true else { return nil }
        let titles = sections.compactMap(\.indexTitle)
        return titles.isEmpty ? nil : titles
    }

    func tableView(_ tableView: UITableView, sectionForSectionIndexTitle title: String, at index: Int) -> Int {
        sections.firstIndex { $0.indexTitle == title } ?? 0
    }

    // MARK: - UITableViewDelegate (Heights & Headers)

    func tableView(_ tableView: UITableView, estimatedHeightForRowAt indexPath: IndexPath) -> CGFloat {
        if let exact = knownHeights[indexPath] { return exact }
        if let rowHeight = listNode?.number("row_height") { return CGFloat(rowHeight) }
        if measuredHeightCount > 0 { return measuredHeightSum / CGFloat(measuredHeightCount) }
        return 80
    }

    func tableView(_ tableView: UITableView, heightForRowAt indexPath: IndexPath) -> CGFloat {
        prepareRow(at: indexPath).height
    }

    private func isFastHeader(_ header: Node) -> Bool {
        if env?.tracker != nil { return false }
        if header.props["msg"] != nil { return false }
        return MoonRowLayout.canRenderNatively(header, sheet: appliedSheet, cache: renderCache)
    }

    func tableView(_ tableView: UITableView, viewForHeaderInSection section: Int) -> UIView? {
        let sec = sections[section]
        guard let header = sec.headerNode else { return nil }
        if isFastHeader(header) {
            let view = tableView.dequeueReusableHeaderFooterView(withIdentifier: MoonSectionHeaderView.reuseID)
                as? MoonSectionHeaderView ?? MoonSectionHeaderView(reuseIdentifier: MoonSectionHeaderView.reuseID)
            let insets = headerInsets()
            let width = headerContentWidth(insets: insets)
            let widthKey = Int((width * 2).rounded())
            let layout = headerLayout(for: header, width: width)
            view.configure(layout: layout, digest: header.digest, widthKey: widthKey, traitKey: renderCache.traitKey, insets: insets)
            return view
        } else if let env {
            let view = tableView.dequeueReusableHeaderFooterView(withIdentifier: MoonHostedHeaderView.reuseID)
                as? MoonHostedHeaderView ?? MoonHostedHeaderView(reuseIdentifier: MoonHostedHeaderView.reuseID)
            view.configure(node: header, scope: sec.scope.child("header"), generation: appliedGeneration, env: env)
            return view
        }
        return nil
    }

    func tableView(_ tableView: UITableView, estimatedHeightForHeaderInSection section: Int) -> CGFloat {
        let sec = sections[section]
        if sec.headerNode != nil || sec.headerTitle != nil { return 36 }
        return section == 0 ? 12 : 6
    }

    func tableView(_ tableView: UITableView, heightForHeaderInSection section: Int) -> CGFloat {
        let sec = sections[section]
        guard let header = sec.headerNode else {
            return sec.headerTitle == nil ? (section == 0 ? 12 : 6) : UITableView.automaticDimension
        }
        if isFastHeader(header) {
            let insets = headerInsets()
            let width = headerContentWidth(insets: insets)
            let layout = headerLayout(for: header, width: width)
            return layout.size.height + insets.top + insets.bottom
        }
        return UITableView.automaticDimension
    }

    private func headerInsets() -> UIEdgeInsets {
        tableView.style == .insetGrouped
            ? UIEdgeInsets(top: 10, left: 20, bottom: 6, right: 20)
            : UIEdgeInsets(top: 8, left: 16, bottom: 6, right: 16)
    }

    private func headerContentWidth(insets: UIEdgeInsets) -> CGFloat {
        let tableW = tableView.bounds.width > 0
            ? tableView.bounds.width
            : (view.window?.windowScene?.screen.bounds.width ?? Self.activeScreenBounds().width)
        let cardInset: CGFloat = tableView.style == .insetGrouped ? 32 : 0
        return max(40, tableW - cardInset - insets.left - insets.right)
    }

    private func headerLayout(for header: Node, width: CGFloat) -> RowLayout {
        let sheet = header.props["style"] == nil ? headerSheet : appliedSheet
        return MoonRowLayout.layout(
            rowNode: header, width: width, sheet: sheet, cache: renderCache, hasAccessory: false
        )
    }

    // MARK: - Selection & Navigation

    func tableView(_ tableView: UITableView, didSelectRowAt indexPath: IndexPath) {
        tableView.deselectRow(at: indexPath, animated: true)
        let (node, _) = resolveRow(at: indexPath)
        if node.kind == .link {
            if let route = node.props["route"] {
                env?.pushRoute?.push(route)
                return
            }
            if let urlStr = node.string("url"), let url = URL(string: urlStr),
               LinkNode.schemes.contains(url.scheme?.lowercased() ?? "") {
                UIApplication.shared.open(url)
                return
            }
        }
        if let msg = node.props["msg"], node.kind != .button {
            env?.workspace.send(msg, to: node.string("to") ?? scope.mod)
            return
        }
        if let change = listNode?.props["change"] {
            let section = sections[indexPath.section]
            let key: LuauValue
            if indexPath.row < section.staticChildren.count {
                let child = section.staticChildren[indexPath.row]
                key = child.node.props["key"] ?? .string(child.id)
            } else {
                key = .number(Double(indexPath.row - section.staticChildren.count + 1))
            }
            if let ev = event(change, value: key) { send?(ev) }
        }
    }

    // MARK: - Swipe Actions & Row Editing (Move / Delete)

    func tableView(
        _ tableView: UITableView, leadingSwipeActionsConfigurationForRowAt indexPath: IndexPath
    ) -> UISwipeActionsConfiguration? {
        let (node, _) = resolveRow(at: indexPath)
        guard let swipe = node.props["swipe"], let leading = swipe["leading"] else { return nil }
        let actions = makeSwipeActions(from: leading, rowNode: node)
        guard !actions.isEmpty else { return nil }
        let config = UISwipeActionsConfiguration(actions: actions)
        config.performsFirstActionWithFullSwipe = true
        return config
    }

    func tableView(
        _ tableView: UITableView, trailingSwipeActionsConfigurationForRowAt indexPath: IndexPath
    ) -> UISwipeActionsConfiguration? {
        let (node, _) = resolveRow(at: indexPath)
        if let swipe = node.props["swipe"] {
            let raw = swipe["trailing"] ?? (swipe["leading"] == nil ? swipe : nil)
            if let raw {
                let actions = makeSwipeActions(from: raw, rowNode: node)
                if !actions.isEmpty {
                    let config = UISwipeActionsConfiguration(actions: actions)
                    config.performsFirstActionWithFullSwipe = true
                    return config
                }
            }
        }
        let section = sections[indexPath.section]
        if section.editingOwner.props["delete"] != nil {
            let delete = UIContextualAction(style: .destructive, title: "Delete") { [weak self] _, _, done in
                self?.performDelete(at: indexPath)
                done(true)
            }
            return UISwipeActionsConfiguration(actions: [delete])
        }
        return nil
    }

    private func makeSwipeActions(from value: LuauValue, rowNode: Node) -> [UIContextualAction] {
        let nodes: [Node]
        if value["type"] != nil {
            nodes = [Node(value)]
        } else {
            nodes = (value.array ?? []).filter { $0 != .bool(false) }.map(Node.init)
        }
        return nodes.map { btn in
            let style: UIContextualAction.Style = btn.string("role") == "destructive" ? .destructive : .normal
            let title = btn.string("label")
            let action = UIContextualAction(style: style, title: title) { [weak self] _, _, done in
                if let msg = btn.props["msg"], let self {
                    self.env?.workspace.send(msg, to: btn.string("to") ?? rowNode.string("to") ?? self.scope.mod)
                }
                done(true)
            }
            if let icon = btn.string("icon").flatMap(Icons.symbol) {
                action.image = UIImage(systemName: icon)
            }
            if let tint = renderCache.color(btn.string("tint"), sheet: appliedSheet) {
                action.backgroundColor = tint
            }
            return action
        }
    }

    func tableView(_ tableView: UITableView, canMoveRowAt indexPath: IndexPath) -> Bool {
        sections[indexPath.section].editingOwner.props["move"] != nil
    }

    func tableView(_ tableView: UITableView, moveRowAt source: IndexPath, to destination: IndexPath) {
        guard source.section == destination.section else { return }
        let section = sections[source.section]
        let keys = rowKeys(in: section)
        let editing = RowEditing(node: section.editingOwner, keys: keys) { [weak self] msg in
            guard let self else { return }
            self.env?.workspace.send(msg, to: section.editingOwner.string("to") ?? self.scope.mod)
        }
        let toIndex = destination.row > source.row ? destination.row + 1 : destination.row
        editing.move?(IndexSet([source.row]), toIndex)
    }

    private func performDelete(at indexPath: IndexPath) {
        let section = sections[indexPath.section]
        let keys = rowKeys(in: section)
        let editing = RowEditing(node: section.editingOwner, keys: keys) { [weak self] msg in
            guard let self else { return }
            self.env?.workspace.send(msg, to: section.editingOwner.string("to") ?? self.scope.mod)
        }
        editing.delete?(IndexSet([indexPath.row]))
    }

    private func rowKeys(in section: SectionModel) -> [LuauValue] {
        var keys = section.staticChildren.map { $0.node.props["key"] ?? .string($0.id) }
        if let count = section.lazy?.count, count > 0 {
            keys.append(contentsOf: (1...count).map { .number(Double($0)) })
        }
        return keys
    }

    // MARK: - Context Menus (Lazy on Long-Press)

    func tableView(
        _ tableView: UITableView, contextMenuConfigurationForRowAt indexPath: IndexPath, point: CGPoint
    ) -> UIContextMenuConfiguration? {
        let (node, _) = resolveRow(at: indexPath)
        let items = node.elements("context")
        guard !items.isEmpty else { return nil }
        return UIContextMenuConfiguration(identifier: nil, previewProvider: nil) { [weak self] _ in
            guard let self else { return nil }
            return UIMenu(title: "", children: self.makeMenuElements(from: items, rowNode: node))
        }
    }

    private func makeMenuElements(from nodes: [Node], rowNode: Node) -> [UIMenuElement] {
        var elements: [UIMenuElement] = []
        for item in nodes {
            switch item.kind {
            case .button:
                let title = item.string("label") ?? ""
                let image = item.string("icon").flatMap(Icons.symbol).flatMap { UIImage(systemName: $0) }
                var attrs: UIMenuElement.Attributes = []
                if item.string("role") == "destructive" { attrs.insert(.destructive) }
                if item.flag("disabled") { attrs.insert(.disabled) }
                elements.append(UIAction(title: title, image: image, attributes: attrs) { [weak self] _ in
                    if let msg = item.props["msg"], let self {
                        self.env?.workspace.send(msg, to: item.string("to") ?? rowNode.string("to") ?? self.scope.mod)
                    }
                })
            case .share:
                let title = item.string("label") ?? "Share"
                let image = UIImage(systemName: Icons.symbol(or: item.string("icon"), default: "square.and.arrow.up"))
                let shareItem: Any = item.string("url").flatMap(URL.init(string:)) ?? (item.string("text") ?? "")
                elements.append(UIAction(title: title, image: image) { [weak self] _ in
                    let sheet = UIActivityViewController(activityItems: [shareItem], applicationActivities: nil)
                    self?.present(sheet, animated: true)
                })
            case .link:
                let title = item.string("text") ?? ""
                let image = item.string("icon").flatMap(Icons.symbol).flatMap { UIImage(systemName: $0) }
                elements.append(UIAction(title: title, image: image) { _ in
                    if let urlStr = item.string("url"), let url = URL(string: urlStr),
                       LinkNode.schemes.contains(url.scheme?.lowercased() ?? "") {
                        UIApplication.shared.open(url)
                    }
                })
            case .menu:
                let title = item.string("label") ?? ""
                let image = item.string("icon").flatMap(Icons.symbol).flatMap { UIImage(systemName: $0) }
                elements.append(UIMenu(title: title, image: image, children: makeMenuElements(from: item.children, rowNode: rowNode)))
            case .section:
                let title = item.string("title") ?? ""
                let children = makeMenuElements(from: item.children, rowNode: rowNode)
                elements.append(UIMenu(title: title, options: .displayInline, children: children))
            default:
                break
            }
        }
        return elements
    }
}
#endif
