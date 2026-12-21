//! EXP-06 deterministic media QA metric validation against a budget.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BenchmarkBudget {
    pub max_av_drift_ms: u64,
    pub max_dropped_frame_ratio_ppm: u32,
    pub max_export_ms_1080p30: u64,
    pub max_export_ms_4k30: u64,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SampleMetrics {
    pub label: String,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub expected_frames: u64,
    pub received_frames: u64,
    pub av_drift_ms: u64,
    pub export_ms: u64,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QaResult {
    pub label: String,
    pub passed: bool,
    pub dropped_frame_ratio_ppm: u32,
    pub failures: Vec<String>,
}
pub fn evaluate_sample(sample: &SampleMetrics, budget: &BenchmarkBudget) -> QaResult {
    let mut failures = Vec::new();
    let missing = sample
        .expected_frames
        .saturating_sub(sample.received_frames);
    let dropped_ppm = if sample.expected_frames == 0 {
        if missing == 0 { 0 } else { 1_000_000 }
    } else {
        ((missing as u128 * 1_000_000) / sample.expected_frames as u128).min(1_000_000) as u32
    };
    if dropped_ppm > budget.max_dropped_frame_ratio_ppm {
        failures.push(format!(
            "dropped frames {dropped_ppm}ppm > {}ppm",
            budget.max_dropped_frame_ratio_ppm
        ));
    }
    if sample.av_drift_ms > budget.max_av_drift_ms {
        failures.push(format!(
            "A/V drift {}ms > {}ms",
            sample.av_drift_ms, budget.max_av_drift_ms
        ));
    }
    let base_budget_ms = if sample.width >= 3840 && sample.height >= 2160 {
        budget.max_export_ms_4k30
    } else {
        budget.max_export_ms_1080p30
    };
    if sample.fps == 0 || sample.fps > 120 {
        failures.push("fps must be between 1 and 120".into());
    }
    let budget_ms = if sample.fps > 30 {
        base_budget_ms
            .saturating_mul(u64::from(sample.fps))
            .div_ceil(30)
    } else {
        base_budget_ms
    };
    if sample.export_ms > budget_ms {
        failures.push(format!("export {}ms > {}ms", sample.export_ms, budget_ms));
    }
    if sample.received_frames > sample.expected_frames {
        failures.push("received more frames than expected".into());
    }
    QaResult {
        label: sample.label.clone(),
        passed: failures.is_empty(),
        dropped_frame_ratio_ppm: dropped_ppm,
        failures,
    }
}
pub fn evaluate_suite(samples: &[SampleMetrics], budget: &BenchmarkBudget) -> Vec<QaResult> {
    samples.iter().map(|s| evaluate_sample(s, budget)).collect()
}
/// Render a Markdown benchmark report and whether every sample met budget.
pub fn render_markdown(budget: &BenchmarkBudget, samples: &[SampleMetrics]) -> (String, bool) {
    let results = evaluate_suite(samples, budget);
    let passed = !results.is_empty() && results.iter().all(|result| result.passed);
    let mut report = String::from("# Owl media QA benchmark report\n\n");
    report.push_str("| Sample | Result | Dropped ppm | Failures |\n|---|---|---:|---|\n");
    for result in &results {
        let failures = if result.failures.is_empty() {
            "—".to_string()
        } else {
            result.failures.join("; ").replace('|', "\\|")
        };
        report.push_str(&format!(
            "| {} | {} | {} | {} |\n",
            result.label.replace('|', "\\|"),
            if result.passed { "PASS" } else { "FAIL" },
            result.dropped_frame_ratio_ppm,
            failures
        ));
    }
    report.push_str(&format!(
        "\nBudgets: A/V drift ≤ {} ms; dropped frames ≤ {} ppm; 1080p30 export ≤ {} ms; 4K30 export ≤ {} ms.\n\n",
        budget.max_av_drift_ms,
        budget.max_dropped_frame_ratio_ppm,
        budget.max_export_ms_1080p30,
        budget.max_export_ms_4k30
    ));
    if samples.is_empty() {
        report.push_str(
            "No samples supplied: result FAIL (an empty suite cannot prove the budget).\n",
        );
    }
    report.push_str("\nThis report is deterministic from the supplied metrics; attach encoder logs and golden frames for release-candidate review.\n");
    (report, passed)
}
#[cfg(test)]
mod tests {
    use super::*;
    fn budget() -> BenchmarkBudget {
        BenchmarkBudget {
            max_av_drift_ms: 40,
            max_dropped_frame_ratio_ppm: 500,
            max_export_ms_1080p30: 10_000,
            max_export_ms_4k30: 30_000,
        }
    }
    fn sample() -> SampleMetrics {
        SampleMetrics {
            label: "1080p30".into(),
            width: 1920,
            height: 1080,
            fps: 30,
            expected_frames: 1000,
            received_frames: 1000,
            av_drift_ms: 12,
            export_ms: 5000,
        }
    }
    #[test]
    fn boundaries_pass_and_violations_are_explained_with_metrics() {
        let b = budget();
        let s = sample();
        assert!(evaluate_sample(&s, &b).passed);
        let boundary = SampleMetrics {
            expected_frames: 2000,
            received_frames: 1999,
            av_drift_ms: 40,
            export_ms: 10_000,
            ..s.clone()
        };
        assert!(evaluate_sample(&boundary, &b).passed);
        let bad = evaluate_sample(
            &SampleMetrics {
                received_frames: 990,
                av_drift_ms: 41,
                export_ms: 10_001,
                ..s.clone()
            },
            &b,
        );
        assert!(!bad.passed);
        assert_eq!(bad.dropped_frame_ratio_ppm, 10_000);
        assert_eq!(bad.failures.len(), 3);
        assert!(bad.failures[0].contains("10000ppm"));
        let sixty = SampleMetrics {
            fps: 60,
            export_ms: 15_000,
            ..s.clone()
        };
        assert!(evaluate_sample(&sixty, &b).passed);
        assert!(
            !evaluate_sample(
                &SampleMetrics {
                    export_ms: 15_000,
                    ..s
                },
                &b
            )
            .passed
        );
        assert!(!evaluate_sample(&SampleMetrics { fps: 0, ..sixty }, &b).passed);
    }
    #[test]
    fn four_k_uses_its_own_budget_and_suite_preserves_order() {
        let s4 = SampleMetrics {
            label: "4K".into(),
            width: 3840,
            height: 2160,
            export_ms: 20_000,
            ..sample()
        };
        assert!(evaluate_sample(&s4, &budget()).passed);
        let suite = evaluate_suite(&[s4, sample()], &budget());
        assert_eq!(
            suite.iter().map(|r| r.label.as_str()).collect::<Vec<_>>(),
            vec!["4K", "1080p30"]
        );
    }
    #[test]
    fn zero_expected_or_overreceived_is_rejected() {
        let b = budget();
        let zero = SampleMetrics {
            expected_frames: 0,
            received_frames: 1,
            ..sample()
        };
        assert!(!evaluate_sample(&zero, &b).passed);
        assert!(
            evaluate_sample(
                &SampleMetrics {
                    received_frames: 1001,
                    ..sample()
                },
                &b
            )
            .failures
            .iter()
            .any(|f| f.contains("more frames"))
        );
    }
    #[test]
    fn markdown_report_lists_failures_escapes_pipes_and_fails_empty_suite() {
        let b = budget();
        let (report, passed) = render_markdown(&b, &[sample()]);
        assert!(passed);
        assert!(report.contains("| 1080p30 | PASS | 0 |"));
        let (report, passed) = render_markdown(
            &b,
            &[SampleMetrics {
                label: "bad|clip".into(),
                av_drift_ms: 99,
                ..sample()
            }],
        );
        assert!(!passed);
        assert!(report.contains("bad\\|clip"));
        assert!(report.contains("FAIL"));
        assert!(report.contains("A/V drift"));
        let (empty, passed) = render_markdown(&b, &[]);
        assert!(!passed);
        assert!(empty.contains("No samples supplied"));
    }
}
