use exact_linux::Host;
fn node(h: &Host, id: &str) -> Option<u32> {
    h.companion()
        .nodes
        .iter()
        .find_map(|(&n, m)| (m.test_id.as_deref() == Some(id)).then_some(n))
}
fn render(h: &mut Host) {
    for _ in 0..16 {
        h.frame().unwrap();
        if !h.stale() {
            return;
        }
    }
    panic!("scene did not settle");
}
fn capture(h: &Host, prefix: &str, phase: &str) {
    let frame = &h.presented().unwrap().frame;
    let bytes = frame
        .pixels
        .iter()
        .flat_map(|p| p.to_le_bytes())
        .collect::<Vec<u8>>();
    assert_eq!(bytes.len(), 720 * 140 * 4);
    std::fs::write(format!("{prefix}-{phase}.bgra"), bytes).unwrap();
    let id = node(h, "add").unwrap();
    println!(
        "phase={phase} url={} value={:?} add_inert={} add_presented={} add_rect={:?}",
        h.url(),
        h.text("total"),
        h.snapshot().inert(id),
        h.presented().unwrap().controls.iter().any(|c| c.node == id),
        h.snapshot().window_frame(id)
    );
}
fn main() {
    let args: Vec<_> = std::env::args().collect();
    let mut source = std::fs::read_to_string(&args[1]).unwrap();
    if args[3] == "/library" {
        source = source
            .replace(
                "  home \"/\"",
                "  tab start \"/\" Missing\n  tab home \"/library\"",
            )
            .replace("\"/item\"", "\"/library/item\"");
    }
    let mut h: Host = Host::boot(
        contract::compile(&source).unwrap(),
        &args[3],
        (),
        (),
        (720, 140),
    )
    .unwrap();
    render(&mut h);
    capture(&h, &args[2], "initial");
    assert_eq!(h.text("total").as_deref(), Some("Total 0"));
    let id = node(&h, "add").unwrap();
    let (left, top, w, height) = h.snapshot().window_frame(id).unwrap();
    let (x, y) = (left + w / 2.0, top + height / 2.0);
    assert_eq!((x, y), (520.0, 22.0));
    println!("pointer_down({x}, {y})");
    h.pointer_down(x, y).unwrap();
    render(&mut h);
    capture(&h, &args[2], "down");
    println!("pointer_up({x}, {y})");
    h.pointer_up(x, y).unwrap();
    render(&mut h);
    capture(&h, &args[2], "up");
    assert_eq!(h.text("total").as_deref(), Some(args[4].as_str()));
}
