use super::{compile_plan, wire, FixedMeasure, SafeAreaInsets, Session, Viewport};

#[cfg(exact_native)]
#[test]
fn a_scheme_change_dispatches_requests_and_retires_the_previous_demand() {
    let plan = compile_plan(
        r#"type Scheme = { prefersColorScheme: string }
type Palette = { title: string }
source day() -> Palette:
  url "https://example.org/day"
source night() -> Palette:
  url "https://example.org/night"
component App:
  resource vp = exactViewport() as shape Scheme
  resource morning = day() when vp.prefersColorScheme == "light" as shape Palette else empty()
  resource evening = night() when vp.prefersColorScheme == "dark" as shape Palette else empty()
  view:
    text `${morning.title}${evening.title}`
"#,
    );
    let mut night = Session::boot_with_inputs(
        &plan,
        2,
        exact_engine_api::DEFAULT_VIEWPORT,
        SafeAreaInsets::default(),
        FixedMeasure,
        exact_android::BootInputs {
            dark: true,
            ..Default::default()
        },
    )
    .unwrap();
    let initial = night.take_http_requests();
    assert_eq!(initial.len(), 1);
    assert_eq!(initial[0].url, "https://example.org/night");
    assert!(night.take_aborted_http().is_empty());

    let mut session = Session::boot(
        &plan,
        1,
        exact_engine_api::DEFAULT_VIEWPORT,
        SafeAreaInsets::default(),
        FixedMeasure,
    )
    .unwrap();
    let first = session.take_http_requests();
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].url, "https://example.org/day");
    assert!(session.set_dark(true));
    assert_eq!(session.take_aborted_http(), vec![first[0].id]);
    let next = session.take_http_requests();
    assert_eq!(next.len(), 1);
    assert_eq!(next[0].url, "https://example.org/night");
    assert!(!session.set_dark(true));
    assert!(session.take_http_requests().is_empty());
    assert!(session.take_aborted_http().is_empty());
}

#[test]
fn a_refused_scheme_change_can_retry_after_layout_recovers() {
    let plan = compile_plan(
        r#"type Scheme = { prefersColorScheme: string }
component App:
  resource vp = exactViewport() as shape Scheme
  view:
    column width="100%":
      if vp.prefersColorScheme == "dark":
        text "abcdefghijkl" font-size=3000000
      else:
        text "day" testId="light"
"#,
    );
    let mut viewport = Viewport {
        width: 1.,
        ..exact_engine_api::DEFAULT_VIEWPORT
    };
    let mut session =
        Session::boot(&plan, 1, viewport, SafeAreaInsets::default(), FixedMeasure).unwrap();
    let mut view = wire::Mirror::default();
    view.apply(&session.take_and_acknowledge_delta().unwrap());
    assert!(view.by_test_id("light").is_some());
    assert!(!session.set_dark(true));
    assert!(session.take_and_acknowledge_delta().is_none());
    viewport.width = 25_000_000.;
    assert!(session.resize(viewport, SafeAreaInsets::default(), 100));
    assert!(session.set_dark(true));
    view.apply(&session.take_and_acknowledge_delta().unwrap());
    assert!(view.by_test_id("light").is_none());
}

#[test]
fn viewport_scheme_matches_the_first_dark_frame_and_later_changes() {
    let plan = compile_plan(
        r#"type Sample = { prefersColorScheme: string, safeAreaTop: number }
component App:
  resource vp = exactViewport() as shape Sample
  view:
    text `${vp.prefersColorScheme}:${vp.safeAreaTop}` testId="appearance"
"#,
    );
    let mut session = Session::boot_with_inputs(
        &plan,
        1,
        exact_engine_api::DEFAULT_VIEWPORT,
        SafeAreaInsets {
            top: 24.,
            ..Default::default()
        },
        FixedMeasure,
        exact_android::BootInputs {
            dark: true,
            ..Default::default()
        },
    )
    .unwrap();
    let mut view = wire::Mirror::default();
    let top = if cfg!(exact_native) { 24 } else { 0 };
    for (change, scheme) in [(None, "dark"), (Some(false), "light"), (Some(true), "dark")] {
        if let Some(dark) = change {
            assert!(session.set_dark(dark));
            assert!(session.take_delta().is_none());
            assert!(session.has_pending_revision());
            assert!(session.acknowledge_in_flight());
        }
        let delta = session.take_delta().expect("scheme change");
        assert!(view.apply(delta).whole, "theme needs a whole frame");
        assert_eq!(
            view.nodes[&view.by_test_id("appearance").unwrap()].text,
            format!("{scheme}:{top}")
        );
        assert!(!session.set_dark(change.unwrap_or(true)));
    }
    assert!(session.acknowledge_in_flight());
    assert!(session.take_delta().is_none());
    assert!(!session.has_pending_revision());
}

#[test]
fn appearance_changes_do_not_report_an_unobserved_keyboard() {
    let plan = compile_plan(
        r#"type Rect = { height: number }
type Keys = { occupancy: Rect? }
type Box = { keyboard: Keys? }
component App:
  resource box = exactGeometry("target") as shape Box
  view:
    column id="target" width=80 height=50:
      text (match box.keyboard { case some(k) => "measured", case none => "absent" }) testId="keyboard"
"#,
    );
    for (dark, top) in [(false, 0.), (false, 24.), (true, 0.)] {
        let mut session = Session::boot_with_inputs(
            &plan,
            1,
            exact_engine_api::DEFAULT_VIEWPORT,
            SafeAreaInsets {
                top,
                ..Default::default()
            },
            FixedMeasure,
            exact_android::BootInputs {
                dark,
                ..Default::default()
            },
        )
        .unwrap();
        let mut view = wire::Mirror::default();
        for change in [None, Some(!dark), Some(dark)] {
            if let Some(next) = change {
                assert!(session.set_dark(next));
            }
            view.apply(&session.take_and_acknowledge_delta().unwrap());
            assert_eq!(
                view.nodes[&view.by_test_id("keyboard").unwrap()].text,
                "absent",
                "dark={dark} top={top} change={change:?}"
            );
        }
    }
}

#[test]
fn a_scheme_change_before_first_draw_publishes_the_new_scene_in_full() {
    let plan = compile_plan(
        r#"type Scheme = { prefersColorScheme: string }
component App:
  resource vp = exactViewport() as shape Scheme
  view:
    column:
      if vp.prefersColorScheme == "dark":
        text "night" testId="night"
"#,
    );
    let mut session = Session::boot(
        &plan,
        1,
        exact_engine_api::DEFAULT_VIEWPORT,
        SafeAreaInsets::default(),
        FixedMeasure,
    )
    .unwrap();
    let mut view = wire::Mirror::default();
    assert!(session.roots().is_empty());
    assert!(session.set_dark(true));
    let first = session.take_and_acknowledge_delta().unwrap();
    assert!(view.apply(&first).whole);
    assert!(view.by_test_id("night").is_some());
    assert!(session.take_delta().is_none());
    assert!(!session.has_pending_revision());
}
