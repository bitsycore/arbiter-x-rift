//! Starting Riftbound's client: where its packs, art and the player's files are, the desktop's
//! command line, a phone's start, and the helpers that draw or play a game without a window
//! (screenshots, tests).

use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::riftbound::app::{App, Cards, Screen};
use crate::riftbound::deckbuild::Catalog;
use crate::riftbound::front::Page;
use crate::riftbound::session::BotKind;
use crate::riftbound::{art, paint, settings};
use crate::{client, locate, note, platform};
#[cfg(not(target_arch = "wasm32"))]
use crate::{desktop, logfile};
use arbiter_x_kernel_rift::pack::PackKind;
use arbiter_x_play_rift::deckbuild::RULESET;

pub(crate) const DEFAULT_PACKS: &str = "games/riftbound/data/packs";
pub(crate) const DEFAULT_ZIP: &str = "riftbound.axpak";
/// The files of the packs the game opens without, in a phone's app.
pub(crate) const EXTRAS: &[&str] = &[
	"riftbound-meta-decks.axpak",
	"riftbound-bot-knowledges.axpak",
];

/// The packs at `path`: alone when it was asked for, with every other that comes with the program
/// when it is one of those.
pub(crate) fn with_extras(path: PathBuf) -> Vec<PathBuf> {
	let shipped = arbiter_x_table::packs::beside_program();
	if shipped.iter().any(|place| path.starts_with(place)) {
		shipped
	} else {
		vec![path]
	}
}

/// Where art packs are looked for, each place once: the packs' folder (a pack folder, or the
/// folder of a `*.axpak`, with every pack beside it), `riftbound-arts.axpak` here or next to the
/// program, `target/art` in a checkout, and the path asked for.
pub(crate) fn art_places(asked: Option<PathBuf>, pack_path: &Path) -> Vec<PathBuf> {
	let packs = if pack_path.is_file() {
		pack_path
			.parent()
			.filter(|dir| !dir.as_os_str().is_empty())
			.map_or_else(|| PathBuf::from("."), Path::to_path_buf)
	} else {
		pack_path.to_path_buf()
	};
	let mut places: Vec<PathBuf> = Vec::new();
	let candidates = [packs, locate(art::DEFAULT_ART), locate("target/art")]
		.into_iter()
		.chain(arbiter_x_table::packs::beside_program())
		.chain(asked);
	for place in candidates.filter(|place| place.exists()) {
		let canonical = place.canonicalize().unwrap_or(place);
		// A file inside a folder already listed is read with it.
		let covered = places.iter().any(|known| {
			canonical == *known
				|| (canonical.is_file() && canonical.parent() == Some(known.as_path()))
		});
		if !covered {
			places.push(canonical);
		}
	}
	places
}

/// The places with the player's installed packs added last (art packs read there win).
pub(crate) fn with_installed(mut places: Vec<PathBuf>, user_dir: &Path) -> Vec<PathBuf> {
	places.push(arbiter_x_table::packs::user_packs(user_dir));
	places
}

/// The art packs of every place (see `art_places`), added up.
pub(crate) fn load_art(places: &[PathBuf]) -> art::ArtPack {
	let mut art = art::ArtPack::default();
	note(&format!("art places: {places:?}"));
	for place in places.iter().filter(|place| place.exists()) {
		if let Err(error) = art.add_path(place) {
			note(&format!("art pack not loaded: {error}"));
		}
	}
	for part in art.parts() {
		note(&format!(
			"art pack {} {} ({}): {} cards, from {}",
			part.id,
			part.version,
			part.name,
			part.cards(),
			part.from
		));
	}
	art
}

/// Draws the app offscreen and returns PNG bytes (the design width follows the size).
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn render_png(app: &mut App, width: i32, height: i32) -> Vec<u8> {
	render_png_inset(app, width, height, (0.0, 0.0))
}

