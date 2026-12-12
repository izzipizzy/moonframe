#if os(iOS)
import SwiftUI
import UIKit

/// Native UIKit baseline for Benchmark B6: hand-written `UITableView` with
/// manual layout, cached row heights, and recycled `UILabel`s + bare `CALayer`s
/// sharing pre-rendered SF Symbol & avatar `CGImage` bitmaps.
struct PullRequestsUIKit: View {
    @State private var query = ""

    var body: some View {
        PullRequestsTableRepresentable()
            .ignoresSafeArea()
            .searchable(text: $query, prompt: "Title, repository, author, branch")
            .navigationBarTitleDisplayMode(.inline)
    }
}

private struct PullRequestsTableRepresentable: UIViewControllerRepresentable {
    func makeUIViewController(context: Context) -> NativePRTableController {
        NativePRTableController()
    }

    func updateUIViewController(_ uiViewController: NativePRTableController, context: Context) {}
}

private struct NativeBitmap {
    let image: CGImage
    let size: CGSize
    let scale: CGFloat
}

private struct NativeFonts {
    var caption = UIFont.preferredFont(forTextStyle: .caption1)
    var captionSemi = UIFont.preferredFont(forTextStyle: .caption1)
    var captionMedium = UIFont.preferredFont(forTextStyle: .caption1)
    var captionMono = UIFont.preferredFont(forTextStyle: .caption1)
    var captionDigits = UIFont.preferredFont(forTextStyle: .caption1)
    var caption2 = UIFont.preferredFont(forTextStyle: .caption2)
    var body = UIFont.preferredFont(forTextStyle: .body)
    var footnote = UIFont.preferredFont(forTextStyle: .footnote)
    var avatar = UIFont.systemFont(ofSize: 7.68, weight: .bold)
}

private struct NativePRCellModel {
    let pull: BenchPull
    let width: CGFloat
    let titleH: CGFloat
    let stateSym: NativeBitmap?
    let bylineIcon: NativeBitmap?
    let bylineText: String
    let bylineColor: UIColor
    let bylineFont: UIFont
    let failSym: NativeBitmap?
    let pendSym: NativeBitmap?
    let passSym: NativeBitmap?
    let whereSym: NativeBitmap?
    let whereText: String
    let whereColor: UIColor
    let fonts: NativeFonts
}

@MainActor
private final class NativePRTableController: UIViewController, UITableViewDataSource, UITableViewDelegate {
    private let tableView = UITableView(frame: .zero, style: .insetGrouped)
    private let requested = BenchPull.all(mine: false)
    private let mine = BenchPull.all(mine: true)

    private var fonts = NativeFonts()
    private var symbolCache: [String: NativeBitmap] = [:]
    private var avatarCache: [String: NativeBitmap] = [:]
    private var heightCache: [Int: CGFloat] = [:]
    private var cachedWidth: CGFloat = 0
    private var twoLineBodyHeight: CGFloat = 44

    override func viewDidLoad() {
        super.viewDidLoad()
        rebuildFonts()

        tableView.dataSource = self
        tableView.delegate = self
        tableView.frame = view.bounds
        tableView.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        tableView.cellLayoutMarginsFollowReadableWidth = false
        tableView.sectionFooterHeight = 14
        tableView.register(NativePRCell.self, forCellReuseIdentifier: NativePRCell.reuseID)
        tableView.register(NativePRHeaderView.self, forHeaderFooterViewReuseIdentifier: NativePRHeaderView.reuseID)
        tableView.refreshControl = UIRefreshControl()
        tableView.accessibilityIdentifier = "prs.uikit.list"
        view.addSubview(tableView)
    }

