//! Replay the design fixture against native collection snapshots. This is a
//! geometry/identity harness, not a renderer or a claim of display latency.
#![allow(clippy::unwrap_used)]
mod geometry;

use {
    super::{Cache, Options, Rows},
    crate::dir::{SortBy, scan},
    geometry::{Camera, Grid, Point},
    moonframe_core::{Data, ListSource},
    serde_json::Value,
    std::{collections::BTreeMap, hint::black_box, path::Path, sync::Arc, time::Instant},
};

fn fixture() -> (Cache, BTreeMap<String, (u64, String)>) {
    // Read the static JSON literal, never evaluate the prototype's JavaScript.
    let text = include_str!("../../../../design/cabinet/atlas/collection.js");
    let data: Value = serde_json::from_str(
        text.trim()
            .strip_prefix("const collection = ")
            .unwrap()
            .strip_suffix(';')
            .unwrap(),
    )
    .unwrap();
    assert_eq!(data["version"], 1);
    let mut metadata = BTreeMap::new();
    let mut rows = Vec::new();
    let tmp = tempfile::tempdir().unwrap();
    for (group, place) in data["places"].as_array().unwrap().iter().enumerate() {
        let folder = tmp.path().join(place["name"].as_str().unwrap());
        std::fs::create_dir(&folder).unwrap();
        let suffix = if group == 0 {
            String::new()
        } else {
            format!(" {}", group + 1)
        };
        let mut sizes = BTreeMap::new();
        for print in data["prints"].as_array().unwrap() {
            let name = format!("{}{suffix}.tif", print["title"].as_str().unwrap());
            std::fs::write(folder.join(&name), []).unwrap();
            let size =
                (print["mb"].as_f64().unwrap() * place["scale"].as_f64().unwrap() * 1e6) as u64;
            sizes.insert(name.clone(), size);
            metadata.insert(
                name,
                (
                    place["month"].as_u64().unwrap(),
                    print["subject"].as_str().unwrap().to_owned(),
                ),
            );
        }
        let mut items = scan(&folder, || false).unwrap();
        for item in &mut items {
            item.size = Some(sizes[&item.name]);
        }
        rows.extend(items);
    }
    assert_eq!(metadata.len(), rows.len());
    let mut cache = Cache::default();
    cache.store("prints".into(), Ok(rows));
    (cache, metadata)
}

fn projection(cache: &mut Cache, options: Options) -> Arc<Rows> {
    let data = cache.view(Path::new("prints"), &options).unwrap();
    let view = cache.recent[0].view.as_ref().unwrap();
    assert_eq!(
        data.get("snapshot").unwrap().as_i64(),
        Some(view.rows.snapshot as i64)
    );
    view.rows.clone()
}

#[test]
fn identity_survives_reordering_not_replacement_or_filter_exclusion() {
    let (mut cache, _) = fixture();
    let first = projection(&mut cache, Options::default());
    let selected = first
        .indices
        .iter()
        .copied()
        .find(|&slot| first.entries[slot].name == "Vermilion.tif")
        .unwrap();
    let sorted = projection(&mut cache, Options {
        sort: SortBy::Size,
        descending: true,
        ..Options::default()
    });
    assert!(cache.projection(first.revision).is_none());
    assert_eq!(first.snapshot, sorted.snapshot);
    assert!(Arc::ptr_eq(&first.entries, &sorted.entries));
    let Some(Data::VirtualList(slots)) = cache.recent[0].view.as_ref().unwrap().data.get("slots")
    else {
        panic!("missing identity projection")
    };
    assert_eq!(slots.len(), sorted.len());
    assert_eq!(slots.revision(), sorted.revision);
    for (i, &slot) in sorted.indices.iter().enumerate() {
        let row = sorted.get(i).unwrap();
        assert_eq!(slots.get(i).and_then(|v| v.as_i64()), Some(slot as i64 + 1));
        assert_eq!(
            row.get("path").unwrap().as_str(),
            Some(sorted.entry(i).unwrap().path.as_str())
        );
    }
    let reduced = projection(&mut cache, Options {
        query: "Pine".into(),
        ..Options::default()
    });
    assert!(!reduced.indices.contains(&selected));
    assert!(cache.projection(sorted.revision).is_none());
    let mut replaced = first.entries.as_ref().clone();
    replaced[selected].size = Some(1);
    // Unknown object IDs (and hard links) must not merge directory entries.
    for file in &mut replaced {
        file.id = 0;
    }
    cache.store("prints".into(), Ok(replaced));
    assert!(cache.projection(reduced.revision).is_none());
    let next = projection(&mut cache, Options::default());
    assert_ne!(next.snapshot, first.snapshot);
    assert_eq!(next.len(), first.len());
    assert_ne!(first.entries[selected].size, next.entries[selected].size);
}

