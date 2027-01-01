//! `arbiter-x-kernel-rift-cli coverage`: which rule keys (`games/riftbound/data/rules/index.yaml`) have scenarios, which are only
//! used by the engine, and which keys are referenced but missing from the index (typos).

use std::collections::BTreeMap;
use std::path::PathBuf;

use arbiter_x_scenario::{Coverage, index_keys, source_keys};

use crate::args::{Args, Done, Stop};

pub(crate) const USAGE: &str = "\
coverage [ROOT]

The rule keys (games/riftbound/data/rules/index.yaml, under ROOT: this folder) that have scenarios,
that only the engine names and that nothing does, and the keys used that the index lacks.";

pub(crate) fn coverage(args: &[String]) -> Done {
	let mut args = Args::new(args);
	let mut root = PathBuf::from(".");
	while args.next().is_some() {
		root = args.place()?;
	}
	let index = std::fs::read_to_string(root.join("games/riftbound/data/rules/index.yaml"))
		.map(|text| index_keys(&text))
		.map_err(|error| format!("cannot read games/riftbound/data/rules/index.yaml: {error}"))?;
	let engine = source_keys(
		&std::fs::read_to_string(root.join("games/riftbound/engine/src/rules.rs"))
			.unwrap_or_default(),
	);
	let mut by_key: BTreeMap<String, Vec<String>> = BTreeMap::new();
	for path in
		arbiter_x_kernel_rift_scenario::discover(&root.join("games/riftbound/tests/scenarios"))
	{
		let Ok(scenario) = arbiter_x_kernel_rift_scenario::load(&path) else {
			continue;
		};
		for key in &scenario.rules {
			by_key
				.entry(key.clone())
				.or_default()
				.push(scenario.id.clone());
		}
	}
	let coverage = Coverage::of(&index, &engine, &by_key);
	print!("{coverage}");
	if coverage.unknown.is_empty() {
		Ok(())
	} else {
		Err(Stop::Said)
	}
}

#[cfg(test)]
mod tests {
	use std::path::Path;

	use super::*;

	/// The index is read line by line here, but it is YAML: it must parse as a whole, each key a
	/// mapping with a `summary` text (and its `official` numbers by rules version, if any).
	#[test]
	fn the_index_is_valid_yaml() {
		let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../..");
		let text =
			std::fs::read_to_string(root.join("games/riftbound/data/rules/index.yaml")).unwrap();
		let index: serde_norway::Value =
			serde_norway::from_str(&text).expect("index.yaml is valid YAML");
		let index = index.as_mapping().expect("index.yaml is a mapping");
		let keys = index_keys(&text);
		assert_eq!(index.len(), keys.len(), "every top-level line is one key");
		for key in &keys {
			let entry = index
				.get(key.as_str())
				.and_then(|entry| entry.as_mapping())
				.unwrap_or_else(|| panic!("{key}: not a mapping"));
			assert!(
				entry
					.get("summary")
					.is_some_and(serde_norway::Value::is_string),
				"{key}: no summary text"
			);
			assert!(
				entry
					.get("official")
					.is_none_or(serde_norway::Value::is_mapping),
				"{key}: official numbers are not a mapping by rules version"
			);
		}
	}

	#[test]
	fn every_rule_key_is_in_the_index() {
		let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../..");
		let index = index_keys(
			&std::fs::read_to_string(root.join("games/riftbound/data/rules/index.yaml")).unwrap(),
		);
		let engine = source_keys(
			&std::fs::read_to_string(root.join("games/riftbound/engine/src/rules.rs")).unwrap(),
		);
		let mut by_key: BTreeMap<String, Vec<String>> = BTreeMap::new();
		for path in
			arbiter_x_kernel_rift_scenario::discover(&root.join("games/riftbound/tests/scenarios"))
		{
			let scenario = arbiter_x_kernel_rift_scenario::load(&path).unwrap();
			for key in scenario.rules {
				by_key.entry(key).or_default().push(scenario.id.clone());
			}
		}
		assert!(!by_key.is_empty());
		let unknown = Coverage::of(&index, &engine, &by_key).unknown;
		assert!(unknown.is_empty(), "{unknown:#?}");
	}
}
