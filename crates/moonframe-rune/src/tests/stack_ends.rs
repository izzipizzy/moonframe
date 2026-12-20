//! `at_end` and `scroll_end` on a scrolling column, as on GPUI: the mod
//! hears where the end is, and a new `scroll_end` goes there.

use super::*;

const LOG: &str = r###"
return mod {
	init = function() return { ending = "unknown", seq = nil } end,
	update = function(state, msg)
		if msg.go then state.seq = msg.go end
		if msg.msg == "ends" then state.ending = tostring(msg.at_end) end
		return state
	end,
	view = function(state)
		local rows = {}
		for i = 1, 60 do
			table.insert(rows, ui.row { height = 30, shrink = false, ui.text { `line {i}` } })
		end
		return ui.column {
			grow = true,
			ui.text { `end {state.ending}` },
			ui.column { height = 200, scroll = true, at_end = "ends", scroll_end = state.seq,
				table.unpack(rows) },
		}
	end,
}"###;

#[test]
fn a_column_says_where_its_end_is_and_goes_there_when_asked() {
    let dir = folder(LOG);
    let mut window = Runtime::new(
        Ui::open(dir.path().to_owned(), None),
        view,
        (600., 400.),
        Env::new(true, 2.),
    );
    run(&mut window);
    assert!(shows(&window, "end false"), "{:?}", said(&window));
    window.update(|ui, _| {
        ui.send(
            moonframe_core::SHELL,
            moonframe_core::SHELL,
            Data::map([("go", Data::Integer(1))]),
        );
    });
    run(&mut window);
    assert!(shows(&window, "end true"), "{:?}", said(&window));
}

fn run(window: &mut Runtime<Ui>) {
    for _ in 0..12 {
        window.update(|ui, tx| {
            poll(ui, 0., tx);
        });
        settle(window);
    }
}

fn said(window: &Runtime<Ui>) -> Vec<String> {
    window
        .elements()
        .iter()
        .filter_map(|element| element.text.clone())
        .filter(|text| text.starts_with("end "))
        .collect()
}

/// A chat that can be closed and opened again.
const REOPENED: &str = r###"
return mod {
	init = function() return { ending = "unknown", open = true, told = 0 } end,
	update = function(state, msg)
		if msg.open ~= nil then state.open = msg.open end
		if msg.msg == "ends" then
			state.ending = tostring(msg.at_end)
			state.told += 1
		end
		return state
	end,
	view = function(state)
		local rows = {}
		for i = 1, 60 do
			table.insert(rows, ui.row { height = 30, shrink = false, ui.text { `line {i}` } })
		end
		return ui.column {
			grow = true,
			ui.text { `end {state.ending} told {state.told}` },
			state.open and ui.column { height = 200, scroll = true, at_end = "ends",
				table.unpack(rows) },
		}
	end,
}"###;

#[test]
fn a_column_drawn_again_tells_its_mod_again() {
    let dir = folder(REOPENED);
    let mut window = Runtime::new(
        Ui::open(dir.path().to_owned(), None),
        view,
        (600., 400.),
        Env::new(true, 2.),
    );
    run(&mut window);
    assert!(shows(&window, "end false told 1"), "{:?}", said(&window));
    for open in [false, true] {
        window.update(|ui, _| {
            ui.send(
                moonframe_core::SHELL,
                moonframe_core::SHELL,
                Data::map([("open", Data::Bool(open))]),
            );
        });
        run(&mut window);
    }
    assert!(shows(&window, "end false told 2"), "{:?}", said(&window));
}

const LIST_LOG: &str = r###"
return mod {
	init = function() return { ending = "unknown", seq = nil } end,
	update = function(state, msg)
		if msg.go then state.seq = msg.go end
		if msg.msg == "ends" then state.ending = tostring(msg.at_end) end
		return state
	end,
	view = function(state)
		return ui.column {
			grow = true,
			ui.text { `end {state.ending}` },
			ui.list {
				height = 200,
				count = 60,
				row_height = 30,
				at_end = "ends",
				scroll_end = state.seq,
				row = function(i)
					return ui.row { height = 30, ui.text { `line {i}` } }
				end,
			},
		}
	end,
}"###;

#[test]
fn a_list_says_where_its_end_is_and_goes_there_when_asked() {
    let dir = folder(LIST_LOG);
    let mut window = Runtime::new(
        Ui::open(dir.path().to_owned(), None),
        view,
        (600., 400.),
        Env::new(true, 2.),
    );
    run(&mut window);
    assert!(shows(&window, "end false"), "{:?}", said(&window));
    window.update(|ui, _| {
        ui.send(
            moonframe_core::SHELL,
            moonframe_core::SHELL,
            Data::map([("go", Data::Integer(1))]),
        );
    });
    run(&mut window);
    assert!(shows(&window, "end true"), "{:?}", said(&window));
}

#[test]
fn a_padded_list_reveals_the_last_row_inside_its_viewport() {
    for padding in ["", r#"padding = "large","#] {
        let dir = folder(
            &r#"
            return mod {
                styles = { [".inset"] = { padding = 44 } },
                view = function()
                    return ui.column {grow=true, ui.list {
                        class="inset", PROP
                        height=200, count=500, row_height=30, scroll_to=500,
                        row=function(i) return ui.text(`line {i}`) end,
                    }}
                end,
            }
        "#
            .replace("PROP", padding),
        );
        let mut window = open(dir.path());
        run(&mut window);
        let rect = rect_of(&window, |el| el.text.as_deref() == Some("line 500"));
        assert!((rect[1] - 170.).abs() < 1., "{padding} {rect:?}");
        window.update(|ui, tx| assert!(!ui.refill_lists(tx)));
    }
}

#[test]
fn list_scroll_to_reveals_a_distant_row_and_returns_to_the_top() {
    let dir = folder(
        r#"
        return mod {
            init = function() return { target = 500 } end,
            update = function(state, msg) state.target = msg end,
            view = function(state)
                return ui.column {grow=true, ui.list {
                    height = 200, count = 500, row_height = 30, scroll_to = state.target,
                    row = function(i) return ui.text(`line {i}`) end,
                }}
            end,
        }
    "#,
    );
    let mut window = open(dir.path());
    run(&mut window);
    let rect = rect_of(&window, |el| el.text.as_deref() == Some("line 500"));
    assert!(rect[1] >= 0. && rect[1] + rect[3] <= 210., "{rect:?}");
    assert!(!shows(&window, "line 1"));
    window.update(|ui, _| {
        ui.send(
            moonframe_core::SHELL,
            moonframe_core::SHELL,
            Data::map([("y", Data::Integer(0))]),
        )
    });
    run(&mut window);
    assert!(shows(&window, "line 1"));
    assert!(!shows(&window, "line 500"));
}
