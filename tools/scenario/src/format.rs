//! The scenario file's model: what a `*.rrs.yaml` holds, and how it is found and read.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use arbiter_x_kernel::{CardId, PlayerId, Policy};
use arbiter_x_kernel_rift::Mode;
use arbiter_x_scenario::Expect;
use serde::Deserialize;

/// Lifecycle of a scenario's ruling.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Status {
	#[default]
	Confirmed,
	Disputed,
	PendingRuling,
	KnownBug,
}

/// A scenario file.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scenario {
	pub id: String,
	pub title: String,
	#[serde(default)]
	pub status: Status,
	#[serde(default)]
	pub rules: Vec<String>,
	#[serde(default)]
	pub sources: Vec<serde_norway::Value>,
	#[serde(default)]
	pub tags: Vec<String>,
	pub ruleset: String,
	#[serde(default = "default_mode")]
	pub mode: Mode,
	#[serde(default)]
	pub seed: u64,
	/// Table policy: `solo` (default: switches and undos are immediate), `casual` (consent),
	/// `competitive` (no tabletop, no undo).
	#[serde(default = "default_policy")]
	pub policy: String,
	#[serde(default)]
	pub setup: SetupSpec,
	#[serde(default)]
	pub script: Vec<BTreeMap<String, serde_norway::Value>>,
	#[serde(default)]
	pub expect: Expect,
}

fn default_policy() -> String {
	"solo".to_string()
}

pub(crate) fn policy_from(name: &str) -> Option<Policy> {
	match name {
		"solo" => Some(Policy::solo()),
		"casual" => Some(Policy::casual()),
		"competitive" => Some(Policy::competitive()),
		_ => None,
	}
}

fn default_mode() -> Mode {
	Mode::Duel
}

/// v0 setup: synthetic decks with counts, plus test overrides.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetupSpec {
	pub first_player: Option<PlayerId>,
	#[serde(default)]
	pub skip_mulligan: bool,
	/// The players asked even a question with one answer, as a person at a table is.
	#[serde(default)]
	pub ask_single: Vec<PlayerId>,
	#[serde(default)]
	pub players: BTreeMap<PlayerId, PlayerSpec>,
	/// Battlefield index → controller.
	#[serde(default)]
	pub battlefield_controllers: BTreeMap<u8, PlayerId>,
	/// Battlefield index → player → units there (ready) at game start.
	#[serde(default)]
	pub battlefield_units: BTreeMap<u8, BTreeMap<PlayerId, Vec<CardId>>>,
	/// Check deck construction rules (off by default: scenario decks are synthetic).
	#[serde(default)]
	pub validate_decks: bool,
	/// The setup must fail with an error containing this text (deck construction scenarios).
	#[serde(default)]
	pub expect_setup_error: Option<String>,
}

/// v0 per-player setup.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlayerSpec {
	/// Number of filler cards in the Main Deck (default 39 + champion).
	#[serde(default = "default_deck")]
	pub deck: usize,
	#[serde(default = "default_runes")]
	pub rune_deck: usize,
	#[serde(default)]
	pub points: u32,
	/// Starting XP.
	#[serde(default)]
	pub xp: u32,
	/// Opening hand replaced by these cards.
	pub hand: Option<Vec<CardId>>,
	/// Extra permanents in base at game start (units ready).
	#[serde(default)]
	pub base: Vec<CardId>,
	/// Extra ready runes channeled before the first turn.
	#[serde(default)]
	pub runes: u32,
	/// Cards on top of the Main Deck after the opening hand (first = top).
	#[serde(default)]
	pub deck_top: Vec<CardId>,
	/// Cards in the trash at game start (first = bottom).
	#[serde(default)]
	pub trash: Vec<CardId>,
	/// The battlefield this player brings (default: one of the plain test battlefields).
	#[serde(default)]
	pub battlefield: Option<CardId>,
	/// The player's legend (default `test:legend`, no abilities).
	#[serde(default)]
	pub legend: Option<CardId>,
	/// The legends chosen besides it (rules: deck.extra-legends).
	#[serde(default)]
	pub extra_legends: Vec<CardId>,
	/// An explicit Main Deck (card → copies, champion excluded) instead of `deck` fillers.
	#[serde(default)]
	pub main_deck: std::collections::BTreeMap<CardId, usize>,
}

impl Default for PlayerSpec {
	fn default() -> Self {
		PlayerSpec {
			extra_legends: Vec::new(),
			deck: default_deck(),
			rune_deck: default_runes(),
			points: 0,
			xp: 0,
			hand: None,
			base: Vec::new(),
			runes: 0,
			deck_top: Vec::new(),
			trash: Vec::new(),
			battlefield: None,
			legend: None,
			main_deck: Default::default(),
		}
	}
}

fn default_deck() -> usize {
	39
}

fn default_runes() -> usize {
	12
}

/// Loading errors.
#[derive(Debug, thiserror::Error)]
pub enum LoadError {
	#[error("{path}: {source}")]
	Io {
		path: PathBuf,
		source: std::io::Error,
	},
	#[error("{path}: {source}")]
	Yaml {
		path: PathBuf,
		source: serde_norway::Error,
	},
}

/// Parses a scenario file.
pub fn load(path: &Path) -> Result<Scenario, LoadError> {
	let text = std::fs::read_to_string(path).map_err(|source| LoadError::Io {
		path: path.to_path_buf(),
		source,
	})?;
	serde_norway::from_str(&text).map_err(|source| LoadError::Yaml {
		path: path.to_path_buf(),
		source,
	})
}

/// Finds every `*.rrs.yaml` under `root`, sorted.
pub fn discover(root: &Path) -> Vec<PathBuf> {
	arbiter_x_scenario::find(root, ".rrs.yaml")
}
