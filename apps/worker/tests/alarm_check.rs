//! `shipsure-worker alarm-check` logs exactly one line that the worker's
//! error alarm counts (decision 0031): JSON with `"level": "ERROR"`, the
//! field the CloudWatch metric filter `{ $.level = "ERROR" }` reads.

use std::process::Command;

#[test]
fn alarm_check_logs_one_error_line_the_metric_filter_matches() {
    let output = Command::new(env!("CARGO_BIN_EXE_shipsure-worker"))
        .arg("alarm-check")
        .env_remove("OTEL_EXPORTER_OTLP_ENDPOINT")
        .env_remove("RUST_LOG")
        .output()
        .expect("run the worker");
    assert!(output.status.success(), "alarm-check exits 0");

    let stdout = String::from_utf8(output.stdout).expect("utf-8");
    let lines: Vec<serde_json::Value> = stdout
        .lines()
        .map(|l| serde_json::from_str(l).expect("every log line is JSON"))
        .collect();
    let errors: Vec<_> = lines.iter().filter(|l| l["level"] == "ERROR").collect();
    assert_eq!(errors.len(), 1, "exactly one ERROR line: {stdout}");
    assert_eq!(errors[0]["drill"], true);
}
