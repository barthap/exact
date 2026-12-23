use super::*;

#[test]
fn one_foreground_press_owns_the_browser_until_cancellation() {
    use exact_module_door::{
        lease::HostCoordinatorRegistry, Binding, CallOrigin, DoorError, ModuleDoor, PermissionState,
    };
    use std::collections::BTreeMap;

    let mut door =
        ModuleDoor::new(1, 1, Target::Ios, vec![schema()], Default::default(), false).unwrap();
    door.bind_package(
        PACKAGE_ID,
        "default",
        Binding::Double,
        [CORE.into()].into(),
        true,
        PermissionState::Granted,
    )
    .unwrap();
    let mut host = HostCoordinatorRegistry::default();
    let args = BTreeMap::from([("url".into(), "https://example.org/".into())]);
    let open = |door: &mut ModuleDoor, host: &mut HostCoordinatorRegistry, pressed, foreground| {
        door.admit_call(
            host,
            PACKAGE_ID,
            OPEN,
            &args,
            1,
            CallOrigin::UserGesture,
            pressed,
            foreground,
            false,
            None,
            None,
        )
    };
    assert!(matches!(
        open(&mut door, &mut host, false, true),
        Err(DoorError::UserActivationRequired { .. })
    ));
    assert!(matches!(
        open(&mut door, &mut host, true, false),
        Err(DoorError::ForegroundRequired { .. })
    ));
    let (call, _) = open(&mut door, &mut host, true, true).unwrap();
    assert!(matches!(
        open(&mut door, &mut host, true, true),
        Err(DoorError::Busy { .. })
    ));
    door.cancel_call(&mut host, call.request_id);
    assert!(door.pending_call(call.request_id).is_none());
    open(&mut door, &mut host, true, true).unwrap();
}
