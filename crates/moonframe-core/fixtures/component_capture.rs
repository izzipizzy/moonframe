//! The same live Files mount and capture assertions on both native hosts.
use {
    moonframe_core::{
        ActionCatalog, ActionPermission, ActionScope, CaptureError, CaptureGrant, Data, Workspace,
    },
    std::{fs, path::Path, time::Instant},
};

pub const SHELL: &str = r#"
return mod {
    view = function()
        return ui.column { width = 320,
            ui.mount { "explorer", id = "files", props = { framed = true, id = "files" } },
        }
    end,
}
"#;
const OWNER: &str = "explorer#files";
const GRANT: CaptureGrant<'_> = CaptureGrant {
    owner: OWNER,
    inputs: &["files"],
};

pub fn install(dir: &Path) -> Data {
    let path = dir.join("mods/explorer");
    fs::create_dir_all(&path).unwrap();
    fs::write(
        path.join("main.luau"),
        include_str!("../../../app/mods/explorer/main.luau"),
    )
    .unwrap();
    let file = Data::map([
        ("name", Data::from("readme.md")),
        ("size", Data::Integer(12000)),
    ]);
    Data::map([
        ("root", Data::from("sample")),
        ("path", Data::from("/sample")),
        ("available", Data::Bool(true)),
        ("dirs", Data::map([("", Data::List(vec![file]))])),
    ])
}

#[derive(Debug, PartialEq)]
pub struct Live {
    catalog: ActionCatalog,
    state: Data,
    views: usize,
}

pub fn observe(ws: &Workspace, selected: bool) -> Live {
    assert!(ws.problems().is_empty(), "{:?}", ws.problems());
    let scope = ActionScope {
        namespace: None,
        permission: ActionPermission::Read,
    };
    let catalog = ws.view_actions(OWNER, scope).unwrap();
    assert_eq!(
        ws.component_revision(OWNER, GRANT).unwrap(),
        catalog.revision
    );
    let row = catalog
        .actions
        .iter()
        .find(|item| {
            item.target.action == "explorer.select" && item.target.id == "/sample/readme.md"
        })
        .unwrap();
    assert!(row.supported && !row.ambiguous && !row.disabled);
    assert_eq!(row.selected, selected);
    let state = ws.slot(OWNER).unwrap().state().unwrap().unwrap();
    assert_eq!(
        state.get("selected"),
        selected.then(|| Data::from("readme.md")).as_ref()
    );
    Live {
        catalog,
        state,
        views: ws.views_run(),
    }
}

impl Live {
    pub fn verify(&self, ws: &Workspace, old: &Live) {
        let revision = &self.catalog.revision;
        assert_ne!(revision, &old.catalog.revision);
        assert_eq!(
            ws.capture_component(OWNER, &old.catalog.revision, GRANT)
                .err(),
            Some(CaptureError::Stale)
        );
        let denied = CaptureGrant {
            inputs: &[],
            ..GRANT
        };
        assert_eq!(
            ws.capture_component(OWNER, revision, denied).err(),
            Some(CaptureError::Denied)
        );
        self.sample(ws);
    }

    pub fn sample(&self, ws: &Workspace) -> (u128, u128) {
        let start = Instant::now();
        let cap = ws
            .capture_component(OWNER, &self.catalog.revision, GRANT)
            .unwrap();
        let capture = start.elapsed().as_nanos();
        let start = Instant::now();
        let replay = cap.replay().unwrap();
        let replay_ns = start.elapsed().as_nanos();
        assert_eq!(Some(&replay.view), ws.slot(OWNER).unwrap().view());
        assert!(replay.matches);
        (capture, replay_ns)
    }
}

pub fn measure(host: &str, mut sample: impl FnMut() -> (u128, u128, u128)) {
    if std::env::var_os("MOONFRAME_CAPTURE_TIMINGS").is_none() {
        return;
    }
    for _ in 0..3 {
        sample();
    }
    let samples: Vec<_> = (0..30).map(|_| sample()).collect();
    eprintln!("\nsample_ns,host,idle,capture,replay");
    for (idle, capture, replay) in samples {
        eprintln!("sample_ns,{host},{idle},{capture},{replay}");
    }
}

/// Keep the capture in the receiver until the native click has finished.
pub fn arm(ws: &mut Workspace) -> impl FnOnce(&Workspace) + use<> {
    let saved = std::rc::Rc::new(std::cell::RefCell::new(None));
    let result = saved.clone();
    ws.arm_capture(moonframe_core::CapturePicker::new(GRANT, move |capture| {
        assert!(result.replace(Some(capture)).is_none());
    }));
    move |ws| {
        let capture = saved
            .take()
            .expect("Inspect Element picked no owner")
            .unwrap();
        let replay = capture.replay().unwrap();
        assert!(replay.matches);
        assert_eq!(Some(&replay.view), ws.slot(OWNER).unwrap().view());
        assert_eq!(capture.revision(), observe(ws, true).catalog.revision);
    }
}
