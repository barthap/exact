use super::{compile, digest, lower, refused, sha, svg};
use exact_kernel_style::PropId;
use exact_plan::BindingKind;

#[test]
fn incompatible_replacements_keep_the_legacy_plan() {
    // These are the legacy digests for spellings whose semantics remain distinct.
    let legacy = [
        (
            "image \"/icon.png\" -exact-tint-color=\"red\"",
            "adcb312cbe5154a2aec607685bd5d556fe73763de4e9387f941d5febfe6d1794",
        ),
        (
            "image \"/icon.png\" accent-color=\"red\"",
            "4b80f9495c620f55e7b7ddc8a34184d250cce9eb8d3bd3ca300b2ff4214b542b",
        ),
        (
            "image \"/icon.png\" accent-color=\"auto\"",
            "1740c71ba8701e0ec447e7df374a11910c4b4e8d0ddf9867a5777125db4066fb",
        ),
        (
            "image \"symbol:add\" -exact-tint-color=\"red\"",
            "462503f67caef62d7289bfb21ca579231e7ed55d785e534d3fc92044590e91f2",
        ),
        (
            "button \"OK\" -exact-tint-color=\"red\"",
            "c29d04d9f36a1bc388eb7006acc35b1457346ea4e50deade66abab0e4ec64f22",
        ),
        (
            "svg width=32 height=32 -exact-tint-color=\"red\"",
            "da9ab70aa7b21f9bd0cc7cf1ef0024a1a2f5acd5c9ae31b2aeaf333eb5579bac",
        ),
        (
            "button \"OK\" appearance=\"none\" -exact-press-opacity=0.5",
            "80bbfd354677178f710747f059d9b93d4818aed95f7d0afc9c962e7ab2e45889",
        ),
        (
            "video \"/clip.mp4\" preventsDisplaySleepDuringVideoPlayback=true",
            "d09da2696260336c107fbd069da932a677c611259927d90d1cd6b12a0d0e4867",
        ),
    ];
    for mapped in [false, true] {
        let outcomes: Vec<_> = legacy
            .iter()
            .filter_map(|(view, expected)| match lower(view, mapped) {
                Ok(plan) if sha(&plan) == *expected => None,
                Ok(plan) => Some(format!("{view}: {} != {expected}", sha(&plan))),
                Err(errors) => Some(format!("{view}: {errors:?}")),
            })
            .collect();
        assert!(outcomes.is_empty(), "{}", outcomes.join("\n"));
        refused(
            "button \"OK\" -exact-press-opacity-to=0.5",
            "`:active`",
            mapped,
        );
    }
}

#[test]
fn grouped_list_requires_list_style_directly() {
    for style in ["inset-grouped", "grouped", "plain"] {
        let view = format!("list listStyle=\"{style}\"");
        for mapped in [false, true] {
            let plan = lower(&view, mapped).unwrap();
            let row = plan
                .nodes
                .iter()
                .flat_map(|node| node.bindings.iter())
                .map(|id| plan.binding(id))
                .find(|row| row.kind == BindingKind::Prop && row.id == PropId::ListStyle as u16)
                .unwrap();
            assert!(row.written, "{view}");
        }
    }
}

#[test]
fn proposed_replacements_select_different_bindings() {
    for (old, new) in [
        (
            "image \"/icon.png\" -exact-tint-color=\"red\"",
            "image \"/icon.png\" accent-color=\"red\"",
        ),
        (
            "image \"symbol:add\" -exact-tint-color=\"red\"",
            "image \"symbol:add\" color=\"red\"",
        ),
        (
            "button \"OK\" -exact-tint-color=\"red\"",
            "button \"OK\" accent-color=\"red\"",
        ),
        (
            "svg width=32 height=32 -exact-tint-color=\"red\"",
            "svg width=32 height=32 color=\"red\"",
        ),
        (
            "button \"OK\" appearance=\"none\" -exact-press-opacity=0.5",
            "button \"OK\" appearance=\"none\"\n      :active\n        opacity=0.5",
        ),
        (
            "video \"/clip.mp4\" preventsDisplaySleepDuringVideoPlayback=true",
            "video \"/clip.mp4\" wakelock=\"screen\"",
        ),
    ] {
        for mapped in [false, true] {
            assert_ne!(digest(old, mapped), digest(new, mapped), "{old}\n{new}");
        }
    }
}

#[test]
fn tint_keeps_motion_and_the_shared_and_disabled_values() {
    let source = r#"keyframes Tint
  from -exact-tint-color="red"
  to -exact-tint-color="blue"

style Ink
  -exact-tint-color="red"

component App
  state muted = true
  view
    image "/icon.png" class=Ink disabled=muted transition="-exact-tint-color 1s" animation="Tint 1s"
      :disabled
        -exact-tint-color="gray"
"#;
    for mapped in [false, true] {
        assert_eq!(
            sha(&compile(source, mapped).unwrap()),
            "74cd48e8a3286da029f1092244c8d671a5e483e49c0549c50bcaf6b8c4a6fbc6",
        );
    }
}

#[test]
fn svg_names_keep_their_legacy_rows_elsewhere() {
    let text = [
        (
            "feRadius",
            "4bd92fc4b9d7a1e3fee291e111b3317d14db2fba58b145968824780bab7c86e1",
        ),
        (
            "feOrder",
            "bee19cc91238112338377f6c5ee5ac532718241248dc2a7ddbd7f60f322b4ee9",
        ),
        (
            "textX",
            "5941505d7608b1ed7e3789c048dfe092d33617e27951dd71d469839e924d6f8e",
        ),
        (
            "textY",
            "26b073c9bf94196c264bc283d4c383794bbfc7f5d0db2529f997d5306abe7226",
        ),
        (
            "textDx",
            "0fd40db8449a1fadf0508a37894391775bda04e837441a50c9bfcd92b9350ae8",
        ),
        (
            "textDy",
            "5c3ed82d2215f910239be3d086e8746dc2a8093f5985b0fcf45ee7b74458e48f",
        ),
    ];
    let lights = [
        (
            "lightX",
            "5304c1dd1ec1781634ce65f27e5264998a0ac05156e7921979482eab63e46dad",
        ),
        (
            "lightY",
            "32eae10f0e24359a3f4c73690c503eb91799c78cc03ecc702939196af92f4953",
        ),
        (
            "lightZ",
            "a4f3dfc81858cfc1bc8a6decd310e16060c888148f858c745b2e77f5e03af387",
        ),
    ];
    for mapped in [false, true] {
        for (old, prior) in text {
            assert_eq!(
                digest(&format!("text \"Words\" {old}=\"2\""), mapped),
                prior,
                "{old}"
            );
        }
        for (old, prior) in lights {
            assert_eq!(digest(&svg("feOffset", old, "2"), mapped), prior, "{old}");
        }
    }
}
