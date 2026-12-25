//! The steps `expect state … !=`, `clock <ms>`, `pick` and `expect item` on a module view, the host
//! that `expect sound` needs, and the lines in the JSON rows.
use super::*;

const APP: &str = r#"use menu-button from "local/menu"
type Row = { name: string }
component App:
  state picked = "none"
  state count = 3
  state open = false
  state note: string? = none
  state said: string? = some("yes")
  state rows: Row[4] = []
  state passed = -1
  state off = false
  task wait mount:
    after(1000, due)
  action due:
    passed = performanceNow()
  action choose(key: string):
    picked = key
  action hide:
    off = !off
  view:
    column testId="root":
      menu-button items=`a|Add||\n-\nb|Later||disabled\nc|Swap||checked` pick=choose testId="menu" width=40 height=40
      menu-button items="a|Add||" testId="deaf" width=40 height=40
      column inert=off:
        menu-button items="a|Add||" pick=choose testId="inert" width=40 height=40
      button "Hide" press=hide testId="hide"
"#;

fn outcome(steps: &str) -> exact_op::Outcome {
    let dir = Dir::fresh().unwrap();
    let write = |name: &str, text: &str| std::fs::write(dir.0.join(name), text).unwrap();
    std::fs::create_dir_all(dir.0.join("modules/menu")).unwrap();
    write(
        "modules/menu/module.contract",
        "module:\n  view menu-button:\n    prop items: string\n    event pick(key: string)\n",
    );
    write(
        "app.json",
        r#"{"app":{"id":"dev.exact.menu","name":"Menu"},"packages":["local/menu"]}"#,
    );
    write("app.contract", APP);
    let steps: String = steps.lines().map(|l| format!("  {}\n", l.trim())).collect();
    write("app.test.contract", &format!("test \"steps\":\n{steps}"));
    exact_test(&dir.0, "app.test.contract")
}

/// The failures of one test that has these steps.
fn run(steps: &str) -> Vec<String> {
    let out = outcome(steps);
    let mut rows = failures(&out);
    assert_eq!(rows.len(), 1, "{:?}", out.findings);
    rows.remove(0).1
}

fn passes(steps: &str) {
    assert_eq!(run(steps), Vec::<String>::new(), "{steps}");
}

fn fails(steps: &str, why: &str) {
    let failed = run(steps);
    assert_eq!(failed.len(), 1, "{steps}: {failed:?}");
    assert!(failed[0].contains(why), "{steps}: {failed:?}");
}

#[test]
fn a_state_that_is_not_a_value() {
    for holds in [
        "picked != \"a\"",
        "count != 4",
        "open != true",
        "note != \"a\"",
        "said != \"no\"",
        "said != none",
        "rows != [1]",
    ] {
        passes(&format!("expect state {holds}"));
    }
    for (same, got) in [
        ("picked != \"none\"", "got \"none\""),
        ("count != 3", "got 3"),
        ("open != false", "got false"),
        ("note != none", "got none"),
        ("said != \"yes\"", "got some(\"yes\")"),
        ("rows != []", "got a list of length 0"),
    ] {
        fails(&format!("expect state {same}"), got);
    }
}

/// A comparison with a value that is not there, or of another type, would always hold.
#[test]
fn not_equal_never_holds_for_a_missing_value_or_another_type() {
    for (path, why) in [
        ("rows.0.name != \"a\"", "index 0 outside list of length 0"),
        ("nowhere != \"a\"", "no root observation"),
        ("picked.name != \"a\"", "through a scalar"),
        ("count != \"3\"", "cannot compare"),
        ("picked != 3", "cannot compare"),
        ("open != \"true\"", "cannot compare"),
        ("picked != none", "cannot compare"),
        ("rows != 1", "cannot compare"),
    ] {
        fails(&format!("expect state {path}"), why);
    }
}

#[test]
fn an_absolute_clock_counts_from_the_launch() {
    passes(
        "clock 400\nclock 999\nexpect state passed == -1\nclock 1000\nexpect state passed == 1000",
    );
    passes("clock +400\nclock 1000\nclock 1000\nexpect state passed == 1000");
    fails("clock 500\nclock 499", "clock 499 is in the past");
    // The clock of a relaunched app starts again.
    passes(
        "clock 900\nreload\nclock 500\nexpect state passed == -1\nclock 1000\nexpect state passed == 1000",
    );
}

