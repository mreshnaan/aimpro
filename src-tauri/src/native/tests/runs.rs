//! Tests for `runs.rs`, kept out of the source file (docs/CODE_STANDARDS.md).

use super::*;

fn run(dir: &Path, name: &str, score: f64, agent: &str) -> String {
    let file = dir.join(name);
    std::fs::write(&file, format!(r#"{{"agent":"{agent}","result":{{"score":{score}}}}}"#)).unwrap();
    file.to_string_lossy().into_owned()
}

#[test]
fn keeps_the_best_run_per_drill() {
    let dir = std::env::temp_dir().join(format!("aimpro-runs-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let runs = Runs::new(dir.clone());
    let code = "0123456789abcdef";
    assert!(runs.best(code).is_none());
    runs.finished(Some(&run(&dir, &format!("run-{code}-1.json"), 50.0, "jett")), Some(50.0));
    runs.finished(Some(&run(&dir, &format!("run-{code}-2.json"), 40.0, "raze")), Some(40.0));
    let best = runs.best(code).unwrap();
    assert_eq!(best.agent.as_deref(), Some("jett"));
    runs.finished(Some(&run(&dir, &format!("run-{code}-3.json"), 70.0, "Bad Agent")), Some(70.0));
    assert_eq!(runs.best(code).unwrap().agent, None);
    assert_eq!(runs.best_count(), 1);
    assert!(runs.best("../etc").is_none());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn run_file_names() {
    assert_eq!(code_of(Path::new("C:/x/run-0123456789ABCDEF-17.json")).as_deref(), Some("0123456789abcdef"));
    assert_eq!(code_of(Path::new("run-0123-17.json")), None);
    assert_eq!(code_of(Path::new("best-0123456789abcdef.json")), None);
}
