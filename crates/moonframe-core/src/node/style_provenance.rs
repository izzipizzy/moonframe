//! On-demand winning style provenance for a single [`Node`].
//!
//! Replays the exact cascade order of [`Stylesheet::resolve_in`] (part rules,
//! class rules in element order, each across component -> mod -> stylesheet
//! tiers and resting -> `:selected` -> `:<state>` -> `:focus` -> `:disabled`,
//! then inline `style`, then element-level props) only when requested by
//! inspection. Normal rendering never runs this code.

use {
    crate::{
        Border, Case, Color, Corners, Data, Direction, Font, FontSize, Gradient, Look, Node, Paint,
        Part, Rules, Shadow, Sides, Space, States, Style, Stylesheet, Surface, Tone, Transition,
        Variant, Weight,
    },
    std::{
        collections::{BTreeMap, HashSet},
        fmt::Write as _,
    },
};

const MAX_NAMES: usize = 32;
const MAX_NAME_BYTES: usize = 256;

/// Public-safe class names matching `workspace/explain.rs`.
fn public_class(name: &str) -> bool {
    matches!(
        name,
        "selected" | "tree-row" | "tree-selected" | "tree-ignored"
    )
}

/// Which cascade layer produced a winning property value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StyleTier {
    // keep-sorted start
    Component,
    Inline,
    Mod,
    Prop,
    Stylesheet,
    // keep-sorted end
}

impl StyleTier {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Component => "component",
            Self::Inline => "inline",
            Self::Mod => "mod",
            Self::Prop => "prop",
            Self::Stylesheet => "stylesheet",
        }
    }
}

/// One matched rule or override site in the cascade.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StyleRuleOrigin {
    pub tier: StyleTier,
    pub selector: String,
}

impl StyleRuleOrigin {
    pub fn data(&self) -> Data {
        Data::map([
            ("tier", Data::from(self.tier.as_str())),
            ("selector", Data::from(self.selector.as_str())),
        ])
    }
}

/// The winning rule or override for a single visual property.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PropertyWinner {
    pub property: &'static str,
    pub origin: StyleRuleOrigin,
    pub value: String,
    pub inherited: bool,
}

impl PropertyWinner {
    pub fn data(&self) -> Data {
        Data::map([
            ("property", Data::from(self.property)),
            ("tier", Data::from(self.origin.tier.as_str())),
            ("selector", Data::from(self.origin.selector.as_str())),
            ("value", Data::from(self.value.as_str())),
            ("inherited", Data::Bool(self.inherited)),
        ])
    }
}

/// Resolved style provenance for a single inspected node.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StyleProvenance {
    pub part: Option<&'static str>,
    pub classes: Vec<String>,
    pub classes_omitted: bool,
    pub states: States,
    pub focus_observed: bool,
    pub named_state: Option<String>,
    pub matched_rules: Vec<StyleRuleOrigin>,
    pub hover_rules: Vec<StyleRuleOrigin>,
    pub winners: Vec<PropertyWinner>,
}

impl StyleProvenance {
    /// Structured representation for causal explain payloads.
    pub fn data(&self) -> Data {
        let states = Data::map([
            ("selected", Data::Bool(self.states.selected)),
            (
                "focus",
                if self.focus_observed {
                    Data::Bool(self.states.focus)
                } else {
                    Data::Nil
                },
            ),
            ("disabled", Data::Bool(self.states.disabled)),
        ]);
        let winners: BTreeMap<String, Data> = self
            .winners
            .iter()
            .map(|winner| (winner.property.to_owned(), winner.data()))
            .collect();
        Data::map([
            ("part", self.part.map_or(Data::Nil, Data::from)),
            (
                "classes",
                Data::List(
                    self.classes
                        .iter()
                        .map(|class| Data::from(class.as_str()))
                        .collect(),
                ),
            ),
            ("classes_omitted", Data::Bool(self.classes_omitted)),
            ("states", states),
            (
                "named_state",
                self.named_state.as_deref().map_or(Data::Nil, Data::from),
            ),
            (
                "matched_rules",
                Data::List(
                    self.matched_rules
                        .iter()
                        .map(StyleRuleOrigin::data)
                        .collect(),
                ),
            ),
            (
                "hover_rules",
                Data::List(self.hover_rules.iter().map(StyleRuleOrigin::data).collect()),
            ),
            ("winners", Data::Map(winners)),
        ])
    }

