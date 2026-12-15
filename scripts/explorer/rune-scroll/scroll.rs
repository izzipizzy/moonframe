// Included inside the disposable tests::inbox module.
const DT: f64 = 1. / 120.;
const ROOT: &str = moonframe_core::SHELL;

fn scroll_check(window: &Runtime<Ui>, frame: usize, offset: i32, name_box: [f32; 4]) -> bool {
    let pos = position(window, ROOT).1;
    assert_eq!(pos.offset[1], offset as f32, "frame {frame}");
    assert_eq!(pos.viewport[1], 384.);
    assert_eq!(pos.max[1], 6_399_616.);
    let ws = window.state.workspace();
    assert!(ws.problems().is_empty(), "{:?}", ws.problems());
    let list = ws.list(ROOT, "threads").unwrap();
    let mut absent = Vec::new();
    let mut missing = Vec::new();
    let mut expected = Vec::new();
    let [x, inset, _, height] = name_box;
    for i in offset / 64..=(offset + 383) / 64 {
        let id = format!("thread/{i}");
        let row = (i as usize)
            .checked_sub(list.start)
            .and_then(|n| list.rows.get(n));
        if let Some(row) = row {
            assert_eq!(row.semantic_action().unwrap().id, id);
        } else {
            absent.push(i.to_string());
        }
        let y = (64 * i - offset) as f32 + inset;
        let top = y.max(0.);
        let h = (y + height).min(384.) - top;
        if h > 0. {
            if row.is_some() {
                expected.push((id, x, top, h));
            } else {
                missing.push(i.to_string());
            }
        }
    }
    let found: Vec<_> = window
        .elements()
        .into_iter()
        .filter_map(|el| {
            let id = el.text?;
            let [left, top, w, h] = el.visible;
            (id.starts_with("thread/") && h > 0. && w > 0. && el.opacity > 0.)
                .then_some((id, left, top, h))
        })
        .collect();
    assert_eq!(found, expected, "frame {frame} at {offset}");
    if window.state.probe.early {
        assert!(absent.is_empty(), "{frame}: {absent:?}");
    }
    eprintln!(
        "visible {frame},{offset},{},{},{},{},{},{},{}",
        list.start,
        list.rows.len(),
        found.len(),
        found.first().unwrap().0,
        found.last().unwrap().0,
        absent.join("|"),
        missing.join("|")
    );
    if std::env::var_os("RUNE_CLICK").is_none() {
        scene(window, frame as u64);
    }
    !absent.is_empty()
}

#[test]
fn continuous_scroll() {
    let dir = folder(
        r#"
        local conversations = use "conversation-list"
        return mod {
            init = function() return {} end,
            update = function(s, msg)
                return s, {{to="provider:test", msg={hit=msg.select}}}
            end,
            view = function(_, app)
                return ui.column { grow=true, gap="none",
                    conversations { list_id="threads", conversations=app.left or {},
                        action="inbox.open" }
                }
            end,
        }
    "#,
    );
    let (events, rx) = mpsc::channel();
    let mut ui = Ui::open(dir.path().to_owned(), None);
    ui.events = Some(rx);
    let _feed = Feed::start("left", events);
    let mode = std::env::var("ROWS").unwrap();
    assert!(matches!(
        mode.as_str(),
        "eager" | "keyed" | "stock" | "tight"
    ));
    ui.probe.early = std::env::var_os("RUNE_EARLY").is_some();
    ui.probe.indexed = matches!(mode.as_str(), "stock" | "tight");
    ui.probe.keyed = mode == "keyed";
    let mut window = Runtime::new(ui, view, (400., 384.), Env::new(true, 1.));
    window.poll = Some(poll);
    crate::probe::Probe::connect(&mut window);
    let validate = std::env::var_os("RUNE_VALIDATE").is_some();
    let clicks = std::env::var_os("RUNE_CLICK").is_some();
    let stop = std::env::var("RUNE_STOP")
        .ok()
        .map(|s| s.parse::<usize>().unwrap());
    window.frame(DT);
    let name_box = rect_of(&window, |el| el.text.as_deref() == Some("thread/0"));
    if validate {
        scroll_check(&window, 0, 0, name_box);
    }
    let mut offset = 0;
    let mut frame = 0;
    window.wheel_began();
    for (count, delta) in [(64, 17), (40, 137), (40, -137), (64, -17), (240, 0)] {
        if delta == 0 {
            window.wheel_ended();
        }
        for step in 1..=count {
            frame += 1;
            offset += delta;
            let commits = window.stats.commits;
            let builds = window.state.probe.builds();
            let views = window.state.workspace().views_run();
            let start = (!validate).then(std::time::Instant::now);
            if delta != 0 {
                window.wheel_xy(180., 192., 0., -delta as f32);
            }
            window.frame(DT);
            let ns = start.map_or(0, |clock| clock.elapsed().as_nanos());
            let commits = window.stats.commits - commits;
            let builds = window.state.probe.builds() - builds;
            let views = window.state.workspace().views_run() - views;
            let (idle, why) = rune::inbox_decision(&window);
            assert_eq!(position(&window, ROOT).1.offset[1], offset as f32);
            let gap = validate && scroll_check(&window, frame, offset, name_box);
            eprintln!(
                "step {frame},{delta},{offset},{views},{commits},{builds},{},{},{why},{ns}",
                window.instances.len(),
                u8::from(idle)
            );
            if stop == Some(frame) {
                assert!(gap);
                let pending = window.update_if(|ui, tx| poll(ui, 0., tx));
                eprintln!("stop {frame},{idle},{pending}");
                return;
            }
            // Probe the same edge points in every build, including all known buffer misses.
            let edge = matches!(frame, 84 | 92 | 100 | 116 | 124 | 132 | 140 | 175);
            if clicks && delta != 0 && (edge || step % 11 == 0 || step == count) {
                let y = if delta > 0 {
                    378
                } else {
                    6
                };
                let id = format!("thread/{}", (offset + y) / 64);
                let present = {
                    let ws = window.state.workspace();
                    let list = ws.list(ROOT, "threads").unwrap();
                    (list.start..list.start + list.rows.len())
                        .contains(&(((offset + y) / 64) as usize))
                };
                window.pointer_down(180., y as f32);
                window.pointer_up(180., y as f32);
                window.frame(DT);
                let effects = window.state.workspace_mut().take_outbox();
                if effects.is_empty() {
                    assert!(!present, "missed {id} at {frame}");
                } else {
                    assert_eq!(
                        effects,
                        vec![(
                            "test".to_owned(),
                            ROOT.to_owned(),
                            Data::map([("hit", Data::from(id.as_str()))])
                        )],
                        "frame {frame}"
                    );
                }
                eprintln!("click {frame},{offset},{y},{id},{}", effects.len());
            }
            if delta == 0 && idle {
                assert!(window.wake_deadline().is_none() && !window.live_pending());
                assert!(!window.update_if(|ui, tx| poll(ui, 0., tx)));
                return;
            }
        }
    }
    panic!("still active after 240 continuation frames");
}
