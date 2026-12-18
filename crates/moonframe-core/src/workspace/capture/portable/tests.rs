use crate::{
    CaptureError, Data, Node,
    workspace::capture::portable::{MAX_INPUT, plain, supported},
};

#[test]
fn plain_input_rejects_lossy_and_unrepresentable_values() {
    for value in [
        Data::Number(f64::NAN),
        Data::Number(1.5),
        Data::Integer(i64::MAX),
        Data::from("bad�"),
        Data::map([("bad�", Data::Bool(true))]),
        Data::List(vec![]),
        Data::List(vec![Data::Nil]),
        Data::map([("nested", Data::Nil)]),
    ] {
        let mut remaining = MAX_INPUT;
        assert_eq!(
            plain(&value, 0, &mut remaining),
            Err(CaptureError::Unsupported)
        );
    }
}

#[test]
fn bytes_and_depth_are_bounded_across_both_inputs() {
    let mut remaining = MAX_INPUT;
    let data = Data::String("x".repeat(MAX_INPUT / 2));
    plain(&data, 0, &mut remaining).unwrap();
    assert_eq!(plain(&data, 0, &mut remaining), Err(CaptureError::Limit));
    let mut remaining = MAX_INPUT;
    let nested = (0..13).fold(Data::Bool(true), |entry, _| Data::List(vec![entry]));
    assert_eq!(plain(&nested, 0, &mut remaining), Err(CaptureError::Limit));
}

#[test]
fn external_owners_and_broken_children_are_not_reproductions() {
    assert!(!supported(&Node::Mount("another".into())));
    assert!(!supported(&Node::Problem("private".into())));
}