    private func rebuildFonts() {
        let t = traitCollection
        fonts.caption = UIFont.preferredFont(forTextStyle: .caption1, compatibleWith: t)
        let semiDesc = fonts.caption.fontDescriptor.addingAttributes([.traits: [UIFontDescriptor.TraitKey.weight: UIFont.Weight.semibold]])
        fonts.captionSemi = UIFont(descriptor: semiDesc, size: fonts.caption.pointSize)
        let medDesc = fonts.caption.fontDescriptor.addingAttributes([.traits: [UIFontDescriptor.TraitKey.weight: UIFont.Weight.medium]])
        fonts.captionMedium = UIFont(descriptor: medDesc, size: fonts.caption.pointSize)
        if let monoDesc = fonts.caption.fontDescriptor.withDesign(.monospaced) {
            fonts.captionMono = UIFont(descriptor: monoDesc, size: fonts.caption.pointSize)
        } else {
            fonts.captionMono = fonts.caption
        }
        let digitFeature: [UIFontDescriptor.FeatureKey: Int] = [
            .type: kNumberSpacingType, .selector: kMonospacedNumbersSelector,
        ]
        let digitDesc = semiDesc.addingAttributes([.featureSettings: [digitFeature]])
        fonts.captionDigits = UIFont(descriptor: digitDesc, size: fonts.caption.pointSize)
        fonts.caption2 = UIFont.preferredFont(forTextStyle: .caption2, compatibleWith: t)
        fonts.body = UIFont.preferredFont(forTextStyle: .body, compatibleWith: t)
        let sub = UIFont.preferredFont(forTextStyle: .subheadline, compatibleWith: t)
        let subSemi = sub.fontDescriptor.addingAttributes([.traits: [UIFontDescriptor.TraitKey.weight: UIFont.Weight.semibold]])
        fonts.footnote = UIFont(descriptor: subSemi, size: sub.pointSize)
        if let rounded = UIFont.systemFont(ofSize: 7.68, weight: .bold).fontDescriptor.withDesign(.rounded) {
            fonts.avatar = UIFont(descriptor: rounded, size: 7.68)
        }
        let sampleRect = ("Ag\nAg" as NSString).boundingRect(
            with: CGSize(width: CGFloat.greatestFiniteMagnitude, height: CGFloat.greatestFiniteMagnitude),
            options: [.usesLineFragmentOrigin, .usesFontLeading],
            attributes: [.font: fonts.body],
            context: nil
        )
        twoLineBodyHeight = max(ceil(fonts.body.lineHeight * 2), ceil(sampleRect.height))
        symbolCache.removeAll()
        avatarCache.removeAll()
        heightCache.removeAll()
    }

    private func symbol(_ name: String, pointSize: CGFloat, weight: UIImage.SymbolWeight, color: UIColor) -> NativeBitmap? {
        let key = "\(name)|\(Int(pointSize * 10))|\(weight.rawValue)|\(color.description)"
        if let cached = symbolCache[key] { return cached }
        let cfg = UIImage.SymbolConfiguration(pointSize: pointSize, weight: weight)
        guard let raw = UIImage(systemName: name, withConfiguration: cfg)?
            .withTintColor(color, renderingMode: .alwaysOriginal) else { return nil }
        let scale = traitCollection.displayScale > 0 ? traitCollection.displayScale : 3.0
        let fmt = UIGraphicsImageRendererFormat()
        fmt.scale = scale
        fmt.opaque = false
        let img = UIGraphicsImageRenderer(size: raw.size, format: fmt).image { _ in raw.draw(in: CGRect(origin: .zero, size: raw.size)) }
        guard let cg = img.cgImage else { return nil }
        let entry = NativeBitmap(image: cg, size: raw.size, scale: scale)
        symbolCache[key] = entry
        return entry
    }