fn point(value: &Value) -> Point {
    Point(value[0].as_f64().unwrap(), value[1].as_f64().unwrap())
}
fn drift(a: Point, b: Point) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

#[test]
fn follow_print_across_lenses_and_back() {
    let trace: Value =
        serde_json::from_str(include_str!("../../../../scripts/atlasbench/trace.json")).unwrap();
    assert_eq!(trace["version"], 1);
    let (mut cache, metadata) = fixture();
    let rows = projection(&mut cache, Options::default());
    let mut order = rows.indices.as_ref().clone();
    let mut grid = Grid {
        pitch: point(&trace["pitch"]),
        columns: 6,
    };
    let mut camera = Camera {
        origin: Point(0., 0.),
        extent: point(&trace["viewport"]),
        scale: 1.,
    };
    let mut selected = None;
    let mut detail = None;
    let mut max_error = 0_f64;
    let uv = Point(0.32, 0.77);
    for step in trace["steps"].as_array().unwrap() {
        let n = |i: usize| step[i].as_f64().unwrap();
        let pos = |order: &[usize], slot: Option<usize>| {
            order.iter().position(|&x| Some(x) == slot).unwrap()
        };
        match step[0].as_str().unwrap() {
            "select" => {
                selected = order
                    .iter()
                    .copied()
                    .find(|&i| step[1] == rows.entries[i].name);
                let w = grid.position(pos(&order, selected), uv);
                camera.pin(w, camera.extent * 0.5);
            },
            "zoom" => {
                let pointer = Point(n(2), n(3));
                let w = camera.world(pointer);
                camera.zoom(pointer, n(1));
                max_error = max_error.max(drift(camera.screen(w), pointer));
            },
            "pan" => camera.origin = camera.origin + Point(n(1), n(2)) * (1. / camera.scale),
            "resize" => {
                let center = camera.world(camera.extent * 0.5);
                camera.resize(Point(n(1), n(2)));
                max_error = max_error.max(drift(camera.screen(center), camera.extent * 0.5));
            },
            "lens" => {
                let pin = camera.screen(grid.position(pos(&order, selected), uv));
                assert!((0.0..camera.extent.0).contains(&pin.0));
                assert!((0.0..camera.extent.1).contains(&pin.1));
                // Order is a stand-in for a layout worker. No ML or historical
                // data is inferred by this replay.
                grid.columns = match step[1].as_str().unwrap() {
                    "Time" => {
                        order.sort_by_key(|&i| metadata[&rows.entries[i].name].0);
                        4
                    },
                    "Similarity" => {
                        order.sort_by_key(|&i| &metadata[&rows.entries[i].name].1);
                        3
                    },
                    "Space" => {
                        order.sort_by_key(|&i| std::cmp::Reverse(rows.entries[i].size));
                        5
                    },
                    "Atlas" => {
                        order.clone_from(&rows.indices);
                        6
                    },
                    other => panic!("unknown lens {other}"),
                };
                let mut sorted = order.clone();
                sorted.sort_unstable();
                assert!(sorted.into_iter().eq(0..rows.len()));
                let w = grid.position(pos(&order, selected), uv);
                camera.pin(w, pin);
                max_error = max_error.max(drift(camera.screen(w), pin));
                assert_eq!(
                    order[grid.hit(camera.world(pin), order.len()).unwrap()],
                    selected.unwrap()
                );
            },
            "detail" => {
                let w = grid.position(pos(&order, selected), uv);
                detail = Some((camera, camera.screen(w)));
                camera.scale = 8.;
                camera.pin(w, camera.extent * 0.5);
                max_error = max_error.max(drift(camera.screen(w), camera.extent * 0.5));
            },
            "back" => {
                let (prior, pin) = detail.take().unwrap();
                camera = prior;
                max_error = max_error.max(drift(
                    camera.screen(grid.position(pos(&order, selected), uv)),
                    pin,
                ));
            },
            other => panic!("unknown event {other}"),
        }
    }
    assert!(detail.is_none());
    assert!(max_error < 1e-7, "anchor drift {max_error} logical px");
}

