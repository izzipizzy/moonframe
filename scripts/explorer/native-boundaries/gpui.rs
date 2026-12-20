#[gpui_kit::test]
fn native_ime_boundary(cx: &mut TestAppContext) {
    let mut w = open(cx, include_str!("composition.luau"));
    w.settle();
    for (text, selection) in [("かんじ", 3), ("感じ", 2)] {
        let mut handler = w.cx.update(|win, _| win.take_probe_handler());
        handler.replace_and_mark_text_in_range(None, text, Some(selection..selection));
        let range = handler.marked_text_range();
        w.cx.update(|win, _| win.restore_probe_handler(handler));
        w.settle();
        println!("IME preedit={text} marked_utf16={range:?} log={}", w.log());
        assert_eq!(range, Some(0..selection));
        assert_eq!(w.log(), "");
    }
    let mut handler = w.cx.update(|win, _| win.take_probe_handler());
    handler.replace_text_in_range(None, "感じ");
    let range = handler.marked_text_range();
    w.cx.update(|win, _| win.restore_probe_handler(handler));
    println!("IME commit marked_utf16={range:?} log={}", w.log());
    assert_eq!(range, None);
    w.cx.simulate_event(gpui_kit::KeyDownEvent {
        keystroke: gpui_kit::Keystroke::parse("enter").unwrap(),
        is_held: false,
        prefer_character_input: false,
    });
    w.settle();
    println!("IME separate_enter log={}", w.log());
    assert_eq!(w.log(), "|edit=感じ|submit=感じ");
}
