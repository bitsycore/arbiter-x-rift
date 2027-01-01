//! Runs the whole scenario corpus (`/scenarios`) as part of `cargo test`.

use std::path::Path;

#[test]
fn scenario_corpus_passes() {
	let root =
		Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../../games/riftbound/tests/scenarios");
	let files = arbiter_x_kernel_rift_scenario::discover(&root);
	assert!(
		!files.is_empty(),
		"no scenarios found under {}",
		root.display()
	);
	let mut failed = Vec::new();
	for file in &files {
		let scenario =
			arbiter_x_kernel_rift_scenario::load(file).unwrap_or_else(|error| panic!("{error}"));
		let result = arbiter_x_kernel_rift_scenario::run(&scenario);
		let expected_failure = scenario.status == arbiter_x_kernel_rift_scenario::Status::KnownBug;
		if result.passed() == expected_failure {
			failed.push(format!("{}: {:?}", result.id, result.failures));
		}
	}
	assert!(
		failed.is_empty(),
		"scenario failures:\n{}",
		failed.join("\n")
	);
}
