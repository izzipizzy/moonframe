// Inserted only into the isolated core benchmark. Never move a Lua value.
pub(crate) fn reader_paired() -> Result<(), Box<dyn std::error::Error>> {
    use std::{hint::black_box, path::PathBuf, time::Instant};

    fn inspect(node: &Node, rows: &mut usize, selected: &mut Vec<String>) {
        match node {
            Node::Stack(stack) => {
                if let Some(action) = node.semantic_action() {
                    assert_eq!(action.action, "inbox.open");
                    *rows += 1;
                    assert_eq!(action.id, rows.to_string());
                    if stack.selected {
                        selected.push(action.id.clone());
                    }
                }
                for child in &stack.children {
                    inspect(child, rows, selected);
                }
            },
            Node::List(_) => panic!("expected fully materialized columns"),
            Node::Problem(_) => panic!("unexpected problem node"),
            _ => {},
        }
    }

    assert!(!cfg!(debug_assertions));
    let mut args = std::env::args().skip(1);
    let dir = PathBuf::from(args.next().ok_or("expected fixture directory")?);
    let plan = args.next().ok_or("expected order")?;
    let draws: usize = args.next().ok_or("expected count")?.parse()?;
    assert!(matches!(plan.as_str(), "AB" | "BA" | "AA" | "BB"));
    assert!(matches!(draws, 7 | 35) && args.next().is_none());
    let sheet = {
        let meter = Meter::default();
        let lua = vm::open("style", &meter, &Library::default(), vm::SMALL_MEMORY)?;
        let text = std::fs::read_to_string(dir.join("style.luau"))?;
        let value = vm::text(&lua, &text, "style")
            .set_environment(vm::own_globals(&lua)?)
            .eval::<Value>()?;
        Stylesheet::read(&value)?
    };
    let library = Library::read(
        ["conversation-list", "avatar", "count-bubble"]
            .map(|name| (name.to_owned(), dir.join(format!("{name}.luau"))))
            .into(),
    )
    .with_features(&[("messaging".to_owned(), true)].into());
    let source = std::fs::read_to_string(dir.join("main.luau"))?;
    let mut module = Module::load("inbox", &source, None, false, None, &library)?;
    module.rules(&sheet)?;
    let app = Rc::new(AppData::new());
    let windows = BTreeMap::new();
    let mut records = Vec::with_capacity(draws);
    for draw in 0..draws {
        if draw > 0 {
            assert!(module.update(&Data::from("switch"))?.is_empty());
        }
        let selected = (1 + draw % 2).to_string();
        let state = module.state()?;
        assert_eq!(
            state.get("selected").and_then(Data::as_str),
            Some(selected.as_str())
        );
        let start = Instant::now();
        let value = module.run_view(&app)?;
        let view_ns = start.elapsed().as_nanos();
        assert!(value.is_table());
        let reads = module.lens.reads();
        let order = match (plan.as_str(), draw % 4) {
            ("AB", 1 | 2) => "BA",
            ("BA", 1 | 2) => "AB",
            _ => plan.as_str(),
        };
        let measure = |arm: u8| {
            Fields::choose_reader(arm == b'A');
            let start = Instant::now();
            let result = node::read_view(black_box(&value), &sheet, &windows, false, false, None);
            let ns = start.elapsed().as_nanos();
            Fields::choose_reader(false);
            (ns, result)
        };
        let (first_ns, first) = measure(order.as_bytes()[0]);
        let first = first?;
        let (second_ns, second) = measure(order.as_bytes()[1]);
        let second = second?;
        assert!(first.base_problems.is_empty() && second.base_problems.is_empty());
        assert!(first.lists.is_empty() && second.lists.is_empty());
        assert_eq!(first.total_nodes, second.total_nodes);
        assert!(first.node == second.node, "checked tree mismatch");
        assert_eq!(state, module.state()?);
        assert_eq!(reads, module.lens.reads());
        let mut count = 0;
        let mut found = Vec::new();
        inspect(&first.node, &mut count, &mut found);
        assert_eq!(count, 96);
        assert_eq!(found.as_slice(), std::slice::from_ref(&selected));
        records.push((
            draw,
            order,
            selected,
            first.total_nodes,
            count,
            view_ns,
            first_ns,
            second_ns,
        ));
    }
    for (draw, order, selected, nodes, rows, view, first, second) in records {
        println!("pair {draw} {order} {selected} {nodes} {rows} {view} {first} {second} equal");
    }
    println!("verified {plan} {draws} release");
    Ok(())
}