    private func avatar(_ login: String) -> NativeBitmap? {
        if let cached = avatarCache[login] { return cached }
        let palette: [UIColor] = [
            .systemIndigo, .systemTeal, .systemPink, .systemOrange, .systemBlue,
            .systemPurple, .systemMint, .systemRed, .systemCyan, .systemBrown,
        ]
        let sum = login.lowercased().unicodeScalars.reduce(0) { ($0 &* 31 &+ Int($1.value)) & 0xFFFF }
        let tint = palette[sum % palette.count].resolvedColor(with: traitCollection)
        let letter = login.first.map { String($0).uppercased() } ?? "?"
        let size = CGSize(width: 16, height: 16)
        let scale = traitCollection.displayScale > 0 ? traitCollection.displayScale : 3.0
        let fmt = UIGraphicsImageRendererFormat()
        fmt.scale = scale
        fmt.opaque = false
        let img = UIGraphicsImageRenderer(size: size, format: fmt).image { _ in
            tint.setFill()
            UIBezierPath(ovalIn: CGRect(origin: .zero, size: size)).fill()
            let attrs: [NSAttributedString.Key: Any] = [.font: fonts.avatar, .foregroundColor: UIColor.white]
            let ts = (letter as NSString).size(withAttributes: attrs)
            (letter as NSString).draw(at: CGPoint(x: (16 - ts.width) / 2, y: (16 - ts.height) / 2), withAttributes: attrs)
        }
        guard let cg = img.cgImage else { return nil }
        let entry = NativeBitmap(image: cg, size: size, scale: scale)
        avatarCache[login] = entry
        return entry
    }

    private func contentWidth() -> CGFloat {
        let tableW = tableView.bounds.width > 0 ? tableView.bounds.width : (view.window?.windowScene?.screen.bounds.width ?? 393)
        return max(40, tableW - 40 - 34 - 16 - 8)
    }

    private func titleHeight(_ title: String, width: CGFloat) -> CGFloat {
        let rect = (title as NSString).boundingRect(
            with: CGSize(width: width, height: CGFloat.greatestFiniteMagnitude),
            options: [.usesLineFragmentOrigin, .usesFontLeading, .truncatesLastVisibleLine],
            attributes: [.font: fonts.body],
            context: nil
        )
        return max(ceil(fonts.body.lineHeight), min(ceil(rect.height), twoLineBodyHeight))
    }

    private func rowHeight(for pull: BenchPull) -> CGFloat {
        let width = contentWidth()
        if abs(width - cachedWidth) > 0.5 {
            cachedWidth = width
            heightCache.removeAll()
        }
        let key = pull.title.hashValue
        if let cached = heightCache[key] { return cached }
        let line1 = ceil(fonts.caption.lineHeight)
        let line2 = titleHeight(pull.title, width: width)
        let line3 = max(16, ceil(fonts.caption.lineHeight))
        let line4 = ceil(fonts.caption2.lineHeight)
        let h = 13 + line1 + 5 + line2 + 5 + line3 + 5 + line4 + 13
        heightCache[key] = h
        return h
    }

    func numberOfSections(in tableView: UITableView) -> Int { 2 }

    func tableView(_ tableView: UITableView, numberOfRowsInSection section: Int) -> Int {
        section == 0 ? requested.count : mine.count
    }

    func tableView(_ tableView: UITableView, estimatedHeightForRowAt indexPath: IndexPath) -> CGFloat {
        let pull = indexPath.section == 0 ? requested[indexPath.row] : mine[indexPath.row]
        return rowHeight(for: pull)
    }

    func tableView(_ tableView: UITableView, heightForRowAt indexPath: IndexPath) -> CGFloat {
        let pull = indexPath.section == 0 ? requested[indexPath.row] : mine[indexPath.row]
        return rowHeight(for: pull)
    }

    func tableView(_ tableView: UITableView, viewForHeaderInSection section: Int) -> UIView? {
        let header = tableView.dequeueReusableHeaderFooterView(withIdentifier: NativePRHeaderView.reuseID) as? NativePRHeaderView
            ?? NativePRHeaderView(reuseIdentifier: NativePRHeaderView.reuseID)
        let title = section == 0 ? "Review requested" : "Mine"
        let count = section == 0 ? requested.count : mine.count
        header.configure(title: title, detail: "\(count) of \(count * 2)", font: fonts.footnote)
        return header
    }

    func tableView(_ tableView: UITableView, heightForHeaderInSection section: Int) -> CGFloat {
        ceil(fonts.footnote.lineHeight) + 16
    }

