// Compiled in the disposable Rune adapter only. Entries must be fixed-height
// and self-contained. The owning workspace retains the complete typed buffer.
use {
    crate::{
        Ui,
        render::{Painter, Place},
        theme::Palette,
    },
    moonframe_core::{List, RowHeights},
    rune::{El, GrowthSpec, col},
    std::{cell::RefCell, time::Instant},
};

pub(super) fn rows(list: &List, place: &Place, above: f32, below: f32) -> El {
    let RowHeights::Same(height) = list.row_height else {
        panic!("the bounds experiment requires a fixed pitch");
    };
    let owner = place.owner.to_owned();
    let id = list.id.clone();
    let path = place.path.clone();
    let (ink, parent, mounts) = (place.ink, place.parent, place.mounts);
    let start = list.start;
    // Absolute slot keys preserve the layout identity across refills. The
    // adapter still owns semantic anchoring and the original local action paths.
    col()
        .key("buffer")
        .pt(above)
        .pb(below)
        .growth(GrowthSpec::default())
        .virtual_rows(
            list.rows.len(),
            height,
            move |_: &Ui, i| (start + i).to_string().into(),
            move |ui: &Ui, i| {
                let began = Instant::now();
                let ws = ui.workspace();
                let Some(current) = ws.list(&owner, &id) else {
                    panic!("list removed while building its rows");
                };
                assert_eq!(current.start, start);
                let painter = Painter {
                    ui,
                    ws: &ws,
                    palette: Palette {
                        dark: ui.dark,
                        overrides: &ws.stylesheet().overrides,
                    },
                    floating: RefCell::default(),
                    stage: RefCell::default(),
                    problems: RefCell::default(),
                };
                let slot = Place {
                    owner: &owner,
                    path: format!("{path}/{i}"),
                    parent,
                    ink,
                    mounts,
                };
                let row = painter.node(&current.rows[i], &slot);
                assert!(painter.floating.borrow().is_empty());
                assert!(painter.stage.borrow().is_empty());
                assert!(painter.problems.borrow().is_empty());
                ui.probe.owner(&owner).rows(began, 1);
                row.h(height).w_full()
            },
        )
        .virtual_rows_version(start)
}
