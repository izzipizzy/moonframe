use accesskit_consumer::{NodeRef, Tree, TreeChangeHandler, common_filter};
use rune::{
    AccessibilityLink, Cx, El, Env, Runtime, ScrollSpec,
    accesskit::{Action, ActionData, Point},
    col,
};

#[derive(Clone, Copy, Debug)]
enum Transform {
    Plain,
    Zoom,
    Turn,
    Group,
    Skipped,
}
struct Model {
    transform: Transform,
    receipt: usize,
}

fn view(s: &Model, _: &mut Cx<Model>) -> El {
    let rows = (0..6).fold(col().w_full(), |c, i| {
        c.child(
            col()
                .key(format!("b{i}"))
                .role("button")
                .size(144., 40.)
                .on_press(move |m: &mut Model| m.receipt = i + 1),
        )
    });
    let list = col()
        .key("scroll")
        .size(144., 80.)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(rows);
    let list = match s.transform {
        Transform::Plain => list,
        Transform::Zoom => list.scale(1.5),
        Transform::Turn => list.scale(1.5).rotate(0.3),
        Transform::Group => col()
            .key("wrapper")
            .size(144., 80.)
            .scale(1.5)
            .rotate(-0.3)
            .child(list),
        Transform::Skipped => col().size(144., 80.).scale(1.5).rotate(-0.3).child(list),
    };
    col().pl(100.).pt(100.).child(list)
}

#[derive(Default)]
struct Changes(Vec<String>);
impl TreeChangeHandler for Changes {
    fn node_added(&mut self, n: &NodeRef) {
        self.0.push(format!("+{:?}", n.author_id()));
    }
    fn node_updated(&mut self, _: &NodeRef, n: &NodeRef) {
        self.0.push(n.author_id().unwrap_or("?").to_string());
    }
    fn focus_moved(&mut self, _: Option<&NodeRef>, _: Option<&NodeRef>) {
        self.0.push("focus".into());
    }
    fn node_removed(&mut self, n: &NodeRef) {
        self.0.push(format!("-{:?}", n.author_id()));
    }
}

const KEYS: [&str; 6] = ["b0", "b1", "b2", "b3", "b4", "b5"];
fn hit(tree: &Tree, x: f64, y: f64) -> char {
    let root = tree.state().root();
    let Some(found) = root.node_at_point(
        root.transform().inverse()
            * Point {
                x: x * 2.,
                y: y * 2.,
            },
        &common_filter,
    ) else {
        return '.';
    };
    std::iter::successors(Some(found), |n| n.parent())
        .find_map(|n| KEYS.iter().position(|k| Some(*k) == n.author_id()))
        .map_or('.', |i| (b'0' + i as u8) as char)
}

#[test]
fn geometry_scroll() {
    for transform in [
        Transform::Plain,
        Transform::Zoom,
        Transform::Turn,
        Transform::Group,
        Transform::Skipped,
    ] {
        let mut rt = Runtime::new(
            Model {
                transform,
                receipt: 0,
            },
            view,
            (400., 400.),
            Env::new(true, 2.),
        );
        for _ in 0..4 {
            rt.frame(0.);
        }
        let mut link = AccessibilityLink::new();
        link.activate();
        let mut tree = Tree::new(link.service(&mut rt, "Geometry").unwrap(), true);
        for (step, offset) in [0., 60., 120., 0.].into_iter().enumerate() {
            let mut changes = Changes::default();
            if step > 0 {
                assert!(rt.accessibility_action(
                    "scroll",
                    Action::SetScrollOffset,
                    Some(ActionData::SetScrollOffset(Point { x: 0., y: offset }))
                ));
                rt.frame(0.);
                let delta = link.service(&mut rt, "Geometry").expect("scroll update");
                tree.update_and_process_changes(delta, &mut changes);
            }
            let update = rt.accessibility_tree();
            let scroll = update
                .nodes
                .iter()
                .find(|(_, n)| n.author_id() == Some("scroll"))
                .unwrap()
                .1
                .clone();
            println!(
                "SCROLL {transform:?} {offset} {:?} {:?} {:?} {:?}",
                changes.0,
                scroll.scroll_y(),
                scroll.bounds(),
                scroll.transform()
            );
            let fresh = Tree::new(update, true);
            for x in [73., 111., 173., 233., 269.] {
                let mut pointer = String::new();
                let mut live = String::new();
                let mut full = String::new();
                for y in (3..400).step_by(8) {
                    pointer.push(
                        KEYS.iter()
                            .position(|k| rt.contains(k, x as f32, y as f32))
                            .map_or('.', |i| (b'0' + i as u8) as char),
                    );
                    live.push(hit(&tree, x, y as f64));
                    full.push(hit(&fresh, x, y as f64));
                }
                println!("GRID {transform:?} {offset} {x} {pointer} {live} {full}");
            }
        }
        for id in ["b0", "b4"] {
            let accepted = rt.accessibility_action(id, Action::Click, None);
            rt.frame(0.);
            println!("ACTION {transform:?} {id} {accepted} {}", rt.state.receipt);
        }
    }
}
