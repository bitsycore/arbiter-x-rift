//! Deck packs: one list a file, a folder a legend, a level each.

use super::*;

/// One deck list in a deck pack.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackDeck {
	/// Short file-like name (`mira-tide-caller--champion`), unique in its pack.
	pub name: String,
	/// 1: an official fixed product; 2: a budget list that plays; 3: placed in a large event;
	/// 4: won or reached the top 8 of one.
	pub level: u8,
	/// The list in deck text (see `library::parse_deck`), comments included.
	pub text: String,
	/// The deck pack it came from (set on loading).
	#[serde(skip)]
	pub pack: String,
}

impl PackDeck {
	/// Words for a level.
	pub fn level_name(level: u8) -> &'static str {
		match level {
			1 => "official",
			2 => "intermediate",
			3 => "confirmed",
			4 => "champion",
			_ => "other",
		}
	}
}

/// A deck list's level: its `# level: N` line, else its file name (`beginner` or `official` 1,
/// `intermediate` 2, `confirmed` 3, `champion` 4; `mira--champion` also works).
pub fn deck_level(stem: &str, text: &str) -> Option<u8> {
	let header = text.lines().find_map(|line| {
		let line = line.trim().strip_prefix('#')?.trim();
		let (key, value) = line.split_once(':')?;
		key.trim()
			.eq_ignore_ascii_case("level")
			.then(|| value.trim().parse().ok())
			.flatten()
	});
	let tier = stem.rsplit_once("--").map_or(stem, |(_, tier)| tier);
	header.or(match tier {
		"beginner" | "official" => Some(1),
		"intermediate" => Some(2),
		"confirmed" => Some(3),
		"champion" => Some(4),
		_ => None,
	})
}

/// Writes a deck pack folder: one file per list, a folder per legend
/// (`decks/mira-tide-caller/champion.txt` for `mira-tide-caller--champion`).
#[cfg(feature = "yaml")]
pub fn write_decks(dir: &Path, manifest: Manifest, decks: Vec<PackDeck>) -> Result<(), String> {
	if manifest.kind != PackKind::Decks {
		return Err(format!("pack `{}` is not a deck pack", manifest.id));
	}
	let mut files = Files::new();
	files.insert(MANIFEST_FILE.into(), manifest_text(&manifest)?);
	for deck in decks {
		let (legend, stem) = deck
			.name
			.split_once("--")
			.unwrap_or((deck.name.as_str(), PackDeck::level_name(deck.level)));
		files.insert(format!("decks/{legend}/{stem}.txt"), deck.text.clone());
	}
	write_folder(dir, &files)
}