    /// Concise human-readable summary of winning style rules for a pick report.
    pub fn summary(&self) -> Option<String> {
        if self.winners.is_empty() {
            return None;
        }
        let mut parts = Vec::with_capacity(self.winners.len().min(6));
        for winner in self.winners.iter().take(6) {
            let mut item = format!(
                "{}={} ({} {})",
                winner.property,
                winner.value,
                winner.origin.tier.as_str(),
                winner.origin.selector
            );
            if winner.inherited {
                item.push_str(", inherited");
            }
            parts.push(item);
        }
        let mut line = parts.join("; ");
        if self.winners.len() > 6 {
            let _ = write!(line, " (+{} more)", self.winners.len() - 6);
        }
        Some(line)
    }
}

impl Node {
    /// The stylesheet [`Part`] this node matches, if any.
    pub fn style_part(&self) -> Option<Part> {
        Some(match self {
            Self::Stack(stack) => match stack.direction {
                Direction::Row => Part::Row,
                Direction::Column => Part::Column,
            },
            Self::Panel(_) => Part::Panel,
            Self::Text(_) => Part::Text,
            Self::Button(_) => Part::Button,
            Self::Item(_) => Part::Item,
            Self::Badge(_) => Part::Badge,
            Self::Icon(_) => Part::Icon,
            Self::Image(_) => Part::Image,
            Self::Line(_) => Part::Line,
            Self::Paths(_) => Part::Paths,
            Self::RevisionTimeline(_) => Part::RevisionTimeline,
            Self::Hatch(_) => Part::Hatch,
            Self::Map(_) => Part::Map,
            Self::Terminal(_) => Part::Terminal,
            Self::Browser(_) => Part::Browser,
            Self::Document(_) => Part::Document,
            Self::Video(_) => Part::Video,
            Self::View(_) => Part::View,
            Self::Input(_) => Part::Input,
            Self::Markdown(_) => Part::Markdown,
            Self::Divider => Part::Divider,
            Self::Popover(_) => Part::Popover,
            Self::Overlay(_) => Part::Overlay,
            Self::List(_) => Part::List,
            Self::Split(_)
            | Self::Spacer
            | Self::Region(_)
            | Self::Mount(_)
            | Self::Instance(_)
            | Self::Problem(_) => return None,
        })
    }

    /// The [`Look`] (classes, inline style, named state, source line) of this node.
    pub fn style_look(&self) -> Option<&Look> {
        Some(match self {
            Self::Stack(stack) => &stack.look,
            Self::Panel(panel) => &panel.look,
            Self::Text(text) => &text.look,
            Self::Button(button) => &button.look,
            Self::Item(item) => &item.look,
            Self::Badge(badge) => &badge.look,
            Self::Icon(icon) => &icon.look,
            Self::Image(image) => &image.look,
            Self::Line(line) => &line.look,
            Self::Paths(paths) => &paths.look,
            Self::RevisionTimeline(timeline) => &timeline.look,
            Self::Hatch(hatch) => &hatch.look,
            Self::Map(map) => &map.look,
            Self::Terminal(terminal) => &terminal.look,
            Self::Browser(browser) => &browser.look,
            Self::Document(document) => &document.look,
            Self::Video(video) => &video.look,
            Self::View(view) => &view.look,
            Self::Input(input) => &input.look,
            Self::Markdown(markdown) => &markdown.look,
            Self::Popover(popover) => &popover.look,
            Self::Overlay(overlay) => &overlay.look,
            Self::List(list) => &list.look,
            Self::Split(_)
            | Self::Divider
            | Self::Spacer
            | Self::Region(_)
            | Self::Mount(_)
            | Self::Instance(_)
            | Self::Problem(_) => return None,
        })
    }

    /// The active pseudo-states of this node, combining built flags with an
    /// optional renderer-observed focus state.
    pub fn style_states(&self, focused: Option<bool>) -> States {
        let selected = match self {
            Self::Stack(stack) => stack.selected,
            Self::Item(item) => item.selected,
            _ => false,
        };
        let disabled = match self {
            Self::Button(button) => button.disabled,
            Self::Input(input) => input.disabled,
            Self::Stack(stack) => stack
                .extras
                .declaration
                .as_ref()
                .is_some_and(|decl| !decl.enabled),
            _ => false,
        };
        States {
            selected,
            focus: focused.unwrap_or(false),
            disabled,
        }
    }
}