/// The same, on a screen whose own bars cover `insets` (top, bottom) pixels.
pub(crate) fn render_png_inset(
	app: &mut App,
	width: i32,
	height: i32,
	insets: (f32, f32),
) -> Vec<u8> {
	crate::shot_png(app, width, height, insets)
}

/// Lets the tactical bot answer `count` of the human's decisions (for screenshots and tests).
pub(crate) fn play_for_human(app: &mut App, count: usize) {
	drive_human(app, count, false);
}

/// `play_for_human`, with the board's animations on or off.
pub(crate) fn drive_human(app: &mut App, count: usize, animate: bool) {
	use arbiter_x_kernel::Decider;
	use arbiter_x_kernel_rift_bots::TacticalBot;
	let Some(session) = app.session.as_mut() else {
		return;
	};
	session.bot_delay = Duration::ZERO;
	session.stops = crate::riftbound::session::Stops::Always;
	// One advisor per game, kept between calls: it remembers what it planned (a move it found
	// it could not make stays given up for the turn, else it starts and cancels it forever).
	thread_local! {
		static ADVISOR: std::cell::RefCell<Option<(u64, TacticalBot)>> =
			const { std::cell::RefCell::new(None) };
	}
	let mut advisor = ADVISOR
		.with_borrow_mut(Option::take)
		.filter(|(seed, _)| *seed == session.seed)
		.map_or_else(|| TacticalBot::new(session.pool.clone()), |(_, bot)| bot);
	let mut done = 0;
	for _ in 0..100_000 {
		if done >= count || session.deciding().is_none() {
			break;
		}
		if session.human_turn() {
			let legal = session.legal();
			let index = advisor.decide(&session.view(), &legal).min(legal.len() - 1);
			session.apply(legal[index].clone());
			done += 1;
		} else {
			session.tick(false);
		}
	}
	// Bot turns until the human must decide again.
	for _ in 0..10_000 {
		if session.human_turn() || session.deciding().is_none() || !session.tick(false) {
			break;
		}
	}
	let seed = session.seed;
	ADVISOR.with_borrow_mut(|kept| *kept = Some((seed, advisor)));
	app.animate = animate;
	app.refresh();
}

/// Where the player's files live (settings, decks, games, installed packs): the shell's folder
/// (`arbiter_x_table::user_dir`), else `decks` next to the packs.
#[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
pub(crate) fn user_files(pack_path: &Path) -> PathBuf {
	arbiter_x_table::user_dir().unwrap_or_else(|| {
		note("no user folder: files go beside the packs");
		pack_path
			.parent()
			.map_or_else(|| PathBuf::from("decks"), |dir| dir.join("decks"))
	})
}

/// The player's files of before the system's folder (2026-12-15): `decks` beside the packs,
/// beside the program (the play folder) or beside its macOS app. When one has decks and `user_dir` has none, its files
/// are copied there once (never moved: the old folder stays); returns the folder copied.
#[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
pub(crate) fn adopt_old_files(user_dir: &Path, pack_path: &Path) -> Option<PathBuf> {
	let has_decks = |dir: &Path| {
		std::fs::read_dir(dir).is_ok_and(|entries| {
			entries
				.flatten()
				.any(|entry| entry.path().extension().is_some_and(|ext| ext == "txt"))
		})
	};
	if has_decks(user_dir) {
		return None;
	}
	let beside_packs = pack_path
		.parent()
		.map(|dir| {
			if dir.as_os_str().is_empty() {
				Path::new(".")
			} else {
				dir
			}
		})
		.map(|dir| dir.join("decks"));
	let program = std::env::current_exe()
		.ok()
		.and_then(|exe| exe.parent().map(Path::to_path_buf));
	let beside_program = program.as_ref().map(|dir| dir.join("decks"));
	// A macOS app's program is in `AxTable.app/Contents/MacOS`: the folder holding the app.
	let beside_app = program
		.as_ref()
		.filter(|dir| dir.ends_with("Contents/MacOS"))
		.and_then(|dir| dir.ancestors().nth(3))
		.map(|dir| dir.join("decks"));
	let own = user_dir.canonicalize().ok();
	let old = [beside_packs, beside_program, beside_app]
		.into_iter()
		.flatten()
		.filter(|dir| dir.canonicalize().ok().is_some_and(|dir| Some(dir) != own))
		.find(|dir| has_decks(dir))?;
	match copy_missing(&old, user_dir) {
		Ok(count) => {
			note(&format!(
				"copied {count} files of the old player folder {} to {}",
				old.display(),
				user_dir.display()
			));
			Some(old)
		}
		Err(error) => {
			note(&format!(
				"the old player folder {} was not copied: {error}",
				old.display()
			));
			None
		}
	}
}

