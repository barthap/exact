#![cfg(debug_assertions)]
use exact_linux::Host;

#[path = "support/panes.rs"]
mod panes;

struct Driver {
    host: Host,
}

impl Driver {
    fn launch(source: &str, url: &str, width: u32) -> Self {
        let plan = contract::compile(source).unwrap();
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        exact_linux_api::describe(root, &plan, true).unwrap();
        let mut d = Self {
            host: Host::boot(plan, url, (), (), (width, 200)).unwrap(),
        };
        d.show();
        d
    }

    fn show(&mut self) {
        self.host.frame().unwrap();
    }

    fn key(&mut self, key: &'static str) {
        self.host.stroke(key, Default::default(), false).unwrap();
        self.show();
    }

    fn click(&mut self, x: i32, y: i32) {
        self.host.pointer_down(x as f32, y as f32).unwrap();
        self.host.pointer_up(x as f32, y as f32).unwrap();
        self.show();
    }

    fn width(&mut self, width: u32) {
        self.host.resize((width, 200)).unwrap();
        self.show();
    }

    fn wheel(&mut self, x: i32, y: i32) {
        self.host.wheel(x as f32, y as f32, 30.).unwrap();
        self.show();
    }
}

#[test]
#[cfg(all(
    target_os = "macos",
    target_arch = "aarch64",
    not(any(
        feature = "desktop-audio",
        feature = "loopback",
        feature = "commands",
        feature = "copy-output",
        feature = "text-export",
        feature = "shortcut-menu",
        feature = "follow-end",
        feature = "range-text"
    ))
))]
fn unsplit_hello_keeps_its_storage() {
    let d = Driver::launch(include_str!("../../../apps/hello/app.contract"), "/", 667);
    assert!(std::mem::size_of_val(d.host.companion()) <= 104);
    let fits = |size| size <= 7064;
    let bytes = std::mem::size_of_val(&d.host);
    assert!(fits(bytes));
    assert!(!fits(bytes + 384));
}

#[test]
fn installed_split_checks_the_same_reader_as_source() {
    let mut plan = contract::compile(include_str!("split.contract")).unwrap();
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let app = exact_linux_api::describe(root, &plan, true).unwrap();
    let load = |p: &exact_plan::Plan| {
        let bytes = exact_linux_api::encode(&app, p).unwrap();
        exact_linux_api::decode_desktop::<false, false>(&bytes)
    };
    load(&plan).unwrap();
    panes::break_split_index(&mut plan);
    assert!(load(&plan).unwrap_err().contains("viewport-fields"));
}