struct TierProbe<'a> {
    tier: StyleTier,
    sheet: Stylesheet,
    local: &'a Rules,
    selectors: HashSet<String>,
    unused_part: Option<Part>,
}

impl<'a> TierProbe<'a> {
    fn from_components(sheet: &Stylesheet, empty: &'a Rules) -> Option<Self> {
        let selectors: HashSet<String> = sheet.components.selectors().into_iter().collect();
        if selectors.is_empty() {
            return None;
        }
        let unused_part = find_unused_part(&selectors);
        let mut probe_sheet = Stylesheet::default();
        probe_sheet.components = sheet.components.clone();
        Some(Self {
            tier: StyleTier::Component,
            sheet: probe_sheet,
            local: empty,
            selectors,
            unused_part,
        })
    }

    fn from_local(local: &'a Rules) -> Option<Self> {
        let selectors: HashSet<String> = local.selectors().into_iter().collect();
        if selectors.is_empty() {
            return None;
        }
        let unused_part = find_unused_part(&selectors);
        Some(Self {
            tier: StyleTier::Mod,
            sheet: Stylesheet::default(),
            local,
            selectors,
            unused_part,
        })
    }

    fn from_stylesheet(sheet: &Stylesheet, empty: &'a Rules) -> Option<Self> {
        let selectors: HashSet<String> = sheet.rules.selectors().into_iter().collect();
        if selectors.is_empty() {
            return None;
        }
        let unused_part = find_unused_part(&selectors);
        let mut probe_sheet = Stylesheet::default();
        probe_sheet.rules = sheet.rules.clone();
        Some(Self {
            tier: StyleTier::Stylesheet,
            sheet: probe_sheet,
            local: empty,
            selectors,
            unused_part,
        })
    }

    fn resolve_single(&self, base: ProbeBase<'_>, pseudo: Option<&str>) -> Style {
        let (part, look) = match base {
            ProbeBase::Part(part) => (part, Look::default()),
            ProbeBase::Class(class, fallback_part) => {
                let probe_part = self.unused_part.unwrap_or(fallback_part);
                (probe_part, Look {
                    class: vec![class.to_owned()],
                    ..Look::default()
                })
            },
        };
        let mut states = States::default();
        let mut look = look;
        match pseudo {
            None => {},
            Some("selected") => states.selected = true,
            Some("focus") => states.focus = true,
            Some("disabled") => states.disabled = true,
            Some(named) => look.state = Some(named.to_owned()),
        }
        let resolved = self.sheet.resolve_in(part, &look, states, self.local).base;
        // If all 33 parts happened to have rules, subtract the fallback part's resting style.
        if let ProbeBase::Class(_, fallback_part) = base
            && self.unused_part.is_none()
        {
            let baseline = self
                .sheet
                .resolve_in(
                    fallback_part,
                    &Look::default(),
                    States::default(),
                    self.local,
                )
                .base;
            return diff_style(&baseline, &resolved);
        }
        resolved
    }
}

#[derive(Clone, Copy)]
enum ProbeBase<'a> {
    Part(Part),
    Class(&'a str, Part),
}

fn find_unused_part(selectors: &HashSet<String>) -> Option<Part> {
    Part::NAMES
        .iter()
        .find(|name| {
            !selectors.contains(**name)
                && !selectors
                    .iter()
                    .any(|sel| sel.starts_with(&format!("{name}:")))
        })
        .and_then(|name| Part::parse(name))
}

fn format_selector(
    base: &str,
    pseudo: Option<&str>,
    private_class: bool,
    include_private: bool,
) -> String {
    let base = if private_class && !include_private {
        ".<private>"
    } else {
        base
    };
    match pseudo {
        None => base.to_owned(),
        Some(state) => format!("{base}:{state}"),
    }
}