#[test]
fn spatial_clipping_matches_exhaustive_intersection() {
    let grid = Grid {
        columns: 7,
        pitch: Point(16., 8.),
    };
    for x in [-80., -16., 0., 1., 16., 112., 1e12] {
        for y in [-8., 0., 3., 8., 16., 80.] {
            let mut c = Camera {
                origin: Point(x, y),
                extent: Point(48., 32.),
                scale: 1.,
            };
            for factor in [1., 0.5, 4., 20., 0.001] {
                let pointer = Point(11., 12.);
                let anchor = c.world(pointer);
                c.zoom(pointer, factor);
                assert!(drift(c.screen(anchor), pointer) < 0.01);
                let expected = (0..33).filter(|&i| {
                    let p = c.screen(grid.position(i, Point(0., 0.)));
                    let q = c.screen(grid.position(i, Point(1., 1.)));
                    p.0 < c.extent.0 && p.1 < c.extent.1 && q.0 > 0. && q.1 > 0.
                });
                assert!(grid.visible(c, 33).eq(expected));
            }
        }
    }
    assert_eq!(grid.hit(Point(16., 8.), 33), Some(8));
    assert_eq!(grid.hit(Point(80., 32.), 33), None);
    assert_eq!(grid.hit(Point(-1., 0.), 33), None);
}

#[test]
#[ignore = "release timing: just atlasbench"]
fn atlasbench_spatial_leaf() {
    let trace: Value =
        serde_json::from_str(include_str!("../../../../scripts/atlasbench/trace.json")).unwrap();
    let grid = Grid {
        columns: trace["columns"].as_u64().unwrap() as usize,
        pitch: point(&trace["pitch"]),
    };
    for count in [20_000, 100_000, 1_000_000] {
        let mut times = Vec::new();
        let mut peak = 0;
        let mut sum = 0;
        for i in 0..4096 {
            let mut camera = Camera {
                origin: grid.position((i * 7919) % count, Point(0., 0.)),
                extent: point(&trace["viewport"]),
                scale: 1.,
            };
            let start = Instant::now();
            camera.zoom(Point(420., 280.), [0.5, 1., 2., 4.][i % 4]);
            let mut visited = 0;
            for index in grid.visible(camera, count) {
                black_box((index, camera.screen(grid.position(index, Point(0., 0.)))));
                visited += 1;
            }
            times.push(start.elapsed().as_nanos());
            sum += visited;
            peak = peak.max(visited);
        }
        assert!(sum > 0 && peak <= 15 * 12);
        times.sort_unstable();
        eprintln!(
            "atlasbench geometry n={count} peak={peak} samples={} p50_ns={} p95_ns={} p99_ns={}",
            times.len(),
            times[times.len() / 2],
            times[times.len() * 95 / 100],
            times[times.len() * 99 / 100]
        );
    }
}
