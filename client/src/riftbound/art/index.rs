//! What an art pack of this game lists beside its cards: its tokens and its icons.

use super::*;

/// The packs' id of this game.
pub(super) use arbiter_x_play_rift::deckbuild::RULESET;

/// The manifest and the index of a pack folder.
#[cfg(test)]
pub(super) const MANIFEST: &str = "manifest.json";
#[cfg(test)]
pub(super) const INDEX: &str = "index.json";

/// The entries of an index's `name`, an object.
fn listed<'a>(part: &'a Part, name: &str) -> impl Iterator<Item = (&'a String, &'a Value)> {
	part.extra
		.get(name)
		.and_then(Value::as_object)
		.into_iter()
		.flatten()
}

/// `tokens:`, each token's name (`sand-soldier`) with the card key of its image.
pub(super) fn tokens(part: &Part) -> impl Iterator<Item = (String, String)> {
	listed(part, "tokens").filter_map(|(name, key)| Some((name.clone(), key.as_str()?.to_string())))
}

/// `icons:`, each a name with its `size` and `shapes`.
pub(super) fn icons(part: &Part) -> impl Iterator<Item = (String, Rc<Glyph>)> {
	listed(part, "icons")
		.filter_map(|(name, glyph)| Some((name.clone(), Rc::new(parse_glyph(glyph)?))))
}

/// A test's pack file, written as YAML for the reader's sake, in the form packs hold (JSON).
#[cfg(test)]
pub(crate) fn built(yaml: &str) -> String {
	let value: serde_norway::Value = serde_norway::from_str(yaml).unwrap();
	serde_json::to_string(&value).unwrap()
}
