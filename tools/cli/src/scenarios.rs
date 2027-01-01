//! `scenarios`: runs the rules tests written as data, and compares what they leave.

use std::path::PathBuf;

use crate::args::{Args, Done, Stop};

pub(crate) const USAGE: &str = "\
scenarios [DIR] [--snapshot]

Runs every scenario of DIR (games/riftbound/tests/scenarios) and compares its outcome with the
snapshot beside it (*.rrs.snap); another outcome is written beside it too (*.rrs.snap.new).
  --snapshot  accept the outcomes: write the snapshots that are missing or differ";

pub(crate) fn scenarios(args: &[String]) -> Done {
	let mut write_snapshots = false;
	let mut root = PathBuf::from("games/riftbound/tests/scenarios");
	let mut args = Args::new(args);
	while let Some(arg) = args.next() {
		match arg {
			"--snapshot" => write_snapshots = true,
			_ => root = args.place()?,
		}
	}
	let (mut passed, mut failed, mut changed) = (0, 0, 0);
	for path in arbiter_x_kernel_rift_scenario::discover(&root) {
		let scenario = match arbiter_x_kernel_rift_scenario::load(&path) {
			Ok(scenario) => scenario,
			Err(error) => {
				println!("LOAD  {error}");
				failed += 1;
				continue;
			}
		};
		let result = arbiter_x_kernel_rift_scenario::run(&scenario);
		if result.passed() {
			passed += 1;
			println!("PASS  {}", result.id);
		} else {
			failed += 1;
			println!("FAIL  {}", result.id);
			for failure in &result.failures {
				println!("        {failure}");
			}
		}
		let snap_path = PathBuf::from(path.to_string_lossy().replace(".rrs.yaml", ".rrs.snap"));
		let new_path = format!("{}.new", snap_path.display());
		match std::fs::read_to_string(&snap_path) {
			Ok(previous) if previous == result.snapshot => {
				let _ = std::fs::remove_file(&new_path);
			}
			// A failed scenario's outcome is never accepted as its snapshot.
			_ if write_snapshots && !result.passed() => {
				println!("        snapshot not written: the scenario failed");
			}
			Ok(_) if write_snapshots => {
				changed += 1;
				println!("SNAP  {} snapshot updated", result.id);
				let _ = std::fs::write(&snap_path, &result.snapshot);
				let _ = std::fs::remove_file(&new_path);
			}
			Ok(_) => {
				changed += 1;
				println!("DIFF  {} outcome changed (see {new_path})", result.id);
				let _ = std::fs::write(&new_path, &result.snapshot);
			}
			Err(_) if write_snapshots => {
				println!("SNAP  {} snapshot written", result.id);
				let _ = std::fs::write(&snap_path, &result.snapshot);
			}
			Err(_) => {
				// A scenario without its snapshot fails: its outcome was never reviewed.
				if result.passed() {
					passed -= 1;
					failed += 1;
				}
				println!(
					"FAIL  {} has no snapshot (run with --snapshot, then read {})",
					result.id,
					snap_path.display()
				);
			}
		}
	}
	println!("\n{passed} passed, {failed} failed, {changed} changed outcome");
	if failed == 0 && (changed == 0 || write_snapshots) {
		Ok(())
	} else {
		Err(Stop::Said)
	}
}
