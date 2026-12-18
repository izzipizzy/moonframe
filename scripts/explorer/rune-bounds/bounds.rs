// Included by the scratch inbox test module in both builds.
#[test]
fn current_bounds() {
    let dir = folder(r#"
        return mod {
            init = function() return { cap=640 } end,
            update = function(s, msg)
                if msg == "more" then s.cap = 896
                elseif msg == "end" then s.target = 100000
                else return s, {{to="provider:test", msg={hit=msg}}} end
                return s
            end,
            view = function(s)
                return ui.column { grow=true, gap="none",
                    ui.list { grow=true, max_height=s.cap, id="threads",
                        count=100000, row_height=64, scroll_to=s.target,
                        row=function(i)
                            local id = "item/" .. i
                            return ui.row { msg=id, semantic={action="pick", id=id}, ui.text(id) }
                        end,
                    },
                }
            end,
        }
    "#);
    let ui = Ui::open(dir.path().to_owned(), None);
    let mut window = Runtime::new(ui, view, (400., 384.), Env::new(true, 1.));
    window.poll = Some(poll);
    const OWNER: &str = moonframe_core::SHELL;
    let verify = |window: &Runtime<Ui>, case: &str, offset: usize, height: usize| {
        let pos = position(window, OWNER).1;
        let ws = window.state.workspace();
        assert!(ws.problems().is_empty(), "{:?}", ws.problems());
        let Some(list) = ws.list(OWNER, "threads") else {
            panic!("missing list");
        };
        assert_eq!(pos.viewport[1], height as f32, "{case}");
        assert_eq!(pos.offset[1], offset as f32, "{case}");
        assert_eq!(pos.max[1], (6_400_000 - height) as f32, "{case}");
        let elements = window.elements();
        let mut found = Vec::new();
        for text in &elements {
            let Some(name) = text.text.as_deref().filter(|t| t.starts_with("item/")) else {
                continue;
            };
            let Some(row) = text.parent.and_then(|p| elements.get(p)) else {
                panic!("missing row");
            };
            if row.visible[3] > 0. && row.visible[2] > 0. && row.opacity > 0. {
                found.push((name.to_owned(), row.rect, row.visible));
            }
        }
        let mut expected = Vec::new();
        for i in offset / 64..(offset + height).div_ceil(64) {
            let name = format!("item/{}", i + 1);
            let Some(action) = list.rows[i - list.start].semantic_action() else {
                panic!("missing action");
            };
            assert_eq!(action.action, "pick");
            assert_eq!(action.id, name);
            let y = (i * 64) as f32 - offset as f32;
            let top = y.max(0.);
            let clipped = (y + 64.).min(height as f32) - top;
            expected.push((name, [0., y, 400., 64.], [0., top, 400., clipped]));
        }
        assert_eq!(found, expected, "{case}");
        eprintln!("bounds {case},{offset},{height},{},{},{},{},{},{}",
            pos.max[1], list.start, list.rows.len(), found.len(), found[0].0, found[0].1[1]);
    };
    let hit = |window: &mut Runtime<Ui>, y: f32, id: &str| {
        window.pointer_down(180., y);
        window.pointer_up(180., y);
        window.frame(FRAME);
        let effects = window.state.workspace_mut().take_outbox();
        assert_eq!(effects, vec![("test".to_owned(), OWNER.to_owned(), Data::map([("hit", Data::from(id))]))]);
        eprintln!("hit {y},{id}");
    };
    window.frame(FRAME);
    verify(&window, "initial", 0, 384);
    let (handle, _) = position(&window, OWNER);
    window.update(|_, tx| tx.scroll_to_instant(handle.clone(), 0., 523.));
    window.frame(FRAME);
    verify(&window, "scroll", 523, 384);
    window.set_viewport((400., 896.), 1.);
    window.frame(FRAME);
    verify(&window, "resize", 523, 640);
    hit(&mut window, 630., "item/19");
    window.update(|ui, tx| {
        ui.send(OWNER, OWNER, Data::from("more"));
        tx.instant();
    });
    window.frame(FRAME);
    verify(&window, "container", 523, 896);
    hit(&mut window, 890., "item/23");
    window.update(|ui, _| ui.send(OWNER, OWNER, Data::from("end")));
    window.frame(FRAME);
    window.frame(FRAME);
    verify(&window, "end", 6_400_000 - 896, 896);
    hit(&mut window, 890., "item/100000");
}

// Compare geometry and paint attributes in draw order. Glyph atlas offsets
// depend on which offscreen labels were shaped, so compare text separately.
fn scene(window: &Runtime<Ui>, seq: u64) {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut paint = DefaultHasher::new();
    for i in &window.instances {
        for a in [i.rect, i.radii, i.fill, i.border, i.params, i.clip] {
            a.map(f32::to_bits).hash(&mut paint);
        }
        i.fade.hash(&mut paint);
    }
    let mut labels = DefaultHasher::new();
    for el in window.elements() {
        if el.visible[2] > 0. && el.visible[3] > 0. && el.opacity > 0. && el.text.is_some() {
            el.text.hash(&mut labels);
            el.rect.map(f32::to_bits).hash(&mut labels);
            el.visible.map(f32::to_bits).hash(&mut labels);
        }
    }
    eprintln!("scene {seq},{},{:016x},{:016x}", window.instances.len(), labels.finish(), paint.finish());
}
