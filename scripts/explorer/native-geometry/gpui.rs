use crate::e2e::{TestAppContext, Window, open};
use gpui_kit::{point, px, size};

const SOURCE: &str = r#"
return mod {
 init=function() return {log=""} end,
 update=function(s,m) s.log ..= m end,
 view=function(s)
  return ui.column {gap="none",
    ui.row {gap="none",
      ui.row {width=48,height=32,style={clip=true},
        ui.button {"Target",msg="T",style={width=160}}},
      ui.button {"Neighbor",msg="N",style={width=180}}},
    ui.column { class="feed", height=48,width=200,scroll=true,gap="none",
      ui.button {"First",msg="F",style={width=160,height=32}},
      ui.button {"Second",msg="S",style={width=160,height=32}},
      ui.button {"Third",msg="D",style={width=160,height=32}},
      ui.button {"Fourth",msg="E",style={width=160,height=32}}},
    ui.text("log:"..s.log)}
 end
}
"#;

fn sample(w: &mut Window<'_>, label: &str, x: f64, y: f64) {
    let id = w.cx.update(|win, _| {
        let update = win.probe_tree();
        let (id, n) = update
            .nodes
            .iter()
            .find(|(_, n)| n.label() == Some(label))
            .expect("button");
        let id = *id;
        let rect = n.bounds().unwrap();
        let tree = accesskit_consumer::Tree::new(update, true);
        let root = tree.state().root();
        let hit = root
            .node_at_point((x * 2., y * 2.).into(), &accesskit_consumer::common_filter)
            .is_some_and(|n| n.locate().0 == id);
        println!(
            "GEOM {label} {x} {y} {} {} {} {} {hit}",
            rect.x0, rect.y0, rect.x1, rect.y1
        );
        id
    });
    let before = w.log().len();
    w.cx.update(|win, cx| win.probe_press(id, cx));
    w.settle();
    let pressed = w.log()[before..].to_owned();
    let before = w.log().len();
    w.click_at(point(px(x as f32), px(y as f32)));
    println!(
        "DELIVERY {label} {x} {y} {:?} {:?}",
        pressed,
        &w.log()[before..]
    );
}
#[gpui_kit::test]
fn geometry_activation(cx: &mut TestAppContext) {
    let mut w = open(cx, SOURCE);
    w.cx.simulate_scale_factor_change(2.);
    w.cx.simulate_resize(size(px(480.), px(240.)));
    w.cx.simulate_accessibility_activation();
    w.settle();
    sample(&mut w, "Target", 20., 14.);
    sample(&mut w, "Target", 80., 14.);
    sample(&mut w, "Second", 20., 70.);
    sample(&mut w, "Second", 20., 88.);
    w.wheel("feed", 48.);
    sample(&mut w, "First", 20., 14.);
    sample(&mut w, "Second", 20., 38.);
    sample(&mut w, "Second", 20., 22.);
    sample(&mut w, "Third", 20., 64.);
}
