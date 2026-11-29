//! The IEEE 9-bus grid as a block diagram (plan task 4). Needs target/golden/case9.py from `make golden`.
use ferrofire::model::diagram::{import::import_case, to_yaml};
use ferrofire::model::{Model, Value};
use ferrofire::power::{case, Islands, Power};

fn case9() -> case::Case {
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/golden/case9.py");
    case::load_file(&p).unwrap()
}
fn analog(m: &Model, tag: &str) -> f64 {
    match m.get(tag) {
        Some(Value::Analog(x)) => x,
        v => panic!("{tag}: {v:?}"),
    }
}

#[test]
fn case9_import_matches_golden() {
    let d = import_case(&case9());
    let m = Model::load(&to_yaml(&d)).unwrap();
    let p = Power::new(case9(), Islands::Fail, false, &[], &[]).unwrap();
    for i in 1..=9 {
        for (f, tol) in [("voltage", 1e-4), ("angle", 1e-3)] {
            let tag = format!("bus-{i}.{f}");
            let want = p.get(p.tag_index(&tag).unwrap());
            assert!((analog(&m, &tag) - want).abs() < tol, "{tag}");
        }
    }
}

#[test]
fn case9_import_has_a_breaker_per_branch_and_a_grid_layout() {
    let d = import_case(&case9());
    let count = |ty: &str| d.blocks.iter().filter(|b| b.ty == ty).count();
    assert_eq!(
        (
            count("bus"),
            count("line"),
            count("generator"),
            count("load")
        ),
        (9, 9, 3, 3)
    );
    assert_eq!(count("breaker"), 9);
    assert!(d.blocks.iter().all(|b| b.at.is_some()));
    assert!(d.blocks.iter().any(|b| b.id == "line_4_5"));
}

#[test]
fn transformers_and_repeats_are_imported() {
    let mut c = case9();
    c.branch[0][case::TAP] = 1.05;
    c.branch.push(c.branch[1]);
    c.gen[0][case::GEN_STATUS] = 0.0;
    let d = import_case(&c);
    let ids: Vec<_> = d.blocks.iter().map(|b| b.id.as_str()).collect();
    assert!(ids.contains(&"transformer_1_4") && ids.contains(&"line_4_5_2"));
    assert!(ids.contains(&"breaker_4_5_2") && !ids.contains(&"gen_1"));
    assert!(Model::load(&to_yaml(&d)).is_ok());
}

#[test]
fn import_case_subcommand_prints_a_loadable_diagram() {
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/golden/case9.py");
    let o = std::process::Command::new(env!("CARGO_BIN_EXE_ferrofire"))
        .arg("import-case")
        .arg(&p)
        .output()
        .unwrap();
    assert!(o.status.success());
    assert!(Model::load(&String::from_utf8(o.stdout).unwrap()).is_ok());
    let o = std::process::Command::new(env!("CARGO_BIN_EXE_ferrofire"))
        .args(["import-case", "nope.py"])
        .output()
        .unwrap();
    assert!(!o.status.success());
}

// ---- task 7: models/ieee9.yaml, the grid with governors and AGC ---------------------------------------------------

const MODEL: &str = include_str!("../models/ieee9.yaml");

fn step(m: &mut Model, seconds: f64) {
    (0..(seconds / 0.1).round() as usize).for_each(|_| m.step(0.1));
}
fn trip(m: &mut Model, branch: &str) {
    m.apply_writes(&[(format!("{branch}.active"), Value::Binary(false))]);
}

#[test]
fn ieee9_steady_state_matches_case9() {
    let mut m = Model::load(MODEL).unwrap();
    let p = Power::new(case9(), Islands::Fail, false, &[], &[]).unwrap();
    for i in 1..=9 {
        for (f, tol) in [("voltage", 1e-4), ("angle", 1e-3)] {
            let tag = format!("bus-{i}.{f}");
            let want = p.get(p.tag_index(&tag).unwrap());
            assert!((analog(&m, &tag) - want).abs() < tol, "{tag}");
        }
    }
    for _ in 0..100 {
        m.step(0.1);
        assert!(analog(&m, "freq.df_hz").abs() < 1e-4);
    }
    assert!(analog(&m, "agc.z").abs() < 1e-3);
}

#[test]
fn ieee9_gen3_trip() {
    let mut m = Model::load(MODEL).unwrap();
    step(&mut m, 1.0);
    trip(&mut m, "branch-1_3-6");
    let mut low: f64 = 60.0;
    for _ in 0..50 {
        m.step(0.1);
        low = low.min(analog(&m, "freq.hz"));
    }
    assert!(low < 59.9, "{low}");
    step(&mut m, 120.0);
    assert!((analog(&m, "freq.hz") - 60.0).abs() < 0.01);
}

