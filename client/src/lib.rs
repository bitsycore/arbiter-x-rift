//! Riftbound in AxTable (`riftbound`): its pages, its table and the session that plays a game
//! on the engine, with the entry the client's shell opens it by ([`ENTRY`]). The program
//! that holds it is written by the build from the games found (`ax.py table`).
//!
//! The rest of the desktop's command line, after the shell's `--game`:
//!
//! ```text
//! AxTable [SEED] [--pack PATH] [--art PATH] [--deck NAME --vs NAME] [--bot easy|tactical]
//!               [--full-art] [--tips] [--test-cards]
//!               [--after N] [--wait SECONDS] [--click X,Y]... [--page hub|play|collection|decks|builder|settings]
//! ```
//!
//! `--art PATH` adds one more art pack. The player's files (settings, decks as text files,
//! games, installed packs) are in the shell's folder (`--decks DIR` names another). With no deck
//! asked for, the hub opens (Play, Decks, Collection, the deck builder). The last line is for a
//! screenshot (the shell's `--shot`): it draws the board (or a front `--page`) offscreen after N
//! decisions (the tactical bot plays your seat).

// The browser build (`wasm32`) shares everything but the host; the desktop's command line,
// files and window are left out of it.
#![cfg_attr(target_arch = "wasm32", allow(dead_code, unused_imports))]
// On a phone or tablet the desktop's command line stays unused.
#![cfg_attr(
	any(target_os = "android", target_os = "ios"),
	allow(dead_code, unused_imports)
)]

mod riftbound;

// The shell's parts and the shared tools, under the names the table calls them by.
pub(crate) use arbiter_x_kit::{text, theme, ui};
pub(crate) use arbiter_x_kit_card as cardkit;
#[cfg(test)]
pub(crate) use arbiter_x_table::shot_draw;
pub(crate) use arbiter_x_table::{
	autosave, client, design, loading, locate, note, platform, shot_png, sound,
};
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use arbiter_x_table::{desktop, logfile};

/// Where the table stands in a window of that many pixels, for the tests: a screen where a
/// density-independent pixel is a pixel.
#[cfg(test)]
pub(crate) fn place(
	width: f32,
	height: f32,
	insets: (f32, f32, f32, f32),
) -> arbiter_x_kit::place::Placement {
	arbiter_x_table::place(width, height, insets, 1.0, &design::TABLE)
}

/// The table's design width, its scale and its corner in such a window.
#[cfg(test)]
pub(crate) fn fit(width: f32, height: f32) -> (f32, f32, f32, f32) {
	let placed = place(width, height, (0.0, 0.0, 0.0, 0.0));
	(placed.design, placed.scale, placed.x, placed.y)
}

use arbiter_x_table::client::Client;
use arbiter_x_table::games::{Entry, Game};
use arbiter_x_table::packs::{Needs, PackSource};

/// Riftbound for a program's list of games (`arbiter_x_table::games!`).
pub const ENTRY: Riftbound = Riftbound;

/// How each host opens Riftbound.
pub struct Riftbound;

static GAME: Game = Game {
	id: "riftbound",
	name: "Riftbound",
	line: "The League of Legends card game. Its cards come from packs.",
};

impl Entry for Riftbound {
	fn game(&self) -> &'static Game {
		&GAME
	}

	fn pack_file(&self) -> Option<&'static str> {
		Some(riftbound::launch::DEFAULT_ZIP)
	}

	fn art_file(&self) -> Option<&'static str> {
		Some(riftbound::art::DEFAULT_ART)
	}

	fn extra_files(&self) -> &'static [&'static str] {
		riftbound::launch::EXTRAS
	}

	fn needs(&self) -> Option<Needs> {
		Some(Needs {
			ruleset: GAME.id,
			kind: arbiter_x_kernel_rift::pack::PackKind::Cards,
		})
	}

	#[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
	fn shipped(&self) -> Vec<std::path::PathBuf> {
		riftbound::launch::with_extras(riftbound::launch::default_pack())
	}

	fn reads(&self, packs: &[PackSource]) -> Result<(), String> {
		arbiter_x_play_rift::packs::check(packs)
	}

	fn kernel(&self) -> arbiter_x_table::about::Library {
		arbiter_x_kernel_rift::version_info()
	}

	fn libraries(&self) -> Vec<arbiter_x_table::about::Library> {
		vec![
			version_info(),
			arbiter_x_kernel_rift::version_info(),
			arbiter_x_kernel_rift_bots::version_info(),
			arbiter_x_play_rift::version_info(),
			arbiter_x_kit_card::version_info(),
			arbiter_x_relay_client::version_info(),
		]
	}

	#[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
	fn desktop_main(&self, args: Vec<String>) -> Result<(), String> {
		riftbound::launch::desktop_main(args)
	}

	#[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
	fn desktop_open(&self, args: Vec<String>) -> Result<Box<dyn Client>, String> {
		let app =
			riftbound::launch::desktop_open(args)?.ok_or("a screenshot was written instead")?;
		Ok(Box::new(app))
	}

	#[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
	fn desktop_gpu(&self, args: &[String]) -> Option<bool> {
		Some(riftbound::launch::desktop_gpu(args))
	}

	#[cfg(not(target_arch = "wasm32"))]
	fn phone_gpu(&self, files: &std::path::Path) -> Option<bool> {
		Some(riftbound::launch::wants_gpu(files))
	}

	#[cfg(not(target_arch = "wasm32"))]
	fn phone_open(
		&self,
		files: &std::path::Path,
		shipped: &mut dyn FnMut() -> Result<std::path::PathBuf, String>,
	) -> Result<Box<dyn Client>, String> {
		let pack = shipped()?.join(riftbound::launch::DEFAULT_ZIP);
		Ok(Box::new(riftbound::launch::phone_load(&pack, files)?))
	}

	#[cfg(target_arch = "wasm32")]
	fn web_open(&self, pack: Vec<u8>, seed: u32) -> Result<Box<dyn Client>, String> {
		Ok(Box::new(riftbound::launch::web_open(pack, seed)?))
	}

	#[cfg(target_arch = "wasm32")]
	fn thinks_apart(&self) -> bool {
		true
	}

	#[cfg(target_arch = "wasm32")]
	fn web_worker(&self, pack: Vec<u8>) -> Result<arbiter_x_table::games::Thinker, String> {
		riftbound::launch::web_worker(pack)
	}
}

#[cfg(all(test, feature = "test-cards"))]
mod tests;

// The tests link no program: they hold this game.
#[cfg(test)]
arbiter_x_table::games!(ENTRY);

/// This library's name and version, for a page or a report that lists what a program is
/// built from.
pub const fn version_info() -> (&'static str, &'static str) {
	(env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"))
}
