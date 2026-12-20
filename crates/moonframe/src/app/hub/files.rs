//! Per-window projection of shared `files` provider snapshots.
//!
//! Each window keeps its own Explorer filter results under `window_filters`
//! in the shared provider snapshot; this projects only the receiving window's
//! results into `filters` and strips the rest.

use {moonframe_core::Data, std::collections::BTreeMap};

/// Projects a `files` snapshot for `window`, keeping only that window's
/// filter results under `filters` and stripping other windows' filters.
pub(super) fn for_window(data: &Data, window: u64) -> Data {
    let Data::Map(fields) = data else {
        return data.clone();
    };
    let mut out = fields.clone();
    let scoped = out.remove("window_filters").and_then(|value| match value {
        Data::Map(mut by_window) => by_window.remove(&window.to_string()),
        _ => None,
    });
    if let Some(Data::Map(window_filters)) = scoped {
        let mut merged = match out.get("filters") {
            Some(Data::Map(shared)) => shared.clone(),
            _ => BTreeMap::new(),
        };
        merged.extend(window_filters);
        out.insert("filters".to_owned(), Data::Map(merged));
    }
    Data::Map(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projects_each_windows_filters_without_leaking_siblings() {
        let snapshot = Data::map([
            ("available", Data::Bool(true)),
            ("filters", Data::map([("shared", Data::from("keep"))])),
            (
                "window_filters",
                Data::map([
                    ("0", Data::map([("explorer", Data::from("alpha"))])),
                    ("1", Data::map([("explorer", Data::from("beta"))])),
                ]),
            ),
        ]);

        let zero = for_window(&snapshot, 0);
        let one = for_window(&snapshot, 1);
        let two = for_window(&snapshot, 2);

        assert!(zero.get("window_filters").is_none());
        assert!(one.get("window_filters").is_none());
        assert!(two.get("window_filters").is_none());
        assert_eq!(
            zero.get("filters").and_then(|f| f.get("explorer")),
            Some(&Data::from("alpha"))
        );
        assert_eq!(
            one.get("filters").and_then(|f| f.get("explorer")),
            Some(&Data::from("beta"))
        );
        assert_eq!(two.get("filters").and_then(|f| f.get("explorer")), None);
        assert_eq!(
            two.get("filters").and_then(|f| f.get("shared")),
            Some(&Data::from("keep"))
        );
    }
}