fn assert_finite(m: &Model) {
    m.tags().for_each(|t| {
        if let Some(Value::Analog(x)) = m.get(t.0) {
            assert!(x.is_finite(), "{}: {x}", t.0);
        }
    })
}

fn peek(m: &Model, n: &str) -> f64 {
    m.peek(n).unwrap_or_else(|| panic!("no symbol {n}"))
}

#[test]
fn islanding_the_slack_keeps_the_load_island_up() {
    let mut m = Model::load(MODEL).unwrap();
    step(&mut m, 1.0);
    trip(&mut m, "branch-1_1-4");
    let (mut low, mut high): (f64, f64) = (60.0, 60.0);
    for _ in 0..50 {
        m.step(0.1);
        assert_finite(&m);
        low = low.min(analog(&m, "freq.hz"));
        high = high.max(peek(&m, "gen_1.hz"));
    }
    assert!(low < 59.9, "{low}");
    // islands call 6: the slack's bus stays energized in its own island, unloaded, so its unit speeds up
    assert!(high > 60.0, "{high}");
    assert!(analog(&m, "bus-1.voltage") > 0.9);
    for i in 2..=9 {
        // sags with the slack's 71.6 MW gone (bus 9 reads 0.88, bus 4 0.90): energized, not dark
        assert!(analog(&m, &format!("bus-{i}.voltage")) > 0.85, "bus {i}");
    }
    // unit 1 sits in island 2 and delivers nothing
    assert_eq!(analog(&m, "generator-1_bus-1.mw"), 0.0);
    assert!(analog(&m, "bus-2.gen_mw") > 0.0 && analog(&m, "bus-3.gen_mw") > 0.0);
    // the internal island symbols: the load island is 1, the slack's is 2, and none is ever published
    let isl = |n: &str| m.peek(n).unwrap();
    assert_eq!(isl("bus-1.island"), 2.0);
    assert!((2..=9).all(|i| isl(&format!("bus-{i}.island")) == 1.0));
    assert_eq!(isl("generator-1_bus-1.island"), 2.0);
    assert_eq!(isl("generator-1_bus-2.island"), 1.0);
    assert!(m.snapshot().iter().all(|(n, _)| !n.ends_with(".island")));
    step(&mut m, 120.0);
    assert!((analog(&m, "freq.hz") - 60.0).abs() < 0.01);
    // the governor unloads unit 1 and it settles above 60 under droop
    let g1 = peek(&m, "gen_1.hz");
    step(&mut m, 20.0);
    let later = peek(&m, "gen_1.hz");
    assert!(g1 > 60.0 && (later - g1).abs() < 1e-3, "{g1} then {later}");
}

#[test]
fn tripping_every_generator_leaves_no_nan() {
    let mut m = Model::load(MODEL).unwrap();
    step(&mut m, 1.0);
    for b in ["branch-1_1-4", "branch-1_3-6", "branch-1_8-2"] {
        trip(&mut m, b);
    }
    for _ in 0..300 {
        m.step(0.1);
        assert_finite(&m);
    }
}

#[test]
fn ieee9_step_fits_dt() {
    let mut m = Model::load(MODEL).unwrap();
    let t = std::time::Instant::now();
    step(&mut m, 100.0);
    let el = t.elapsed();
    println!("mean step {:?}", el / 1000);
    assert!(el.as_secs_f64() < 1000.0 * 0.1);
}

#[test]
fn warnings_flag_what_the_import_drops() {
    use ferrofire::model::diagram::import::warnings;
    let mut c = case9();
    assert!(warnings(&c).is_empty());
    c.bus[8][case::BS] = 19.0;
    c.gen[0][case::GEN_STATUS] = 0.0;
    c.branch[0][case::BR_STATUS] = 0.0;
    c.branch[1][case::TAP] = 1.05;
    c.branch[1][case::BR_B] = 0.1;
    c.base_mva = 50.0;
    assert_eq!(warnings(&c).len(), 5);
    c.bus[7][case::BUS_TYPE] = case::NONE;
    assert_eq!(warnings(&c).len(), 6);
}

#[test]
fn import_case_subcommand_warns_on_stderr() {
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/golden/case14.py");
    let o = std::process::Command::new(env!("CARGO_BIN_EXE_ferrofire"))
        .arg("import-case")
        .arg(&p)
        .output()
        .unwrap();
    assert!(o.status.success());
    assert!(String::from_utf8(o.stderr).unwrap().contains("bus shunt"));
}
