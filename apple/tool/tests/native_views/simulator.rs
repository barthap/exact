use super::{repo_root, xctest};

pub(super) fn check_native_fixture(
    name: &str,
    contract: &str,
    test: &str,
    source: &str,
) -> exact_apple_tool::Result<()> {
    use exact_apple_tool::{build, simulator::Simulator};
    let product = build::build_app_core_from(
        build::Options {
            simulator: true,
            development: false,
            reference: false,
        },
        name,
        &repo_root().join("apple/tool/tests").join(contract),
    )?;
    let mut device = Simulator::named(&format!("{name}-{}", std::process::id()))?;
    let result = device.install(&product).and_then(|()| {
        let source = source.replace("PRODUCT_IDENTIFIER", &product.identifier);
        xctest::run_xctest(&device, test, &source)
    });
    device.delete()?;
    result
}

#[test]
#[ignore = "drags a MapKit view on an owned iOS simulator"]
fn map_reports_a_pan_and_a_camera_change_across_the_date_line() -> exact_apple_tool::Result<()> {
    check_native_fixture(
        "map-camera",
        "../../../modules/packages/maps/tests/places/app.contract",
        "testMapCamera",
        include_str!("../../../../modules/packages/maps/tests/places/Observe.swift"),
    )
}

#[test]
fn seeded_map_registration_requires_a_placed_view_and_its_schema() {
    use exact_apple_tool::build::native_views::local;
    let dir = repo_root().join("modules/packages/maps/tests/places");
    let mut placed = contract::compile_path(&dir.join("app.contract")).unwrap();
    let hello = contract::compile("component App:\n  view:\n    text \"Hello\"\n").unwrap();
    for provider in [local::ios, local::macos] {
        let packages = provider(&placed, &dir).unwrap();
        assert!(packages.views && packages.selected() && !packages.calls);
        assert!(packages.purposes.is_empty());
        assert!(!provider(&hello, &dir).unwrap().selected());
    }
    placed.views[0].extension = placed.views[0].tag;
    for provider in [local::ios, local::macos] {
        assert!(provider(&placed, &dir).err().unwrap().contains("Recompile"));
    }
}
