//! Evidence for one width predicate. A virtual list can share this value
//! across its rows. Only the trusted prelude can construct the userdata.
use {
    crate::{
        Data, Error, Node,
        read::{Cx, Read},
    },
    mlua::{Lua, UserData, UserDataFields, Value},
    std::{fmt, sync::Arc},
};

#[derive(Clone, PartialEq)]
pub struct WidthDecision(Arc<Decision>);

#[derive(PartialEq)]
struct Decision {
    feature: String,
    public: bool,
    constant: Option<String>,
    minimum: f64,
    input: Input,
    shown: bool,
    fallback: bool,
    line: Option<u32>,
}

#[derive(PartialEq)]
enum Input {
    Prop(f64),
    Band,
    Measured(f64),
    Unknown,
}

impl fmt::Debug for WidthDecision {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("WidthDecision(..)")
    }
}

impl UserData for WidthDecision {
    fn add_fields<F: UserDataFields<Self>>(fields: &mut F) {
        fields.add_field_method_get("shown", |_, decision| Ok(decision.0.shown));
        fields.add_field_method_get("fixed", |_, decision| {
            Ok(matches!(decision.0.input, Input::Prop(_) | Input::Band))
        });
    }
}

impl Read for WidthDecision {
    fn read(value: &Value, cx: &Cx) -> Result<Self, Error> {
        if let Value::UserData(data) = value
            && let Ok(decision) = data.borrow::<Self>()
        {
            return Ok(decision.clone());
        }
        Err(cx.fail("expected the result of ui.width_decision"))
    }
}

impl WidthDecision {
    /// Verify that two public, numeric decisions differ only in their
    /// threshold and result. Returns (shown before, shown after, measured).
    /// A host must independently verify the source edit and its authority.
    pub fn threshold_transition(
        &self,
        next: &Self,
        feature: &str,
        from: u32,
        to: u32,
    ) -> Option<(bool, bool, bool)> {
        let (a, b) = (&self.0, &next.0);
        if !a.public
            || !b.public
            || a.feature != feature
            || b.feature != feature
            || a.line.is_none()
            || a.line != b.line
            || a.constant.is_none()
            || a.constant != b.constant
            || a.minimum != f64::from(from)
            || b.minimum != f64::from(to)
            || a.input != b.input
            || a.fallback != b.fallback
        {
            return None;
        }
        let measured = match a.input {
            Input::Measured(_) => true,
            Input::Prop(_) => false,
            Input::Band | Input::Unknown => return None,
        };
        Some((a.shown, b.shown, measured))
    }

    pub(crate) fn recorder(lua: &Lua) -> mlua::Result<mlua::Function> {
        type Args = (
            String,
            bool,
            Option<String>,
            f64,
            Option<f64>,
            Option<bool>,
            Option<f64>,
            Option<u32>,
            bool,
        );
        lua.create_function(
            |_, (feature, public, constant, minimum, prop, band, measured, line, fallback): Args| {
                let (input, shown) = if let Some(width) = prop {
                    (Input::Prop(width), width >= minimum)
                } else if let Some(shown) = band {
                    (Input::Band, shown)
                } else if let Some(width) = measured {
                    (Input::Measured(width), width >= minimum)
                } else {
                    (Input::Unknown, fallback)
                };
                Ok(Self(Arc::new(Decision {
                    feature,
                    public,
                    constant,
                    minimum,
                    input,
                    shown,
                    fallback,
                    line,
                })))
            },
        )
    }
}

fn points(value: f64) -> Data {
    if value.fract() == 0.0 {
        Data::Integer(value as i64)
    } else {
        Data::Number(value)
    }
}

impl Decision {
    // A declared source hint, never authorization to edit. Only resolve
    // unambiguous literal lines in the loaded owner, without reading disk.
    fn minimum_line(&self, source: &str) -> Option<i64> {
        let constant = self.constant.as_deref()?;
        if source.len() > 256 * 1024 {
            return None;
        }
        let prefix = format!("local {constant} = ");
        let mut sites = source
            .lines()
            .enumerate()
            .filter_map(|(index, line)| line.strip_prefix(&prefix).map(|value| (index, value)));
        let (index, value) = sites.next()?;
        (value == self.minimum.to_string() && sites.next().is_none()).then_some(index as i64 + 1)
    }

    fn report(&self, source: Option<&str>) -> Data {
        let (input, width) = match self.input {
            Input::Prop(width) => ("prop", Some(width)),
            Input::Measured(width) => ("measured", Some(width)),
            Input::Band => ("band", None),
            Input::Unknown => ("unknown", None),
        };
        let mut fields = vec![
            ("feature", Data::from(self.feature.as_str())),
            ("minimum", points(self.minimum)),
            ("input", Data::from(input)),
            ("shown", Data::Bool(self.shown)),
        ];
        if let Some(width) = width {
            fields.push(("width", points(width)));
            fields.push((
                "comparison",
                Data::from(if self.shown {
                    ">="
                } else {
                    "<"
                }),
            ));
        }
        if let Some(line) = self.line {
            fields.push(("line", Data::Integer(line.into())));
            if let Some(site) = source.and_then(|text| self.minimum_line(text)) {
                fields.push(("minimum_line", Data::Integer(site)));
            }
        }
        Data::map(fields)
    }
}

impl Node {
    /// Cheap eligibility test for native picking. Does not build the report.
    pub fn has_public_layout(&self) -> bool {
        self.width_decision()
            .is_some_and(|decision| decision.public)
    }

    /// Only the public width rule on this checked node. No message, target,
    /// key or operation authority. Hosts must bind the node to the picked draw.
    pub fn public_layout(&self) -> Option<Data> {
        self.layout_report(None, None)
    }

    fn width_decision(&self) -> Option<&Decision> {
        Some(&self.control_extras()?.layout.as_ref()?.0)
    }

    pub(crate) fn layout_report(&self, grant: Option<&str>, source: Option<&str>) -> Option<Data> {
        let decision = self.width_decision()?;
        (decision.public
            || grant.and_then(|s| s.strip_prefix("layout.")) == Some(&decision.feature))
        .then(|| decision.report(source))
    }
}