/// Copies every file of `from` into `to` (folders too), leaving files already there; returns
/// how many were copied.
#[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
pub(crate) fn copy_missing(from: &Path, to: &Path) -> std::io::Result<usize> {
	std::fs::create_dir_all(to)?;
	let mut count = 0;
	for entry in std::fs::read_dir(from)?.flatten() {
		let (source, target) = (entry.path(), to.join(entry.file_name()));
		if entry.file_type()?.is_dir() {
			count += copy_missing(&source, &target)?;
		} else if !target.exists() {
			std::fs::copy(&source, &target)?;
			count += 1;
		}
	}
	Ok(count)
}

pub(crate) fn load_cards(
	pack_path: &Path,
	user_dir: PathBuf,
	test_cards: bool,
) -> Result<Cards, String> {
	#[cfg(feature = "test-cards")]
	if test_cards || !pack_path.exists() {
		return Ok(Cards::Test);
	}
	let _ = test_cards;
	// Every pack is used at first; the saved settings turn some off (`App::apply_settings`).
	let catalog = Catalog::read(&with_extras(pack_path.to_path_buf()), user_dir, &[])?;
	if let Some(trouble) = &catalog.trouble {
		crate::note(trouble);
	}
	Ok(Cards::Pack(Box::new(catalog)))
}

/// A playable deck by name (exact first, then a name or label containing it), or the first one
/// of the legend with that id (`ogn-251-298`).
#[cfg_attr(not(feature = "test-cards"), allow(irrefutable_let_patterns))]
pub(crate) fn find_deck(app: &App, spec: &str) -> Result<usize, String> {
	let Cards::Pack(catalog) = &app.cards else {
		return Err("decks need a pack".into());
	};
	let wanted = spec.to_lowercase();
	let decks = &catalog.decks;
	decks
		.iter()
		.position(|deck| deck.playable() && deck.name.to_lowercase() == wanted)
		.or_else(|| {
			let legend = catalog.library.card(&wanted)?;
			decks
				.iter()
				.position(|deck| deck.playable() && deck.legend() == Some(legend))
		})
		.or_else(|| {
			decks.iter().position(|deck| {
				deck.playable()
					&& (deck.name.to_lowercase().contains(&wanted)
						|| deck.label.to_lowercase().contains(&wanted))
			})
		})
		.ok_or_else(|| format!("no playable deck matches `{spec}`"))
}

pub(crate) fn page_named(name: &str) -> Result<Page, String> {
	Ok(match name {
		"hub" => Page::Hub,
		"play" => Page::Play,
		"collection" => Page::Collection,
		"decks" => Page::Decks,
		"builder" => Page::Builder,
		"settings" => Page::Settings,
		"history" => Page::History,
		"statistics" => Page::Statistics,
		"about" => Page::About,
		"report" => Page::Report,
		other => return Err(format!("unknown page `{other}`")),
	})
}

