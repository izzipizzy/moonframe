//! Connect the retained patch to the watcher, then check the font at GPUI
//! prepaint and the hint's visible bounds on the first post-reload draw.
#[path = "fixture.rs"]
mod fixture;

use {
    crate::e2e::{
        TestAppContext,
        devtools_save::{
            check_hint, inspect, open_editor_in, reload::wait_for_change, request, source_folder,
        },
    },
    fixture::{Case, HINT},
    futures::StreamExt as _,
    gpui_kit::{AppContext as _, Bounds, Div, Global, Pixels, px},
    moonframe_core::{DEVTOOLS, ShellReload},
    std::{cell::RefCell, rc::Rc, time::Instant},
};

#[derive(Debug)]
struct Paint {
    weight: f32,
    line: Bounds<Pixels>,
    visible: Bounds<Pixels>,
    viewport: Bounds<Pixels>,
}

#[derive(Clone, Default)]
struct Fonts(Rc<RefCell<Vec<Paint>>>);
impl Global for Fonts {}

pub(crate) fn observe(element: Div, owner: &str, text: &str) -> Div {
    if owner != DEVTOOLS || text != HINT {
        return element;
    }
    element.on_children_prepainted(|bounds, window, cx| {
        if let Some(fonts) = cx.try_global::<Fonts>() {
            let [line] = bounds.as_slice() else {
                panic!("missing hint line")
            };
            let viewport = Bounds::new(Default::default(), window.viewport_size());
            fonts.0.borrow_mut().push(Paint {
                weight: window.text_style().font_weight.0,
                line: *line,
                visible: line.intersect(&window.content_mask().bounds),
                viewport,
            });
        }
    })
}

fn run(cx: &mut TestAppContext, case: Case) {
    let fonts = Fonts::default();
    cx.update(|cx| cx.set_global(fonts.clone()));
    let mut reviews = None;
    let (mut w, editor) = open_editor_in(cx, fixture::staged(source_folder()));
    let session = inspect(&mut w, editor, |agent| {
        let (agent, offer) = fixture::configure(agent);
        reviews = Some(offer);
        agent
    });
    session.resume();
    let root = w._folder.path();
    let file = fixture::target(root);
    let loaded = |w: &crate::e2e::Window<'_>, expected| {
        w.cx.read_entity(&w.app, |app, _| {
            fixture::loaded(&app.workspace, root, expected)
        });
    };
    loaded(&w, None);
    check_hint(&w, HINT);
    fixture::propose(&session.query, |value| request(&w, &session.client, value));
    let result = fixture::approve(reviews.unwrap().try_recv().unwrap(), root);
    w.cx.run_until_parked();
    let patch = result.try_recv().unwrap().unwrap();
    let (paths, mut reports) = w.app.update(w.cx, |app, cx| {
        app.watch_source_reload(file.clone(), cx).unwrap()
    });
    assert_eq!(fonts.0.borrow().last().unwrap().weight, 400.);
    fonts.0.borrow_mut().clear();
    let receipt = fixture::commit(root, patch, case);
    loaded(&w, None);
    if case == Case::Denied {
        assert!(fonts.0.borrow().is_empty());
        eprintln!(
            "review_gpui_us,Denied,{:?},{}",
            receipt.result,
            (receipt.received - receipt.start).as_micros()
        );
        return;
    }
    wait_for_change(&paths, &file);
    let foreground = w.cx.foreground_executor().clone();
    let (event, begin, end, frame, outcome) = foreground.block_test(reports.next()).unwrap();
    assert_eq!(outcome, ShellReload::Full);
    assert!(receipt.start <= event && event <= begin && receipt.received <= begin);
    w.cx.run_until_parked();
    let observed = Instant::now();
    assert_eq!(
        w.cx.read_entity(&w.app, |app, _| app.inspector.frame()),
        frame + 1
    );
    loaded(&w, case.weight());
    check_hint(&w, HINT);
    let recorded = fonts.0.borrow();
    let [paint] = recorded.as_slice() else {
        panic!("hint prepaints {recorded:?}")
    };
    assert_eq!(
        paint.weight,
        if case == Case::Approved {
            600.
        } else {
            700.
        }
    );
    assert_eq!(
        paint.visible.intersect(&paint.viewport),
        paint.line,
        "{paint:?}"
    );
    assert!(paint.visible.size.width > px(0.) && paint.visible.size.height > px(0.));
    let us = |at: Instant| (at - receipt.start).as_micros();
    eprintln!(
        "review_gpui_us,{case:?},{:?},{},{},{},{},{},{},{paint:?}",
        receipt.result,
        us(receipt.received),
        us(event),
        us(begin),
        us(end),
        us(observed),
        frame + 1
    );
}

#[gpui_kit::test]
fn approved(cx: &mut TestAppContext) {
    run(cx, Case::Approved);
}

#[gpui_kit::test]
fn conflict(cx: &mut TestAppContext) {
    run(cx, Case::Conflict);
}

#[gpui_kit::test]
fn denied(cx: &mut TestAppContext) {
    run(cx, Case::Denied);
}

#[gpui_kit::test]
fn replaced(cx: &mut TestAppContext) {
    run(cx, Case::Replaced);
}
