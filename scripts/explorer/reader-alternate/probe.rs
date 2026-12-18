        thread_local! {
            static DRAW: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
            static INVERT: bool = std::env::var("MF_FIRST").as_deref() == Ok("B");
        }
        let draw = DRAW.get();
        let prior = INVERT.with(|invert| (b"ABBABAAB"[draw % 8] == b'A') ^ *invert);
        let begin = std::time::Instant::now();
        let tree = self.run_view(app)?;
        let view = begin.elapsed().as_nanos();
        Fields::choose_reader(prior);
        let at = std::time::Instant::now();
        let read = node::read_view(&tree, sheet, windows, strict, self.scratch, previous);
        let elapsed = at.elapsed().as_nanos();
        Fields::choose_reader(false);
        let read = read.map_err(|error| error.context("view"))?;
        let mut rows = 0;
        let mut selected = 0;
        if read.total_nodes > 1 {
            fn inspect(node: &Node, rows: &mut usize, selected: &mut usize) {
                if let Node::Stack(stack) = node {
                    if let Some(action) = node.semantic_action() {
                        *rows += 1;
                        assert_eq!(action.action, "inbox.open");
                        assert_eq!(action.id, rows.to_string());
                        if stack.selected {
                            assert_eq!(*selected, 0);
                            *selected = *rows;
                        }
                    }
                    for child in &stack.children {
                        inspect(child, rows, selected);
                    }
                }
            }
            inspect(&read.node, &mut rows, &mut selected);
            let state = self.state()?;
            assert_eq!(state.get("selected").and_then(Data::as_str), Some(selected.to_string().as_str()));
            DRAW.set(draw + 1);
        }
        eprintln!("checked_view {} {} {view} {elapsed} {draw} {} {rows} {selected}",
            read.total_nodes, read.base_problems.len(), u8::from(prior));