    func tableView(_ tableView: UITableView, cellForRowAt indexPath: IndexPath) -> UITableViewCell {
        let cell = tableView.dequeueReusableCell(withIdentifier: NativePRCell.reuseID, for: indexPath) as? NativePRCell
            ?? NativePRCell(style: .default, reuseIdentifier: NativePRCell.reuseID)
        let showsAuthor = indexPath.section == 0
        let pull = showsAuthor ? requested[indexPath.row] : mine[indexPath.row]
        let width = contentWidth()

        let stateSym = symbol(
            pull.draft ? "pencil.circle" : "arrow.triangle.pull",
            pointSize: fonts.captionSemi.pointSize, weight: .semibold,
            color: (pull.draft ? UIColor.secondaryLabel : UIColor.systemGreen).resolvedColor(with: traitCollection)
        )
        let failSym = pull.failing > 0
            ? symbol("xmark.circle.fill", pointSize: fonts.captionSemi.pointSize, weight: .semibold, color: .systemRed) : nil
        let pendSym = pull.pending > 0
            ? symbol("clock.fill", pointSize: fonts.captionSemi.pointSize, weight: .semibold, color: .systemYellow) : nil
        let passSym = pull.passed > 0
            ? symbol("checkmark.circle.fill", pointSize: fonts.captionSemi.pointSize, weight: .semibold, color: .systemGreen) : nil

        let bylineIcon: NativeBitmap?
        let bylineText: String
        let bylineColor: UIColor
        let bylineFont: UIFont
        if showsAuthor {
            bylineIcon = avatar(pull.author)
            bylineText = pull.author
            bylineColor = .secondaryLabel
            bylineFont = fonts.caption
        } else {
            switch pull.review {
            case "approved":
                bylineIcon = symbol("checkmark.seal.fill", pointSize: fonts.captionMedium.pointSize, weight: .medium, color: .systemGreen)
                bylineText = "Approved"; bylineColor = .systemGreen; bylineFont = fonts.captionMedium
            case "changesRequested":
                let sym = "exclamationmark.bubble.fill"
                bylineIcon = symbol(sym, pointSize: fonts.captionMedium.pointSize, weight: .medium, color: .systemRed)
                bylineText = "Changes requested"; bylineColor = .systemRed; bylineFont = fonts.captionMedium
            case "reviewRequired":
                bylineIcon = symbol("eye", pointSize: fonts.captionMedium.pointSize, weight: .medium, color: .systemOrange)
                bylineText = "Review required"; bylineColor = .systemOrange; bylineFont = fonts.captionMedium
            default:
                bylineIcon = nil
                bylineText = pull.draft ? "Draft" : "Open"; bylineColor = .secondaryLabel; bylineFont = fonts.caption
            }
        }

        let hasPlace = !pull.places.isEmpty
        let whereColor: UIColor = hasPlace ? .secondaryLabel : .tertiaryLabel
        let whereSym = symbol(
            hasPlace ? "laptopcomputer" : "icloud",
            pointSize: fonts.caption2.pointSize, weight: .regular,
            color: whereColor.resolvedColor(with: traitCollection)
        )
        let whereText = pull.places.first.map { "Workspace on \($0)" } ?? "No workspace on any computer"

        cell.configure(NativePRCellModel(
            pull: pull, width: width, titleH: titleHeight(pull.title, width: width),
            stateSym: stateSym, bylineIcon: bylineIcon, bylineText: bylineText, bylineColor: bylineColor, bylineFont: bylineFont,
            failSym: failSym, pendSym: pendSym, passSym: passSym,
            whereSym: whereSym, whereText: whereText, whereColor: whereColor, fonts: fonts
        ))
        return cell
    }