/// Compute winning style provenance for `node` in `owner`'s stylesheet context.
///
/// `ancestors` are same-owner ancestor nodes (outermost first) used only to
/// resolve documented inheritable properties (`color`, `size`, `line_height`,
/// `font`) when `node` itself does not set them.
pub(crate) fn resolve_style_provenance(
    node: &Node,
    ancestors: &[&Node],
    sheet: &Stylesheet,
    local: &Rules,
    focused: Option<bool>,
    include_private: bool,
) -> StyleProvenance {
    let empty_rules = Rules::default();
    let probes: Vec<TierProbe<'_>> = [
        TierProbe::from_components(sheet, &empty_rules),
        TierProbe::from_local(local),
        TierProbe::from_stylesheet(sheet, &empty_rules),
    ]
    .into_iter()
    .flatten()
    .collect();

    let mut own = resolve_node_own(node, &probes, focused, include_private);
    if !ancestors.is_empty() {
        const INHERITABLE: &[&str] = &["color", "size", "line_height", "font"];
        let mut missing: Vec<&'static str> = INHERITABLE
            .iter()
            .copied()
            .filter(|prop| !own.winners.iter().any(|w| w.property == *prop))
            .collect();
        if !missing.is_empty() {
            for ancestor in ancestors.iter().rev() {
                if missing.is_empty() {
                    break;
                }
                let anc = resolve_node_own(ancestor, &probes, None, include_private);
                let mut still_missing = Vec::new();
                for prop in missing {
                    if let Some(winner) = anc.winners.iter().find(|w| w.property == prop) {
                        own.winners.push(PropertyWinner {
                            property: winner.property,
                            origin: winner.origin.clone(),
                            value: winner.value.clone(),
                            inherited: true,
                        });
                    } else {
                        still_missing.push(prop);
                    }
                }
                missing = still_missing;
            }
            own.winners.sort_by_key(|w| w.property);
        }
    }
    own
}