/// Reads the packs at `pack` (art packs beside it) and makes the app of a phone or tablet,
/// its player's files in `files`.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn phone_load(pack: &Path, files: &Path) -> Result<App, String> {
	let places = with_installed(art_places(None, pack), &files.join("decks"));
	let cards = load_cards(pack, files.join("decks"), false)?;
	let mut app = App::new(cards, platform::entropy() % 10_000);
	let art = load_art(&places);
	app.art_places = places;
	if !art.is_empty() {
		app.set_art(art);
	}
	// Edge to edge (`desktop::run_window`): never fullscreen here.
	app.front.settings.fullscreen = false;
	app.apply_settings();
	let settings = &app.front.settings;
	note(&format!(
		"settings: card style {:?}, art off {:?}, gpu {}",
		settings.card_style, settings.art_off, settings.gpu
	));
	Ok(app)
}

/// Riftbound from the desktop's command line, in a window (or as a screenshot).
#[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
pub(crate) fn desktop_main(args: Vec<String>) -> Result<(), String> {
	let Some(app) = desktop_open(args)? else {
		return Ok(());
	};
	let gpu = app.front.settings.gpu;
	desktop::run_window(gpu, move || Ok(Box::new(app) as Box<dyn client::Client>))
}

/// Whether the desktop's window draws on the GPU: the saved settings, found as
/// `desktop_open` finds them.
#[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
pub(crate) fn desktop_gpu(args: &[String]) -> bool {
	let after = |name: &str| {
		let at = args.iter().position(|arg| arg == name)?;
		args.get(at + 1).map(PathBuf::from)
	};
	let pack_path = after("--pack").unwrap_or_else(default_pack);
	settings::Settings::load(&user_files(&pack_path)).gpu
}

/// The packs beside the program: the folder of pack folders, else the zip.
#[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
pub(crate) fn default_pack() -> PathBuf {
	let data = locate(DEFAULT_PACKS);
	if data.exists() {
		return data;
	}
	let shipped = arbiter_x_table::packs::beside_program();
	arbiter_x_table::packs::find(&shipped, None, RULESET, PackKind::Cards).unwrap_or(data)
}

