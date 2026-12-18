use crate::frame::clock::RESUME_STEP;
use crate::platform::display_link::Opportunity::Wait;
use crate::runtime::Runtime;
use crate::time::Instant;
use crate::{Env, col, el};
use std::time::Duration;

#[derive(Default)]
struct Log {
    events: Vec<String>,
    polls: usize,
    deadline: bool,
}

fn wait(rt: &mut Runtime<Log>) {
    let before = (rt.commits, rt.t);
    assert_eq!(rt.paced_target(true, Wait), None);
    assert_eq!(before, (rt.commits, rt.t));
}

fn run(interval: usize, ending: &str, deadline: bool) {
    let mut rt = Runtime::new(
        Log::default(),
        |_, _| {
            col().size(240.0, 120.0).children([
                el().key("open")
                    .size(80.0, 40.0)
                    .on_press_tx(|log: &mut Log, tx| {
                        log.events.push("open".into());
                        tx.wake_after(Duration::from_secs(30));
                    }),
                el().key("drag")
                    .size(80.0, 40.0)
                    .on_drag(|log: &mut Log, d, _| {
                        let phase = if d.cancelled() {
                            "Cancel".into()
                        } else {
                            format!("{:?}", d.phase)
                        };
                        log.events.push(format!("{phase}{}", d.dx));
                    })
                    .on_press(|log: &mut Log| log.events.push("click".into())),
            ])
        },
        (240.0, 120.0),
        Env::default(),
    );
    rt.wall_start = Some(Instant::now());
    rt.poll = Some(|log, _, tx| {
        log.polls += 1;
        if std::mem::take(&mut log.deadline) {
            tx.wake_after(Duration::from_secs(60));
        }
        false
    });
    rt.frame(RESUME_STEP);
    rt.pointer_move(10.0, 10.0);
    for _ in 0..120 {
        if !rt.frame(RESUME_STEP) {
            break;
        }
    }
    rt.pointer_down(10.0, 10.0);
    rt.state.deadline = deadline;
    rt.frame(RESUME_STEP);
    assert!(rt.rests());
    assert_eq!(rt.wake_deadlines.len(), usize::from(deadline));
    let start = rt.commits;
    let polls = rt.state.polls;
    rt.pointer_up(10.0, 10.0);
    wait(&mut rt);
    let early = rt.state.events.len();
    assert_eq!(early, usize::from(CANDIDATE && !deadline));
    assert_eq!(rt.state.polls, polls + early);
    rt.pointer_down(10.0, 55.0);
    assert!(rt.pointer_captured());
    let mut expected = vec![String::from("open"), String::from("Down0")];
    for i in 1..=48 {
        let count = rt.state.events.len();
        rt.pointer_move(10.0 + i as f32, 55.0);
        expected.push(format!("Move{i}"));
        wait(&mut rt);
        assert_eq!(rt.state.events.len(), count);
        if i % interval == 0 {
            rt.frame(RESUME_STEP);
            assert_eq!(rt.state.events, expected);
        }
    }
    let count = rt.state.events.len();
    match ending {
        "cancel" => {
            rt.cancel_pointer();
            expected.push("Cancel48".into());
            rt.pointer_up(58.0, 55.0);
        },
        "outside" => {
            rt.pointer_up(110.0, 55.0);
            expected.extend(["Move100".into(), "Up100".into()]);
        },
        "inside" => {
            rt.pointer_up(58.0, 55.0);
            expected.extend(["Up48".into(), "click".into()]);
        },
        _ => unreachable!(),
    }
    wait(&mut rt);
    assert_eq!(rt.state.events.len(), count);
    rt.frame(RESUME_STEP);
    assert_eq!(rt.state.events, expected);
    assert!(!rt.pointer_captured());
    assert_eq!(rt.state.polls - polls, 48 / interval + 1);
    let commits = rt.commits - start;
    assert_eq!(commits, (48 / interval + 1) as u64);
    let deadlines = rt.wake_deadlines.len();
    assert_eq!(deadlines, 1 + usize::from(deadline));
    for _ in 0..120 {
        if !rt.frame(RESUME_STEP) {
            break;
        }
    }
    assert!(rt.rests());
    let idle = rt.commits;
    for i in 0..deadlines {
        let before = rt.state.polls;
        rt.wall_start = rt.wall_start.map(|start| {
            start
                - Duration::from_secs(if i == 0 {
                    31
                } else {
                    30
                })
        });
        assert_eq!(rt.resting_wake(), Some(false));
        rt.resting_wake_frame(false);
        assert_eq!(rt.state.polls, before + 1);
        assert_eq!(rt.commits, idle);
        assert_eq!(rt.wake_deadlines.len(), deadlines - i - 1);
    }
    assert_eq!(rt.state.events, expected);
    println!(
        "ORDER {interval} {ending} {} {early} {commits} {deadlines} {}",
        u8::from(deadline),
        rt.state.events.join(",")
    );
}

#[test]
fn continuous_drag_after_a_button_release() {
    for interval in [1, 6, 64] {
        for ending in ["inside", "outside", "cancel"] {
            for deadline in [false, true] {
                run(interval, ending, deadline);
            }
        }
    }
}