#[test]
fn a_pick_chooses_an_item_of_a_module_view() {
    passes(
        "pick \"menu\" \"a\"\nexpect state picked == \"a\"\npick \"menu\" \"c\"\nexpect state picked == \"c\"",
    );
    fails("pick \"menu\" \"d\"", "\"menu\" has no item \"d\"");
    fails("pick \"menu\" \"-\"", "\"menu\" has no item \"-\"");
    fails(
        "pick \"menu\" \"b\"",
        "the item \"b\" of \"menu\" is disabled",
    );
    fails("pick \"menu\" cancel", "one key");
    fails("pick \"menu\" \"a\" \"c\"", "one key");
    fails("pick \"nowhere\" \"a\"", "\"nowhere\"");
    fails("pick \"deaf\" \"a\"", "refused");
    passes("pick \"inert\" \"a\"\nexpect state picked == \"a\"");
    fails(
        "tap \"hide\"\npick \"inert\" \"a\"",
        "visible, enabled module view",
    );
}

#[test]
fn an_item_of_a_module_view_is_disabled_or_enabled() {
    passes(
        "expect item \"menu\" \"a\" enabled\nexpect item \"menu\" \"b\" disabled\nexpect item \"menu\" \"c\" enabled",
    );
    fails(
        "expect item \"menu\" \"a\" disabled",
        "to be disabled, got enabled",
    );
    fails(
        "expect item \"menu\" \"b\" enabled",
        "to be enabled, got disabled",
    );
    fails(
        "expect item \"menu\" \"d\" disabled",
        "\"menu\" has no item \"d\"",
    );
    fails(
        "expect item \"menu\" \"-\" enabled",
        "\"menu\" has no item \"-\"",
    );
    fails("expect item \"nowhere\" \"a\" enabled", "\"nowhere\"");
    fails(
        "expect item \"hide\" \"a\" enabled",
        "\"hide\" is not a module view",
    );
}

#[test]
fn a_link_that_arrives_needs_a_host() {
    let out = outcome("type \"app\" \"lwb://history\"");
    let row = &out.result["tests"][0];
    assert_eq!(row["unknown"], "line 2 requires a host for a link");
}

#[test]
fn a_sound_needs_a_host() {
    for step in ["has", "missing"] {
        let out = outcome(&format!("clock data\nexpect sound {step} \"a.wav\""));
        let row = &out.result["tests"][0];
        assert_eq!(row["unknown"], "line 3 requires a host for a sound");
    }
}

#[test]
fn a_row_says_the_line_of_each_failure_and_each_expectation() {
    let out = outcome(
        "expect state count == 3\nexpect state count == 4\nexpect tree has \"x\"\nclock data\ntap \"nowhere\"\nexpect state count == 5",
    );
    let row = &out.result["tests"][0];
    let failures = row["failures"].as_array().unwrap();
    assert_eq!(failures.len(), 3, "{row}");
    assert!(failures[0].as_str().unwrap().contains("nowhere"), "{row}");
    assert_eq!(row["failure_lines"], serde_json::json!([6, 3, 4]));
    // The step after the failed tap did not run.
    assert_eq!(row["expects"], serde_json::json!([2, 3, 4]));
    let out = outcome("prefer root-font-size \"none\"\nexpect state count == 3");
    let row = &out.result["tests"][0];
    assert_eq!(row["failure_lines"], serde_json::json!([2]), "{row}");
    assert_eq!(row["expects"], serde_json::json!([]));
}

/// On a device a person types into the field that has the focus, so its handlers run.
#[test]
fn typing_gives_the_field_the_focus_first() {
    let dir = Dir::fresh().unwrap();
    let write = |name: &str, text: &str| std::fs::write(dir.0.join(name), text).unwrap();
    write(
        "app.contract",
        r#"component App:
  state history = ""
  action record(part: string):
    history = history + part
  view:
    main:
      input aria-label="A" input=record focus=record("[a]") blur=record("[/a]") testId="a"
      input aria-label="B" input=record focus=record("[b]") blur=record("[/b]") testId="b"
      input aria-label="Off" disabled=true input=record testId="off"
"#,
    );
    write(
        "app.test.contract",
        r#"test "typing"
  type "a" "1"
  expect focused "a"
  type "a" "2"
  type "b" "3"
  expect focused "b"
  expect state history == "[a]12[/a][b]3"
  type "off" "4" expect refusal
  expect focused "b"
"#,
    );
    let out = exact_test(&dir.0, "app.test.contract");
    assert_eq!(out.text, "1 tests, 0 failed", "{:?}", out.findings);
}
