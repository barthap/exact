use super::*;

fn emit(growing_textarea: bool, markdown: bool) -> String {
    let mut hooks = String::new();
    SwiftHooks {
        field: true,
        textarea: true,
        growing_textarea,
        markdown,
        ..SwiftHooks::default()
    }
    .emit(&mut hooks);
    hooks
}

#[test]
fn only_content_sizing_selects_the_growing_editor() {
    for growing_textarea in [false, true] {
        for typography in [false, true] {
            let mut hooks = SwiftHooks {
                field: true,
                textarea: true,
                growing_textarea,
                typography,
                ..SwiftHooks::default()
            };
            let mut sources = Vec::new();
            hooks.select_editors(false, false, &mut sources);
            let mut registry = String::new();
            hooks.emit(&mut registry);
            let styled = growing_textarea && typography;
            assert_eq!(registry.contains("GrowingTextArea.self"), growing_textarea);
            assert_eq!(registry.contains("StyledGrowingTextArea.self"), styled);
            for file in ["EditorLines.swift", "StyledGrowingTextArea.swift"] {
                assert_eq!(sources.iter().any(|p| p.ends_with(file)), styled);
            }
        }
    }
}

#[test]
fn markdown_menu_links_only_for_source_editors() {
    for (props, expected) in [
        ("", false),
        (r#" markup="none" bind=body"#, false),
        (r#" markup="markdown" bind=body readonly=true"#, false),
        (r#" markup="markdown" value="Preview""#, false),
        (
            " markup=\"markdown\" readonly=true\n      textarea bind=body aria-label=\"Plain\"",
            false,
        ),
        (r#" markup="markdown" bind=body disabled=true"#, false),
        (r#" markup="markdown" bind=body inert=true"#, false),
        (r#" markup="markdown" bind=body"#, true),
        (r#" markup="markdown" readonly=false"#, true),
        (r#" markup="markdown" readonly=styled bind=body"#, true),
        (r#" markup=(styled ? "markdown" : "none") bind=body"#, true),
    ] {
        let plan = contract::compile(&format!(
            "component App\n  state styled = true\n  state body = \"\"\n  view\n    column\n      textarea aria-label=\"Body\"{props}\n"
        ))
        .unwrap();
        let textarea = crate::selection::textarea(&plan);
        let selected = markdown_source(&plan, textarea, false);
        assert!(markdown_source(&plan, textarea, true));
        assert!(!markdown_source(&plan, false, true));
        let (mut sources, mut header) = (Vec::new(), String::new());
        link_markdown(selected, &mut sources, &mut header);
        for (growing, base) in [(false, "SceneTextArea"), (true, "GrowingTextArea")] {
            let hooks = emit(growing, selected);
            assert_eq!(hooks.contains("MarkdownTextArea.self"), expected);
            let alias =
                format!("typealias MarkdownTextAreaBase = {base}\n@MainActor func installEditor");
            assert_eq!(hooks.contains(&alias), expected);
        }
        for file in ["MarkdownMenu.swift", "MarkdownEdit.swift"] {
            assert_eq!(
                sources.iter().any(|p| p.ends_with(file)),
                expected,
                "{props}"
            );
        }
        assert_eq!(header.contains("exact_mac_markdown("), expected);
    }
}