    func tableView(
        _ tableView: UITableView, contextMenuConfigurationForRowAt indexPath: IndexPath, point: CGPoint
    ) -> UIContextMenuConfiguration? {
        let pull = indexPath.section == 0 ? requested[indexPath.row] : mine[indexPath.row]
        return UIContextMenuConfiguration(identifier: nil, previewProvider: nil) { _ in
            var actions = pull.places.map { place in
                UIAction(title: "Open Workspace on \(place)", image: UIImage(systemName: "laptopcomputer")) { _ in }
            }
            actions.append(UIAction(title: "Open on GitHub", image: UIImage(systemName: "safari")) { _ in })
            actions.append(UIAction(title: "Share", image: UIImage(systemName: "square.and.arrow.up")) { _ in })
            return UIMenu(title: "", children: actions)
        }
    }
}

@MainActor
private final class NativePRCell: UITableViewCell {
    static let reuseID = "NativePRCell"

    private let stateLayer = CALayer()
    private let bylineLayer = CALayer()
    private let failLayer = CALayer()
    private let pendLayer = CALayer()
    private let passLayer = CALayer()
    private let whereLayer = CALayer()

    private let repoLabel = UILabel()
    private let ageLabel = UILabel()
    private let titleLabel = UILabel()
    private let bylineLabel = UILabel()
    private let failLabel = UILabel()
    private let pendLabel = UILabel()
    private let passLabel = UILabel()
    private let whereLabel = UILabel()

