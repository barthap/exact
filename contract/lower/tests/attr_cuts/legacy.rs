use super::{compile, digest, lower, refused, sha, svg};
use exact_kernel_style::PropId;
use exact_plan::BindingKind;

#[test]
fn incompatible_replacements_keep_the_legacy_plan() {
    // These are the legacy digests for spellings whose semantics remain distinct.
    let legacy = [
        (
            "image \"/icon.png\" -exact-tint-color=\"red\"",
            "d4ba66c2b646959fa6f82ea0de51be98083eb15fac7e319761ca37f1979d67c3",
        ),
        (
            "image \"/icon.png\" accent-color=\"red\"",
            "e71449325187300f2fa3548525c8b7ed65c69fdca0a62ed7e29352e6552cf075",
        ),
        (
            "image \"/icon.png\" accent-color=\"auto\"",
            "04182e61890988a569717abca5960e3a9993e2ec2df2fd08eab03d3bd73dd714",
        ),
        (
            "image \"symbol:add\" -exact-tint-color=\"red\"",
            "9818f9505e82d2e597864d68de9c2e18880944017d0882b639063fbe2e5db04f",
        ),
        (
            "button \"OK\" -exact-tint-color=\"red\"",
            "2d074626d3debfa0c1992a2806965608b2bf1e872d5444e190718947d99f5d8a",
        ),
        (
            "svg width=32 height=32 -exact-tint-color=\"red\"",
            "fbdd807a15bfd47ab71bc106cd2e43125d2b4a2bb8478abcd3ce2c5814faf4b5",
        ),
        (
            "button \"OK\" appearance=\"none\" -exact-press-opacity=0.5",
            "b61d85453e0e16593c2500a5676f838e8c85f2de8b6deb9ebaf4031b529a1449",
        ),
        (
            "video \"/clip.mp4\" preventsDisplaySleepDuringVideoPlayback=true",
            "9e90195f8ba4d823b3e82c73b2fc2d56e94691d528396ec3acce1814f9cda8e5",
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
            "6c70931fe4c6af00c6a9849419f8d9d303dbec2ffe8550b9de6b9215e26fdbb9",
        );
    }
}

#[test]
fn svg_names_keep_their_legacy_rows_elsewhere() {
    let text = [
        (
            "feRadius",
            "0edde452cafb4be34fc2e2c5c065fdfed3f5fd69bd360448feda5ad484c6f86b",
        ),
        (
            "feOrder",
            "9f3a79099319e6b77f99b040955ffe7bfc6b6be2d985642998d36a013819b6e8",
        ),
        (
            "textX",
            "45205f77027b15a60ae86e4490954fbe58dbbbce043b2434955e263728f61ce3",
        ),
        (
            "textY",
            "67ae1959dd6a4b36e80ff1a447f9f5dea0361ec143f0a8405b95ff67790b776a",
        ),
        (
            "textDx",
            "d26fe3cc9e7647eed2dbb54d87d19866403fe03ea36477be6615e37d8696caaf",
        ),
        (
            "textDy",
            "7ac835bd4bd735af0fb350c26a25ca48b79a29670e19bf546b4afa02488097c7",
        ),
    ];
    let lights = [
        (
            "lightX",
            "9c1531d5ef1c86e6b590e64400928de7b2933b5242e0b63b2b9ce24f36f7e060",
        ),
        (
            "lightY",
            "26df9b88ed5ebc2a63ef082d0446eed08bb3aa43b6c5cfa0c1947598b50c1b10",
        ),
        (
            "lightZ",
            "d19e2cb9a96440b760d0a1df5f99b244041cfb733302eab93437aaa49acb5899",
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
