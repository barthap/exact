use super::SwiftHooks;

#[test]
fn new_paint_inherits_a_transform_only_in_products_with_both_layers() {
    for (transform, gestures, motion) in [
        (false, false, false),
        (true, false, false),
        (false, true, false),
        (false, false, true),
    ] {
        for appearance in [false, true] {
            let mut links = String::new();
            SwiftHooks {
                appearance,
                transform,
                gestures,
                motion,
                ..SwiftHooks::default()
            }
            .emit(&mut links);
            assert_eq!(
                links.contains("func presentsTransforms("),
                appearance && (transform || gestures || motion)
            );
        }
    }
}

#[test]
fn a_gesture_releases_the_box_presenter_only_when_linked() {
    for transform in [false, true] {
        let mut links = String::new();
        SwiftHooks {
            gestures: true,
            transform,
            ..SwiftHooks::default()
        }
        .emit(&mut links);
        let face = links.split_once("func gestureFace(").unwrap().1;
        let (before, _) = face.split_once("ExactGestureBridge.sync(").unwrap();
        assert_eq!(
            before.contains("TransformHost.attached(to: self)?.release(id)"),
            transform
        );
    }
}

#[test]
fn outer_shadows_follow_opacity_with_or_without_motion() {
    for (motion, box_shadow) in [(false, false), (true, false), (false, true), (true, true)] {
        let mut links = String::new();
        SwiftHooks {
            motion,
            box_shadow,
            ..SwiftHooks::default()
        }
        .emit(&mut links);
        assert_eq!(links.contains("func outerShadowLayers("), box_shadow);
    }
}

#[test]
fn a_material_joins_layout_only_when_both_presenters_are_linked() {
    for material in [false, true] {
        for transform in [false, true] {
            let mut links = String::new();
            SwiftHooks {
                material,
                transform,
                ..SwiftHooks::default()
            }
            .emit(&mut links);
            assert_eq!(
                links.contains("func materialBackdropLayer("),
                material && transform
            );
        }
    }
}

#[test]
fn motion_hooks_are_emitted_only_when_selected() {
    let mut plain = String::new();
    SwiftHooks::default().emit(&mut plain);
    assert!(!plain.contains("syncMotionApplyHook"));
    assert!(!plain.contains("pressCompletionHook"));
    assert!(!plain.contains("restoreExitOrderHook"));
    assert!(!plain.contains("MotionHost"));
    assert!(!plain.contains("CATransform3DIsIdentity"));

    let mut wired = String::new();
    SwiftHooks {
        motion: true,
        ..SwiftHooks::default()
    }
    .emit(&mut wired);
    assert!(wired.contains("func syncMotionApplyHook("));
    assert!(wired.contains("func pressCompletionHook("));
    assert!(wired.contains("func restoreExitOrderHook("));
    assert!(wired.contains("func reapplyMotionTransformsHook("));
    assert!(wired.contains("func prepareExitMotionHook("));
    assert!(wired.contains("func retireMotionHook("));
    assert!(wired.contains("func resetRecycledMotion("));
    assert!(wired.contains("func resetPooledLayerMotion("));
    assert!(wired.contains("func refreshMotionAppearanceHook("));
    assert!(wired.contains("func closeMotionHost("));
    assert!(wired.contains("CATransform3DIsIdentity(v.layer.transform)"));
}

#[test]
fn gesture_samples_and_motion_channels_link_only_together() {
    for (gestures, motion) in [(false, false), (true, false), (false, true), (true, true)] {
        let mut links = String::new();
        SwiftHooks {
            gestures,
            motion,
            ..SwiftHooks::default()
        }
        .emit(&mut links);
        assert_eq!(links.contains("func gestureMotionPose("), motion);
        assert_eq!(links.contains("func gestureMotionTarget("), motion);
        assert_eq!(links.contains("func gestureMotionVisual("), gestures);
        assert_eq!(
            links.contains("GestureSessionHost.sample("),
            gestures && motion
        );
        assert_eq!(links.contains(".gestureVisual("), gestures && motion);
    }
}

#[test]
fn box_shadow_transform_hook_is_emitted_only_when_selected() {
    let mut plain = String::new();
    SwiftHooks::default().emit(&mut plain);
    assert!(!plain.contains("syncBoxShadowTransformHook"));
    assert!(!plain.contains("BoxShadow"));

    let mut wired = String::new();
    SwiftHooks {
        box_shadow: true,
        ..SwiftHooks::default()
    }
    .emit(&mut wired);
    assert!(wired.contains(
        "@MainActor @inline(__always) func syncBoxShadowTransformHook(_ view: SessionView, _ id: UInt32, _ transform: CATransform3D) { view.syncBoxShadowTransform(id, transform) }"
    ));
    assert!(!wired.contains("syncGestureShadow"));
    for box_shadow in [false, true] {
        let mut links = String::new();
        SwiftHooks {
            gestures: true,
            box_shadow,
            ..SwiftHooks::default()
        }
        .emit(&mut links);
        let (_, sample) = links.split_once("func syncGestureShadow(").unwrap();
        assert_eq!(
            sample.contains("sessionView?.syncBoxShadowTransform(id, transform)"),
            box_shadow
        );
    }
}

#[test]
fn only_gesture_products_with_commit_handlers_dispatch_to_native_input() {
    for gestures in [false, true] {
        for gesture_commits in [false, true] {
            let mut links = String::new();
            SwiftHooks {
                gestures,
                gesture_commits,
                ..Default::default()
            }
            .emit(&mut links);
            let dispatch = gestures && gesture_commits;
            assert_eq!(links.contains("var gestureCommit:"), gestures);
            assert_eq!(links.contains("func dispatchGestureCommit("), dispatch);
            assert_eq!(
                links.matches("self?.dispatchGestureCommit(").count(),
                usize::from(dispatch)
            );
        }
    }
}