/// The app the command line asks for; none when it asked for a screenshot, written here.
#[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
pub(crate) fn desktop_open(mut args: Vec<String>) -> Result<Option<App>, String> {
	let shot = arbiter_x_table::shot::take(&mut args)?;
	let mut seed = std::time::SystemTime::now()
		.duration_since(std::time::UNIX_EPOCH)
		.map(|elapsed| elapsed.as_secs() % 10_000)
		.unwrap_or(1);
	let mut pack_path = default_pack();
	let (mut deck, mut opponent) = (None::<String>, None::<String>);
	let mut after = 0usize;
	let mut wait = 0.0f32;
	// Clicks (design units) made before the shot, after `--wait`.
	let mut clicks: Vec<(f32, f32)> = Vec::new();
	// Where the pointer rests for the shot (design units): what it hovers, with its tooltip.
	let mut rests: Option<(f32, f32)> = None;
	let mut bot = BotKind::Skilled;
	let mut test_cards = false;
	let (mut art_path, mut full_art, mut tips) = (None::<PathBuf>, false, false);
	let mut page = None::<Page>;
	let (mut builder_deck, mut view) = (false, String::new());
	let mut rest = args.iter();
	while let Some(arg) = rest.next() {
		match arg.as_str() {
			"--pack" => pack_path = rest.next().map(PathBuf::from).ok_or("--pack PATH")?,
			"--deck" => deck = rest.next().cloned(),
			"--vs" => opponent = rest.next().cloned(),
			"--click" => {
				let value = rest.next().ok_or("--click X,Y")?;
				let (x, y) = value.split_once(',').ok_or("--click X,Y")?;
				clicks.push((
					x.parse::<f32>().map_err(|_| "--click X,Y")?,
					y.parse::<f32>().map_err(|_| "--click X,Y")?,
				));
			}
			"--rest" => {
				let value = rest.next().ok_or("--rest X,Y")?;
				let (x, y) = value.split_once(',').ok_or("--rest X,Y")?;
				rests = Some((
					x.parse::<f32>().map_err(|_| "--rest X,Y")?,
					y.parse::<f32>().map_err(|_| "--rest X,Y")?,
				));
			}
			"--wait" => {
				wait = rest
					.next()
					.and_then(|value| value.parse::<f32>().ok())
					.ok_or("--wait SECONDS")?
			}
			"--after" => {
				after = rest
					.next()
					.and_then(|value| value.parse().ok())
					.ok_or("--after N")?
			}
			"--bot" => {
				let name = rest.next().map(String::as_str).unwrap_or_default();
				bot = BotKind::LEVELS
					.into_iter()
					.chain([BotKind::Tactical])
					.find(|kind| kind.title().eq_ignore_ascii_case(name))
					.ok_or("--bot novice|casual|skilled|expert|tactical")?;
			}
			"--test-cards" => test_cards = true,
			"--art" => art_path = Some(rest.next().map(PathBuf::from).ok_or("--art PATH")?),
			"--full-art" => full_art = true,
			"--tips" => tips = true,
			"--page" => {
				let name = rest.next().ok_or("--page NAME")?;
				// The builder's deck view (a phone shows the deck or the cards).
				builder_deck = name == "builder-deck";
				// A page's views: `play-opponent` and `play-yours` (the deck pickers),
				// `play-decks` (both decks chosen), `play-online`.
				page = Some(page_named(name.split('-').next().unwrap_or(name))?);
				view = name.clone();
			}
			other => {
				seed = other
					.parse()
					.map_err(|_| format!("unknown argument `{other}`"))?
			}
		}
	}
	let user_dir = user_files(&pack_path);
	// The shell opened the log beside the settings, unless the system gave no folder.
	if shot.is_none() && !logfile::is_open() {
		logfile::open(&user_dir);
	}
	// Decks kept beside the program by older builds come along once.
	let adopted = (!arbiter_x_table::user_dir_asked() && shot.is_none())
		.then(|| adopt_old_files(&user_dir, &pack_path))
		.flatten();
	let places = with_installed(art_places(art_path, &pack_path), &user_dir);
	let cards = load_cards(&pack_path, user_dir, test_cards)?;
	let mut app = App::new(cards, seed);
	let art = load_art(&places);
	app.art_places = places;
	if !art.is_empty() {
		note(&format!("art: {} cards", art.len()));
		app.set_art(art);
	}
	// Command line options win over the saved settings for this run (not saved).
	if full_art {
		app.front.settings.card_style = paint::CardStyle::FullArt;
	}
	if tips {
		app.front.settings.tips = true;
	}
	app.apply_settings();
	if adopted.is_some() {
		app.front.say("Your decks were copied from the old folder");
	}
	// Who goes first is rolled for in play; a screenshot starts at once.
	app.dice_roll = shot.is_none();
	if matches!(app.screen, Screen::Game) {
		app.start(None, bot)?;
	} else if let Some(deck) = &deck {
		let yours = find_deck(&app, deck)?;
		let theirs = match &opponent {
			Some(name) => find_deck(&app, name)?,
			None => {
				let decks = playable_decks(&app);
				decks[(seed as usize * 7919) % decks.len().max(1)]
			}
		};
		app.start(Some((yours, theirs)), bot)?;
	}
	if let Some(shot) = shot {
		app.front.still = true;
		match page {
			Some(page) => {
				if page == Page::Builder {
					app.front.new_draft();
					app.front.builder_deck = builder_deck;
				}
				app.front.go(page);
				app.front.picking_theirs = view == "play-opponent";
				app.front.picking_yours = view == "play-yours";
				if view == "play-custom" {
					app.front.bot = BotKind::Custom(app.front.settings.custom);
				}
				if matches!(view.as_str(), "play-decks" | "play-online" | "play-custom") {
					let decks = playable_decks(&app);
					app.front.yours = decks.get(4).or(decks.first()).copied();
					app.front.theirs = decks.get(9).or(decks.first()).copied();
				}
				if view == "play-online" {
					app.front.lan = true;
					app.front.desk.net = crate::riftbound::lan::Net::Online;
				}
			}
			None if app.session.is_none() => {
				let decks = playable_decks(&app);
				let theirs = decks.get(1).or(decks.first()).copied().unwrap_or(0);
				app.start(Some((decks.first().copied().unwrap_or(0), theirs)), bot)?;
			}
			None => {}
		}
		play_for_human(&mut app, after);
		// Draw once so the hit areas exist, then again with the pointer's state; `--wait`
		// lets the app run (its animations, the bot) that long first.
		shot.png(&mut app);
		// The pictures decoded off the frame (a menu's wall) are waited for, a while.
		let patience = std::time::Instant::now() + std::time::Duration::from_secs(8);
		while app
			.painter
			.art
			.as_ref()
			.is_some_and(|art| art.pictures.waiting())
			&& std::time::Instant::now() < patience
		{
			app.tick();
			std::thread::sleep(std::time::Duration::from_millis(10));
		}
		let until = std::time::Instant::now() + std::time::Duration::from_secs_f32(wait);
		while std::time::Instant::now() < until {
			app.tick();
			shot.png(&mut app);
			std::thread::sleep(std::time::Duration::from_millis(30));
		}
		for (x, y) in clicks {
			app.pressed(x, y);
			app.released(x, y);
			app.tick();
			shot.png(&mut app);
		}
		if let Some((x, y)) = rests {
			app.pointer_moved(x, y);
			std::thread::sleep(crate::ui::TIP_REST + std::time::Duration::from_millis(100));
			app.tick();
		}
		shot.write(&mut app)?;
		return Ok(None);
	}
	Ok(Some(app))
}

