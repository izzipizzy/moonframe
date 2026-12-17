    {
        let (snapshot, expected): (_, u64) = (TREE_AND_ID);
        let node = snapshot.nodes.iter().find(|(id, _)| id.0 == expected).unwrap().1.clone();
        let bounds = node.bounds().unwrap();
        assert_eq!(node.is_disabled(), !online);
        let tree = accesskit_consumer::Tree::new(snapshot, true);
        let root = tree.state().root();
        let sample = |x: f64| {
            let found = root.node_at_point((x, (bounds.y0 + bounds.y1) / 2.).into(), &accesskit_consumer::common_filter);
            let belongs = found.is_some_and(|n| std::iter::successors(Some(n), |child| child.parent())
                .any(|ancestor| ancestor.locate().0.0 == expected));
            (belongs, found.map(|n| (n.role(), n.raw_bounds())))
        };
        for x in [20.5, 81., 83., 121.] {
            println!("DEEPEST {x} {:?}", sample(x));
        }
        let hit = |x| sample(x).0;
        let clipped = std::env::var_os("EXPECT_CLIPPED").is_some();
        println!("CONSUMER online={online} bounds={bounds:?} hit20.5={} hit81={} hit83={} hit121={}", hit(20.5), hit(81.), hit(83.), hit(121.));
        assert_eq!(bounds.x0, 0.);
        assert_eq!(bounds.x1, if clipped { 82. } else { 160. });
        assert!(hit(20.5) && hit(81.));
        assert_eq!(hit(83.), !clipped);
        assert_eq!(hit(121.), !clipped);
    }
    let patched = std::env::var_os("EXPECT_CLIPPED").is_some();
    let _ = patched;
