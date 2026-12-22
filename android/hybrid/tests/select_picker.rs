use exact_android::{FixedMeasure, Session};
use exact_engine_api::{SafeAreaInsets, DEFAULT_VIEWPORT};

#[cfg(all(exact_native, exact_select_control))]
mod wire;

fn boot() -> Result<Session, String> {
    let plan = contract::compile(
        r#"component App:
  state size = "s"
  action choose(next: string):
    size = next
  view:
    column:
      select value=size change=choose aria-label="Size" testId="size":
        option "Small" value="s"
        option "Large" value="l"
        option "None" value=""
        option "Other"
      text size testId="value"
"#,
    )
    .unwrap();
    Session::boot(
        &plan.encode(),
        1,
        DEFAULT_VIEWPORT,
        SafeAreaInsets::default(),
        FixedMeasure,
    )
}

#[cfg(not(all(exact_native, exact_select_control)))]
#[test]
fn refuses_a_select_without_the_native_presenter() {
    let error = boot().err().expect("unlinked select");
    assert!(error.contains("exact_select_control"), "{error}");
}

#[cfg(all(exact_native, exact_select_control))]
#[test]
fn options_supply_the_menu_but_only_the_trigger_receives_input() {
    let mut session = boot().unwrap();
    let mut scene = wire::Mirror::default();
    scene.apply(&session.take_and_acknowledge_delta().unwrap());
    let id = scene.by_test_id("size").unwrap();
    let select = &scene.nodes[&id];
    let generation = select.generation;
    assert_eq!(select.text, "s");
    assert_eq!(select.label, "Size");
    assert_eq!(select.children.len(), 4);
    let last = &scene.nodes[&select.children[1]];
    assert_eq!(last.text, "Large");
    assert_eq!(last.label, "l");
    assert_eq!(scene.nodes[&select.children[2]].label, "");
    assert_eq!(scene.nodes[&select.children[3]].label, "Other");
    assert_eq!(select.kind, 3);
    assert_eq!(select.picker, Some((8, 0, 0)));
    assert_ne!(select.flags & wire::PRESSABLE, 0);
    assert_ne!(last.flags & wire::COVERED, 0);
    assert!(!last.inert);
    assert!(!session.text(scene.revision, id, generation + 1, "l".into(), 1));
    assert!(!session.text(scene.revision, id, generation, "missing".into(), 2));
    assert!(!session.text(scene.revision, id, generation, "None".into(), 3));
    assert!(session.text(scene.revision, id, generation, "".into(), 4));
    while let Some(delta) = session.take_and_acknowledge_delta() {
        scene.apply(&delta);
    }
    assert_eq!(scene.nodes[&id].text, "");
    assert!(session.text(scene.revision, id, generation, "l".into(), 5));
    while let Some(delta) = session.take_and_acknowledge_delta() {
        scene.apply(&delta);
    }
    assert_eq!(scene.nodes[&id].text, "l");
    assert_eq!(scene.nodes[&scene.by_test_id("value").unwrap()].text, "l");
}
