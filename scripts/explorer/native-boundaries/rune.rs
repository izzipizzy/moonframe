#[test]
fn native_ime_boundary() {
    use crate::tests::{open, settle};
    use rune::{Ime, Key, KeyEvent, Mods};
    let dir = folder(include_str!("composition.luau"));
    let mut w = open(dir.path());
    w.on_key = Some(crate::on_key);
    w.poll = Some(poll);
    let enter = || KeyEvent { key: Key::Enter, mods: Mods::default() };
    for text in ["かんじ", "感じ"] {
        w.ime(Ime::Preedit(text.to_owned(), Some((text.len(), text.len()))));
        settle(&mut w);
        let preedit = w.probe_preedit();
        println!("IME preedit={text} editor_utf8={preedit:?}");
        assert_eq!(preedit, Some((text.to_owned(), Some((text.len(), text.len())))));
        assert!(shows(&w, "log:"));
    }
    w.key(enter());
    settle(&mut w);
    println!("IME composing_enter editor_utf8={:?} no_receipt={}", w.probe_preedit(), shows(&w, "log:"));
    assert!(w.probe_preedit().is_some() && shows(&w, "log:"));
    w.ime(Ime::Preedit(String::new(), None));
    w.ime(Ime::Commit("感じ".into()));
    // Both IME calls and the next Return enter Rune's queue before a single frame.
    w.key(enter());
    settle(&mut w);
    println!("IME commit+enter editor_utf8={:?}", w.probe_preedit());
    assert!(w.probe_preedit().is_none());
    let log = w.elements().into_iter().filter_map(|el| el.text)
        .find(|s| s.starts_with("log:")).unwrap();
    println!("IME separate_enter {log}");
    assert_eq!(log, "log:|edit=感じ|submit=感じ");
}
