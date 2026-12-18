//! Standalone tests for Rune, with the same public action queue as the OS adapter.
use rune::{
    Cx, El, Env, Runtime, ScrollSpec,
    accesskit::{Action, ActionData, Point},
    col,
};

#[derive(Default)]
struct State {
    received: Vec<usize>,
    disabled: bool,
    angle: f32,
}

fn view(state: &State, _: &mut Cx<State>) -> El {
    let items = (0..6).fold(col().w_full(), |column, index| {
        column.child(
            col()
                .key(format!("item{index}"))
                .role("button")
                .size(144., 32.)
                .disabled(index == 0 && state.disabled)
                .on_press(move |s: &mut State| s.received.push(index)),
        )
    });
    col().pl(100.).pt(100.).child(
        col()
            .key("feed")
            .size(144., 48.)
            .rotate(state.angle)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .child(items),
    )
}

fn open(angle: f32, disabled: bool) -> Runtime<State> {
    let mut rt = Runtime::new(
        State {
            angle,
            disabled,
            ..Default::default()
        },
        view,
        (400., 400.),
        Env::new(true, 2.),
    );
    for _ in 0..4 {
        rt.frame(0.);
    }
    rt
}

fn scroll(rt: &mut Runtime<State>, y: f64) {
    assert!(rt.accessibility_action(
        "feed",
        Action::SetScrollOffset,
        Some(ActionData::SetScrollOffset(Point { x: 0., y })),
    ));
    rt.frame(0.);
}

fn click(rt: &mut Runtime<State>, name: &str) {
    assert!(rt.accessibility_action(name, Action::Click, None));
    for _ in 0..4 {
        rt.frame(0.);
    }
}

#[test]
fn visible_partial_hidden_and_return() {
    for angle in [0., 0.3, -0.3] {
        let mut rt = open(angle, false);
        click(&mut rt, "item0");
        click(&mut rt, "item1");
        assert_eq!(rt.state.received, [0, 1], "visible and partial {angle}");
        scroll(&mut rt, 80.);
        click(&mut rt, "item0");
        assert_eq!(rt.state.received, [0, 1], "hidden {angle}");
        click(&mut rt, "item0");
        assert_eq!(rt.state.received, [0, 1, 0], "revealed {angle}");
        scroll(&mut rt, 80.);
        click(&mut rt, "item0");
        assert_eq!(rt.state.received, [0, 1, 0], "hidden again {angle}");
    }
}

#[test]
fn disabled_handler_neither_reveals_nor_fires() {
    let mut rt = open(0., true);
    scroll(&mut rt, 80.);
    assert!(rt.contains("item2", 110., 108.));
    assert!(!rt.accessibility_action("item0", Action::Click, None));
    rt.frame(0.);
    assert!(rt.state.received.is_empty());
    assert!(rt.contains("item2", 110., 108.));
}

#[test]
fn two_hidden_requests_in_one_turn_are_not_confirmation() {
    let mut rt = open(0., false);
    scroll(&mut rt, 80.);
    assert!(rt.accessibility_action("item0", Action::Click, None));
    click(&mut rt, "item0");
    assert!(rt.state.received.is_empty());
    assert!(rt.contains("item0", 110., 108.));
}
