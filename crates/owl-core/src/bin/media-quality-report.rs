//! Run media QA budget validation on a JSON fixture and emit Markdown.
use owl_core::media_quality::{BenchmarkBudget, SampleMetrics, render_markdown};
use serde::Deserialize;
use std::process::ExitCode;

#[derive(Deserialize)]
struct Fixture {
    budget: BenchmarkBudget,
    samples: Vec<SampleMetrics>,
}
fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() != 1 {
        eprintln!("usage: media-quality-report <fixture.json>");
        return ExitCode::from(2);
    }
    let text = match std::fs::read_to_string(&args[0]) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("could not read fixture: {error}");
            return ExitCode::from(2);
        }
    };
    let fixture: Fixture = match serde_json::from_str(text.trim_start_matches('\u{feff}')) {
        Ok(fixture) => fixture,
        Err(error) => {
            eprintln!("invalid fixture JSON: {error}");
            return ExitCode::from(2);
        }
    };
    let (report, passed) = render_markdown(&fixture.budget, &fixture.samples);
    print!("{report}");
    if passed {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}