fn resolve_node_own(
    node: &Node,
    probes: &[TierProbe<'_>],
    focused: Option<bool>,
    include_private: bool,
) -> StyleProvenance {
    let part = node.style_part();
    let look = node.style_look();
    let states = node.style_states(focused);
    let mut matched_rules = Vec::new();
    let mut hover_rules = Vec::new();
    let mut winners: BTreeMap<&'static str, PropertyWinner> = BTreeMap::new();

    let (classes, classes_omitted) = match look {
        Some(look) => {
            let total = look.class.len();
            let kept: Vec<String> = look
                .class
                .iter()
                .take(MAX_NAMES)
                .filter(|name| {
                    name.len() <= MAX_NAME_BYTES && (include_private || public_class(name))
                })
                .cloned()
                .collect();
            let omitted = kept.len() != total;
            (kept, omitted)
        },
        None => (Vec::new(), false),
    };

    let named_state = look.and_then(|l| l.state.as_deref()).map(|s| {
        if include_private && s.len() <= MAX_NAME_BYTES {
            s.to_owned()
        } else {
            "<private>".to_owned()
        }
    });

    if let Some(part) = part {
        let mut bases: Vec<(ProbeBase<'_>, String, bool)> =
            vec![(ProbeBase::Part(part), part.name().to_owned(), false)];
        if let Some(look) = look {
            for class in &look.class {
                let is_private = !public_class(class) || class.len() > MAX_NAME_BYTES;
                bases.push((
                    ProbeBase::Class(class, part),
                    format!(".{class}"),
                    is_private,
                ));
            }
        }

        let raw_named = look.and_then(|l| l.state.as_deref());
        for (probe_base, raw_base, is_private) in bases {
            for probe in probes {
                // 1. Resting selector
                let resting_style = if probe.selectors.contains(&raw_base) {
                    let origin = StyleRuleOrigin {
                        tier: probe.tier,
                        selector: format_selector(&raw_base, None, is_private, include_private),
                    };
                    matched_rules.push(origin.clone());
                    let style = probe.resolve_single(probe_base, None);
                    record_style_winners(&mut winners, &style, &origin);
                    style
                } else {
                    Style::default()
                };

                // 2. Pseudo-states in exact `style.rs::resolve_in` order:
                //    :selected -> :<named_state> -> :focus -> :disabled
                let mut pseudos: Vec<(&str, &str)> = Vec::with_capacity(4);
                if states.selected {
                    pseudos.push(("selected", "selected"));
                }
                if let Some(named) = raw_named {
                    let display = if include_private && named.len() <= MAX_NAME_BYTES {
                        named
                    } else {
                        "<private>"
                    };
                    pseudos.push((named, display));
                }
                if states.focus {
                    pseudos.push(("focus", "focus"));
                }
                if states.disabled {
                    pseudos.push(("disabled", "disabled"));
                }

                for (raw_state, display_state) in pseudos {
                    let full_raw = format!("{raw_base}:{raw_state}");
                    if !probe.selectors.contains(&full_raw) {
                        continue;
                    }
                    let origin = StyleRuleOrigin {
                        tier: probe.tier,
                        selector: format_selector(
                            &raw_base,
                            Some(display_state),
                            is_private,
                            include_private,
                        ),
                    };
                    matched_rules.push(origin.clone());
                    let combined = probe.resolve_single(probe_base, Some(raw_state));
                    let delta = diff_style(&resting_style, &combined);
                    record_style_winners(&mut winners, &delta, &origin);
                }

                // 3. Hover rules (recorded separately — hover state is pointer-dependent).
                if !states.disabled {
                    let hover_raw = format!("{raw_base}:hover");
                    if probe.selectors.contains(&hover_raw) {
                        hover_rules.push(StyleRuleOrigin {
                            tier: probe.tier,
                            selector: format_selector(
                                &raw_base,
                                Some("hover"),
                                is_private,
                                include_private,
                            ),
                        });
                    }
                    let suffix = format!(":hover {raw_base}");
                    let mut within_matches: Vec<&str> = probe
                        .selectors
                        .iter()
                        .filter(|sel| sel.ends_with(&suffix))
                        .map(String::as_str)
                        .collect();
                    within_matches.sort_unstable();
                    for sel in within_matches {
                        let ancestor_raw = sel.strip_suffix(&suffix).unwrap_or_default();
                        let ancestor_private = ancestor_raw.starts_with('.')
                            && (!public_class(&ancestor_raw[1..])
                                || ancestor_raw.len() > MAX_NAME_BYTES);
                        let anc_disp = if ancestor_private && !include_private {
                            ".<private>"
                        } else {
                            ancestor_raw
                        };
                        let base_disp =
                            format_selector(&raw_base, None, is_private, include_private);
                        hover_rules.push(StyleRuleOrigin {
                            tier: probe.tier,
                            selector: format!("{anc_disp}:hover {base_disp}"),
                        });
                    }
                }
            }
        }
    }

    // 4. Inline `style` table on the element.
    if let Some(look) = look
        && look.style != Style::default()
    {
        let origin = StyleRuleOrigin {
            tier: StyleTier::Inline,
            selector: "style".to_owned(),
        };
        matched_rules.push(origin.clone());
        record_style_winners(&mut winners, &look.style, &origin);
    }

    // 5. Element-level prop overrides (highest precedence in both renderers).
    record_prop_winners(node, &mut matched_rules, &mut winners);

    StyleProvenance {
        part: part.map(Part::name),
        classes,
        classes_omitted,
        states,
        focus_observed: focused.is_some(),
        named_state,
        matched_rules,
        hover_rules,
        winners: winners.into_values().collect(),
    }
}

fn diff_style(base: &Style, over: &Style) -> Style {
    macro_rules! diff_field {
        ($field:ident) => {
            if over.$field != base.$field {
                over.$field.clone()
            } else {
                None
            }
        };
    }
    Style {
        background: diff_field!(background),
        gradient: diff_field!(gradient),
        color: diff_field!(color),
        border: diff_field!(border),
        border_color: diff_field!(border_color),
        radius: diff_field!(radius),
        padding: diff_sides(base.padding, over.padding),
        gap: diff_field!(gap),
        margin: diff_sides(base.margin, over.margin),
        shadow: diff_field!(shadow),
        size: diff_field!(size),
        line_height: diff_field!(line_height),
        weight: diff_field!(weight),
        font: diff_field!(font),
        case: diff_field!(case),
        opacity: diff_field!(opacity),
        width: diff_field!(width),
        height: diff_field!(height),
        transition: diff_field!(transition),
        delay: diff_field!(delay),
        clip: diff_field!(clip),
    }
}

fn diff_sides(base: Sides, over: Sides) -> Sides {
    Sides {
        top: (over.top != base.top).then_some(over.top).flatten(),
        right: (over.right != base.right).then_some(over.right).flatten(),
        bottom: (over.bottom != base.bottom)
            .then_some(over.bottom)
            .flatten(),
        left: (over.left != base.left).then_some(over.left).flatten(),
    }
}

fn set_winner(
    winners: &mut BTreeMap<&'static str, PropertyWinner>,
    property: &'static str,
    origin: &StyleRuleOrigin,
    value: String,
) {
    winners.insert(property, PropertyWinner {
        property,
        origin: origin.clone(),
        value,
        inherited: false,
    });
}

fn record_style_winners(
    winners: &mut BTreeMap<&'static str, PropertyWinner>,
    style: &Style,
    origin: &StyleRuleOrigin,
) {
    if let Some(v) = style.background {
        set_winner(winners, "background", origin, fmt_color(v));
    }
    if let Some(v) = style.gradient {
        set_winner(winners, "gradient", origin, fmt_gradient(v));
    }
    if let Some(v) = style.color {
        set_winner(winners, "color", origin, fmt_color(v));
    }
    if let Some(v) = style.border {
        set_winner(winners, "border", origin, v.name().to_owned());
    }
    if let Some(v) = style.border_color {
        set_winner(winners, "border_color", origin, fmt_color(v));
    }
    if let Some(v) = style.radius {
        set_winner(winners, "radius", origin, fmt_corners(v));
    }
    if !style.padding.is_empty() {
        set_winner(winners, "padding", origin, fmt_sides(style.padding));
    }
    if let Some(v) = style.gap {
        set_winner(winners, "gap", origin, fmt_px(v));
    }
    if !style.margin.is_empty() {
        set_winner(winners, "margin", origin, fmt_sides(style.margin));
    }
    if let Some(v) = &style.shadow {
        set_winner(winners, "shadow", origin, fmt_shadow(v));
    }
    if let Some(v) = style.size {
        set_winner(winners, "size", origin, fmt_font_size(v));
    }
    if let Some(v) = style.line_height {
        set_winner(winners, "line_height", origin, fmt_num(v));
    }
    if let Some(v) = style.weight {
        set_winner(winners, "weight", origin, v.name().to_owned());
    }
    if let Some(v) = style.font {
        set_winner(winners, "font", origin, fmt_font(v));
    }
    if let Some(v) = style.case {
        set_winner(winners, "case", origin, fmt_case(v));
    }
    if let Some(v) = style.opacity {
        set_winner(winners, "opacity", origin, fmt_num(v));
    }
    if let Some(v) = style.width {
        set_winner(winners, "width", origin, fmt_px(v));
    }
    if let Some(v) = style.height {
        set_winner(winners, "height", origin, fmt_px(v));
    }
    if let Some(v) = style.transition {
        set_winner(winners, "transition", origin, fmt_transition(v));
    }
    if let Some(v) = style.delay {
        set_winner(winners, "delay", origin, format!("{}ms", v.as_millis()));
    }
    if let Some(v) = style.clip {
        set_winner(winners, "clip", origin, v.to_string());
    }
}

fn record_prop_winners(
    node: &Node,
    matched_rules: &mut Vec<StyleRuleOrigin>,
    winners: &mut BTreeMap<&'static str, PropertyWinner>,
) {
    let mut prop = |property: &'static str, selector: &str, value: String| {
        let origin = StyleRuleOrigin {
            tier: StyleTier::Prop,
            selector: selector.to_owned(),
        };
        matched_rules.push(origin.clone());
        set_winner(winners, property, &origin, value);
    };
    let mut record_frame = |frame: &crate::Frame| {
        if let Some(surface) = frame.surface {
            prop("background", "prop.surface", fmt_surface(surface));
        }
        if let Some(border) = frame.border {
            prop("border", "prop.border", fmt_border(border));
        }
        if let Some(padding) = frame.padding {
            prop("padding", "prop.padding", fmt_space(padding));
        }
        if let Some(gap) = frame.gap {
            prop("gap", "prop.gap", fmt_space(gap));
        }
        if let Some(width) = frame.width {
            prop("width", "prop.width", fmt_px(width));
        }
        if let Some(height) = frame.height {
            prop("height", "prop.height", fmt_px(height));
        }
    };
    match node {
        Node::Text(text) => {
            if let Some(tone) = text.tone {
                prop("color", "prop.tone", fmt_tone(tone));
            }
            if let Some(size) = text.size {
                prop("size", "prop.size", fmt_font_size(size));
            }
            if let Some(weight) = text.weight {
                prop("weight", "prop.weight", fmt_weight(weight));
            }
        },
        Node::Badge(badge) => {
            if let Some(tone) = badge.tone {
                prop("color", "prop.tone", fmt_tone(tone));
            }
        },
        Node::Icon(icon) => {
            if let Some(tone) = icon.tone {
                prop("color", "prop.tone", fmt_tone(tone));
            }
            if let Some(size) = icon.size {
                prop("size", "prop.size", fmt_font_size(size));
            }
        },
        Node::Markdown(md) => {
            if let Some(tone) = md.tone {
                prop("color", "prop.tone", fmt_tone(tone));
            }
            if let Some(size) = md.size {
                prop("size", "prop.size", fmt_font_size(size));
            }
        },
        Node::Button(button) => {
            if button.variant != Variant::Normal {
                prop("variant", "prop.variant", button.variant.name().to_owned());
            }
        },
        Node::Stack(stack) => record_frame(&stack.frame),
        Node::Panel(panel) => record_frame(&panel.frame),
        Node::Image(image) => {
            if let Some(width) = image.width {
                prop("width", "prop.width", fmt_px(width));
            }
            if let Some(height) = image.height {
                prop("height", "prop.height", fmt_px(height));
            }
        },
        Node::Input(input) => {
            if let Some(width) = input.width {
                prop("width", "prop.width", fmt_px(width));
            }
        },
        _ => {},
    }
}

fn fmt_color(color: Color) -> String {
    let base = match color.paint {
        Paint::Token(token) => token.name().to_owned(),
        Paint::Fixed(shade) if shade.light == shade.dark => format!("#{:08x}", shade.light),
        Paint::Fixed(shade) => format!("light:#{:08x}/dark:#{:08x}", shade.light, shade.dark),
    };
    if (color.alpha - 1.0).abs() < 1e-4 {
        base
    } else {
        format!("{base}/{}", (color.alpha * 100.0).round() as i32)
    }
}

fn fmt_gradient(gradient: Gradient) -> String {
    format!(
        "{}deg, {}, {}",
        fmt_num(gradient.angle),
        fmt_color(gradient.from),
        fmt_color(gradient.to)
    )
}

fn fmt_corners(corners: Corners) -> String {
    if let Some(u) = corners.uniform() {
        fmt_px(u)
    } else {
        format!(
            "{} {} {} {}",
            fmt_px(corners.top_left),
            fmt_px(corners.top_right),
            fmt_px(corners.bottom_right),
            fmt_px(corners.bottom_left)
        )
    }
}

fn fmt_sides(sides: Sides) -> String {
    let mut parts = Vec::with_capacity(4);
    if let Some(t) = sides.top {
        parts.push(format!("top:{}", fmt_px(t)));
    }
    if let Some(r) = sides.right {
        parts.push(format!("right:{}", fmt_px(r)));
    }
    if let Some(b) = sides.bottom {
        parts.push(format!("bottom:{}", fmt_px(b)));
    }
    if let Some(l) = sides.left {
        parts.push(format!("left:{}", fmt_px(l)));
    }
    parts.join(" ")
}

fn fmt_shadow(shadow: &Shadow) -> String {
    match shadow {
        Shadow::Preset(preset) => preset.name().to_owned(),
        Shadow::Layers(layers) => format!("{} layers", layers.len()),
    }
}

fn fmt_font_size(size: FontSize) -> String {
    match size {
        FontSize::Step(step) => step.name().to_owned(),
        FontSize::Pixels(px) => fmt_px(px),
    }
}

fn fmt_transition(transition: Transition) -> String {
    format!(
        "{} {}ms",
        transition.kind.name(),
        transition.duration.as_millis()
    )
}

fn fmt_font(font: Font) -> String {
    font.name().to_owned()
}

fn fmt_case(case: Case) -> String {
    case.name().to_owned()
}

fn fmt_tone(tone: Tone) -> String {
    tone.name().to_owned()
}

fn fmt_weight(weight: Weight) -> String {
    weight.name().to_owned()
}

fn fmt_space(space: Space) -> String {
    format!("{} ({})", space.name(), fmt_px(space.pixels()))
}

fn fmt_surface(surface: Surface) -> String {
    surface.name().to_owned()
}

fn fmt_border(border: Border) -> String {
    border.name().to_owned()
}

fn fmt_px(value: f32) -> String {
    format!("{}px", fmt_num(value))
}

fn fmt_num(value: f32) -> String {
    if (value - value.round()).abs() < 1e-4 {
        format!("{}", value.round() as i64)
    } else {
        format!("{value:.2}")
    }
}
