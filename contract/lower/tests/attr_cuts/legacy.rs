use super::{compile, digest, lower, refused, sha, svg};
use exact_kernel_style::PropId;
use exact_plan::BindingKind;

#[test]
fn incompatible_replacements_keep_the_legacy_plan() {
    // These are the legacy digests for spellings whose semantics remain distinct.
    let legacy = [
        (
            "image \"/icon.png\" -exact-tint-color=\"red\"",
            "72d1a2b1698658383479572b7559381191c7242055db982e10b8673fe0010629",
        ),
        (
            "image \"/icon.png\" accent-color=\"red\"",
            "9c406120f0e5128b96f9767c8268f6ea58b624eb3a41732ba685f22feb6a2112",
        ),
        (
            "image \"/icon.png\" accent-color=\"auto\"",
            "ccb915faeec5c0fa33853cd2c94e14dffa1de28ba467d89172b6d3b616d9f4ce",
        ),
        (
            "image \"symbol:add\" -exact-tint-color=\"red\"",
            "dbcb1cf3fb852839031c7966e6d4eca37a2d3bd4775f9c17889259e9da588261",
        ),
        (
            "button \"OK\" -exact-tint-color=\"red\"",
            "aa69474a739a999b387ce1604d1408765bd5fd1353da708ab2769bcc695b6931",
        ),
        (
            "svg width=32 height=32 -exact-tint-color=\"red\"",
            "ccdb17e35ec5575ae825a41bf011a0935386a8ca9ec0e714676eb4c4618c377a",
        ),
        (
            "button \"OK\" appearance=\"none\" -exact-press-opacity=0.5",
            "291cffbdfa063ef5df7a68d726d15e64551415c7a2d261c5bcf9b795907c1e2f",
        ),
        (
            "video \"/clip.mp4\" preventsDisplaySleepDuringVideoPlayback=true",
            "4f0dca589c424917d30a3f20002fe1d8d5635da0d0cf341a415884d1b02c0594",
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
            "c35af48b4aede9fae0a112636fe56fa77e438d5227417245f2ee844af913fc20",
        );
    }
}

#[test]
fn svg_names_keep_their_legacy_rows_elsewhere() {
    let text = [
        (
            "feRadius",
            "316882df343a98a23274d4f89c73da1cdc185db95ec5567d7ed8d848b5a90428",
        ),
        (
            "feOrder",
            "4ffc3e0a3c521da64550785177cc55837aefc0e941e26f3e64a97ccdb19be985",
        ),
        (
            "textX",
            "775e4a0a4dd01a41567c14e9678e858ca6fdc0765395c3cbb9530d14eec7b265",
        ),
        (
            "textY",
            "358f9a627e4473ac83515f99ace1a9f6969623207d319a90d559917720290f17",
        ),
        (
            "textDx",
            "f4aeb051c5e33a5e0b4bdc647070cde62f910077917c48dff56f02279679eb1c",
        ),
        (
            "textDy",
            "f9973650a96528b72c31f227075a71e6b10059bac84618d7b38c14faa9453cc2",
        ),
    ];
    let lights = [
        (
            "lightX",
            "f19607317a5cf40c4be87878d72722a62a7d84ef9c2b396b1129cfa953d006c2",
        ),
        (
            "lightY",
            "fa2886633d16002ff18db0561c61abefe28aaa425569de91006df521f0327e3e",
        ),
        (
            "lightZ",
            "2f2f563e95f41b4fe76b3c4b3783dc89f593c6b335f0c56de3fa62e76477ddea",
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
