use parcel::driver::{Mode, Sources, check_file};
use parcel::mir::Inst;
use std::path::Path;

#[test]
fn known_calls_skip_guards_and_dynamic_calls_share_only_pending_checks() {
    let source = r#"@bake(std.compile)
declare guard(x:int, y:int) {
    proof { x > 0; y > 0 } incorrect { compile.prevent() }
}
declare main() {
    var n = 2
    guard(1, 2)
    guard(1, n)
    guard(2, n)
    guard(n, n)
}"#;
    let program = check_file(
        Path::new("main.parcel"),
        source.into(),
        &mut Sources::default(),
        Mode::Build,
    )
    .unwrap();
    let bodies = program.bodies();
    let main = bodies.iter().find(|f| f.main).unwrap();
    let targets: Vec<_> = main
        .code
        .iter()
        .filter_map(|inst| match inst {
            Inst::Call(id, _) => Some(*id),
            _ => None,
        })
        .collect();
    let checks: Vec<_> = targets
        .iter()
        .map(|id| {
            bodies[*id]
                .code
                .iter()
                .filter(|inst| matches!(inst, Inst::Branch(..)))
                .count()
        })
        .collect();
    assert_eq!(checks, [0, 1, 1, 2]);
    assert_eq!(targets[1], targets[2]);
}
