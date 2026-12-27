use conservation_lint::*;
use std::fs;
use tempfile::TempDir;

fn lint(files: &[(&str, &str)]) -> Vec<Diagnostic> {
    let d = TempDir::new().unwrap();
    fs::create_dir_all(d.path().join("src")).unwrap();
    for (n, c) in files {
        fs::write(d.path().join(n), c).unwrap();
    }
    lint_crate(d.path())
}
fn loud(d: &[Diagnostic]) -> usize {
    d.iter()
        .filter(|d| d.level != DiagnosticLevel::Note)
        .count()
}

#[test]
fn unrelated_weight_and_scale_are_not_a_violation() {
    let d = lint(&[(
        "src/lib.rs",
        "const LOSS_WEIGHT: f64 = 0.5;\nconst LOSS_SCALE: f64 = 2.0;\n",
    )]);
    assert_eq!(loud(&d), 0, "{d:?}");
}

#[test]
fn test_count_comment_is_counted_per_file() {
    let d = lint(&[
        ("src/a.rs", "// 1 test\n#[test]\nfn a() {}\n"),
        ("src/b.rs", "#[test]\nfn b() {}\n"),
    ]);
    assert_eq!(loud(&d), 0, "{d:?}");
}

#[test]
fn nothing_scanned_is_not_a_pass() {
    let d = TempDir::new().unwrap();
    assert!(lint_crate(d.path())
        .iter()
        .any(|d| d.level == DiagnosticLevel::Error));
}

#[test]
fn plain_small_arrays_are_not_distributions() {
    let d = lint(&[("src/lib.rs", "fn corners() { let _x = &[0.1, 0.2]; }\n")]);
    assert_eq!(loud(&d), 0, "{d:?}");
}

#[test]
fn nan_tolerance_does_not_pass() {
    let d = TempDir::new().unwrap();
    fs::create_dir_all(d.path().join("src")).unwrap();
    fs::write(
        d.path().join("src/lib.rs"),
        "const A_X: f64 = 1.0;\nconst A_TOTAL: f64 = 9.0;\n",
    )
    .unwrap();
    let data = SourceExtractor::new().extract_crate(d.path());
    let out = ConservationChecker::new()
        .with_tolerance(f64::NAN)
        .check(&data);
    assert!(out.iter().any(|d| d.level == DiagnosticLevel::Error));
}

#[test]
fn json_output_with_errors_exits_nonzero() {
    let d = TempDir::new().unwrap();
    fs::create_dir_all(d.path().join("src")).unwrap();
    fs::write(
        d.path().join("src/lib.rs"),
        "const A_X: f64 = 1.0;\nconst A_TOTAL: f64 = 9.0;\n",
    )
    .unwrap();
    let st = std::process::Command::new(env!("CARGO_BIN_EXE_conservation-lint"))
        .arg("--json")
        .arg(d.path())
        .output()
        .unwrap()
        .status;
    assert!(!st.success());
}
