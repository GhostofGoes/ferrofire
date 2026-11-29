//! A refused `power.drive` write is logged once, not once per step and not never.
use ferrofire::model::Model;
use ferrofire::trace;
use std::path::Path;

#[test]
fn a_refused_drive_write_leaves_one_log_line() {
    trace::init();
    let log = std::env::temp_dir().join(format!("ff-feeder-log-{}.log", std::process::id()));
    trace::set_output(Some(std::fs::File::create(&log).unwrap()));
    let feeder =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/feeder/ieee13.feeder.json");
    let tap = "transformer_reg1.tap_setting_wdg2";
    let yaml = format!(
        "version: 1\ndt: 0.05\npower:\n  feeder: {}\n  drive:\n    {tap}: \"9.0\"\n",
        feeder.display()
    );
    let mut m = Model::load(&yaml).unwrap();
    for _ in 0..5 {
        m.step(0.05);
    }
    trace::set_output(None);
    let got = std::fs::read_to_string(&log).unwrap();
    std::fs::remove_file(&log).unwrap();
    assert_eq!(got.lines().count(), 1, "{got}");
    assert!(
        got.starts_with("Warn: ") && got.contains(tap) && got.contains("outside"),
        "{got}"
    );
}