/// The decks that can be played, by catalog index.
pub(crate) fn playable_decks(app: &App) -> Vec<usize> {
	match &app.cards {
		Cards::Pack(catalog) => (0..catalog.decks.len())
			.filter(|index| catalog.decks[*index].playable())
			.collect(),
		#[cfg(feature = "test-cards")]
		Cards::Test => Vec::new(),
	}
}

/// Whether a phone draws on the GPU: the saved settings, read before the window is made.
pub(crate) fn wants_gpu(files: &Path) -> bool {
	settings::Settings::load(&files.join("decks")).gpu
}

/// The browser's worker: the bots, with the cards of the packs read from `pack` (the page's
/// own). A player who turned a pack off plays with other cards: the worker's games then end
/// elsewhere than the page's, it says so, and the bot thinks on the page.
#[cfg(target_arch = "wasm32")]
pub(crate) fn web_worker(pack: Vec<u8>) -> Result<Box<dyn FnMut(&str) -> String>, String> {
	let shelf = arbiter_x_play_rift::packs::read_bytes(DEFAULT_ZIP, pack)?;
	let pool = shelf.assemble(|_| true)?.pool;
	let mut brain = arbiter_x_play_rift::thinker::brain(pool);
	Ok(Box::new(move |question| brain.think(question)))
}

/// The browser: the hub with the packs read from `pack` (`riftbound.axpak`, a zip handed over
/// by the page); art packs in it are used too.
#[cfg(target_arch = "wasm32")]
pub(crate) fn web_open(pack: Vec<u8>, seed: u32) -> Result<App, String> {
	let mut art = art::ArtPack::default();
	art.add_bytes(DEFAULT_ZIP, pack.clone())?;
	let shelf = arbiter_x_play_rift::packs::read_bytes(DEFAULT_ZIP, pack)?;
	let catalog = Catalog::from_shelf(shelf, PathBuf::from("decks"), &[])?;
	let mut app = App::new(Cards::Pack(Box::new(catalog)), u64::from(seed));
	app.dice_roll = true;
	if !art.is_empty() {
		app.set_art(art);
	}
	Ok(app)
}