    override init(style: UITableViewCell.CellStyle, reuseIdentifier: String?) {
        super.init(style: style, reuseIdentifier: reuseIdentifier)
        accessoryType = .disclosureIndicator
        let noActions: [String: any CAAction] = [
            "position": NSNull(), "bounds": NSNull(), "frame": NSNull(),
            "contents": NSNull(), "contentsScale": NSNull(), "hidden": NSNull(),
        ]
        for layer in [stateLayer, bylineLayer, failLayer, pendLayer, passLayer, whereLayer] {
            layer.actions = noActions
            layer.contentsGravity = .resizeAspect
            contentView.layer.addSublayer(layer)
        }
        for label in [repoLabel, ageLabel, titleLabel, bylineLabel, failLabel, pendLabel, passLabel, whereLabel] {
            label.backgroundColor = .clear
            label.isOpaque = false
            label.isUserInteractionEnabled = false
            contentView.addSubview(label)
        }
        repoLabel.lineBreakMode = .byTruncatingMiddle
        titleLabel.numberOfLines = 2
        titleLabel.lineBreakMode = .byTruncatingTail
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    func configure(_ model: NativePRCellModel) {
        let pull = model.pull
        let width = model.width
        let fonts = model.fonts
        let x0: CGFloat = 16
        var y: CGFloat = 13

        // Row 1: state icon + repo + spacer + age
        let line1H = ceil(fonts.caption.lineHeight)
        var x = x0
        if let s = model.stateSym {
            stateLayer.isHidden = false
            stateLayer.contents = s.image
            stateLayer.contentsScale = s.scale
            stateLayer.frame = CGRect(x: x, y: y + (line1H - s.size.height) / 2, width: s.size.width, height: s.size.height)
            x += s.size.width + 6
        } else {
            stateLayer.isHidden = true
        }
        ageLabel.font = fonts.caption
        ageLabel.textColor = .secondaryLabel
        ageLabel.text = pull.age
        let ageW = ceil((pull.age as NSString).size(withAttributes: [.font: fonts.caption]).width)
        ageLabel.frame = CGRect(x: x0 + width - ageW, y: y, width: ageW, height: line1H)

        repoLabel.font = fonts.captionMono
        repoLabel.textColor = .secondaryLabel
        repoLabel.text = pull.repository
        repoLabel.frame = CGRect(x: x, y: y, width: max(0, x0 + width - ageW - 4 - x), height: line1H)
        y += line1H + 5

        // Row 2: title (up to 2 lines)
        titleLabel.font = fonts.body
        titleLabel.textColor = .label
        titleLabel.text = pull.title
        titleLabel.frame = CGRect(x: x0, y: y, width: width, height: model.titleH)
        y += model.titleH + 5

        // Row 3: byline + spacer + checks
        let line3H = max(16, ceil(fonts.caption.lineHeight))
        var rx = x0 + width
        let digitH = ceil(fonts.captionDigits.lineHeight)
        func placeCheck(_ count: Int, _ sym: NativeBitmap?, _ layer: CALayer, _ label: UILabel) {
            guard count > 0, let sym else {
                layer.isHidden = true
                label.isHidden = true
                return
            }
            let txt = "\(count)"
            label.isHidden = false
            label.font = fonts.captionDigits
            label.textColor = .secondaryLabel
            label.text = txt
            let w = ceil((txt as NSString).size(withAttributes: [.font: fonts.captionDigits]).width)
            rx -= w
            label.frame = CGRect(x: rx, y: y + (line3H - digitH) / 2, width: w, height: digitH)
            rx -= 3 + sym.size.width
            layer.isHidden = false
            layer.contents = sym.image
            layer.contentsScale = sym.scale
            layer.frame = CGRect(x: rx, y: y + (line3H - sym.size.height) / 2, width: sym.size.width, height: sym.size.height)
            rx -= 8
        }
        placeCheck(pull.passed, model.passSym, passLayer, passLabel)
        placeCheck(pull.pending, model.pendSym, pendLayer, pendLabel)
        placeCheck(pull.failing, model.failSym, failLayer, failLabel)

        var lx = x0
        if let bi = model.bylineIcon {
            bylineLayer.isHidden = false
            bylineLayer.contents = bi.image
            bylineLayer.contentsScale = bi.scale
            bylineLayer.frame = CGRect(x: lx, y: y + (line3H - bi.size.height) / 2, width: bi.size.width, height: bi.size.height)
            lx += bi.size.width + 6
        } else {
            bylineLayer.isHidden = true
        }
        let bylineH = ceil(model.bylineFont.lineHeight)
        bylineLabel.font = model.bylineFont
        bylineLabel.textColor = model.bylineColor
        bylineLabel.text = model.bylineText
        bylineLabel.frame = CGRect(x: lx, y: y + (line3H - bylineH) / 2, width: max(0, rx - lx), height: bylineH)
        y += line3H + 5

        // Row 4: where line
        let line4H = ceil(fonts.caption2.lineHeight)
        var wx = x0
        if let ws = model.whereSym {
            whereLayer.isHidden = false
            whereLayer.contents = ws.image
            whereLayer.contentsScale = ws.scale
            whereLayer.frame = CGRect(x: wx, y: y + (line4H - ws.size.height) / 2, width: ws.size.width, height: ws.size.height)
            wx += ws.size.width + 4
        } else {
            whereLayer.isHidden = true
        }
        whereLabel.font = fonts.caption2
        whereLabel.textColor = model.whereColor
        whereLabel.text = model.whereText
        whereLabel.frame = CGRect(x: wx, y: y, width: max(0, x0 + width - wx), height: line4H)
    }
}

@MainActor
private final class NativePRHeaderView: UITableViewHeaderFooterView {
    static let reuseID = "NativePRHeaderView"
    private let titleLabel = UILabel()
    private let detailLabel = UILabel()

    override init(reuseIdentifier: String?) {
        super.init(reuseIdentifier: reuseIdentifier)
        titleLabel.textColor = .secondaryLabel
        detailLabel.textColor = .secondaryLabel
        detailLabel.textAlignment = .right
        contentView.addSubview(titleLabel)
        contentView.addSubview(detailLabel)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    func configure(title: String, detail: String, font: UIFont) {
        titleLabel.font = font
        detailLabel.font = font
        titleLabel.text = title
        detailLabel.text = detail
        setNeedsLayout()
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        let h = ceil(titleLabel.font.lineHeight)
        let y: CGFloat = 10
        let detailW = ceil(((detailLabel.text ?? "") as NSString).size(withAttributes: [.font: detailLabel.font!]).width)
        detailLabel.frame = CGRect(x: contentView.bounds.width - 20 - detailW, y: y, width: detailW, height: h)
        titleLabel.frame = CGRect(x: 20, y: y, width: max(0, detailLabel.frame.minX - 28), height: h)
    }
}
#endif
