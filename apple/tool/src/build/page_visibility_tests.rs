use super::*;

#[test]
fn page_visibility_reaches_a_plan_that_reads_it() {
    let app = |field: &str| {
        contract::compile(&format!(
            "type Facts = {{ {field} }}\ncomponent App:\n  resource page = exactPage() as shape Facts\n  view:\n    text `${{page.{}}}`\n",
            field.split(':').next().unwrap()
        ))
        .unwrap()
    };
    for (plan, own, worker, linked) in [
        (app("visibilityState: string"), Own::Core, false, true),
        (app("navigationType: string"), Own::Core, false, false),
        (app("visibilityState: string"), Own::Core, true, false),
        (app("navigationType: string"), Own::DynamicCore, false, true),
    ] {
        let (mut header, mut registry) = (String::new(), String::new());
        Selected::of(&BuildAction::LinkOwn(own)).emit_page_visibility(
            &plan,
            worker,
            &mut header,
            &mut registry,
        );
        assert_eq!(header.contains("exact_session_visibility"), linked);
        assert_eq!(registry.contains("func publishVisibility"), linked);
    }
}
