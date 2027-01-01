//! The settings page: its tabs, the packs and the player's files, the keys.

use std::borrow::Cow;

use super::*;
use arbiter_x_kit::layout::{Anchor, Area, Cut, FILL};
use arbiter_x_kit::text::grouped;
use arbiter_x_kit::theme::look;
use arbiter_x_kit::widgets::{Pick, Setting, Ui};
use arbiter_x_kit::{cols, rows};

impl Front {
	/// The Settings page: one row per preference, its choices as chips.
	pub(super) fn draw_settings(&self, canvas: &Canvas, painter: &Painter, catalog: &Catalog) {
		let ui = self.ui(canvas, painter);
		use crate::riftbound::session::Stops;
		use crate::riftbound::settings::{Alerts, BotSpeed, Change, REACT_TIMES, UiSize};
		let bar = ui.top_bar(self.screen(), "Settings", Hit::Back);
		let compact = self.upright();
		let width = 900.0_f32.min(self.width - if compact { 20.0 } else { 80.0 });
		let panel = Rect::from_ltrb(0.0, 96.0, self.width, self.height() - 54.0).place(
			(width, self.height() - 150.0),
			Anchor::Middle,
			Anchor::Start,
		);
		ui::panel(canvas, panel, false);
		// The tabs: in the top bar, or at the panel's top in a narrow window, which leaves
		// room for Reset beside them.
		let head = panel.pad_xy(18.0, 12.0).top_strip(40.0);
		let [tabs, reset_small] = cols!(head, 24.0; FILL, 92.0);
		let (tabs, tab_w) = if compact {
			(tabs, (tabs.width() / 3.0).min(104.0))
		} else {
			(bar.with_offset((164.0, 2.0)), 104.0)
		};
		ui.tabs(
			tabs.left_strip(tab_w * 3.0),
			tab_w,
			[
				(SettingsTab::General, "Game"),
				(SettingsTab::Display, "Display"),
				(SettingsTab::Packs, "Packs"),
			]
			.map(|(tab, label)| (label, self.settings_tab == tab, Hit::SettingsTab(tab))),
		);
		let panel = if compact {
			Rect::from_ltrb(panel.left, panel.top + 44.0, panel.right, panel.bottom)
		} else {
			panel
		};
		if self.settings_tab == SettingsTab::Packs {
			// A tablet's panel has the room of a wide window's rows.
			let stacked = compact && panel.width() < 700.0;
			return self.draw_packs(canvas, painter, catalog, panel, stacked);
		}
		// A choice with whether it is the one in use and what a click on it does.
		let choice = |label: &str, change: Change| -> (Cow<'static, str>, bool, Hit) {
			let used = self.settings.is(&change);
			(label.to_string().into(), used, Hit::Setting(change))
		};
		let on_off = |title, help, change: fn(bool) -> Change| {
			let hits = [true, false].map(|on| Hit::Setting(change(on)));
			Setting::switch(title, help, self.settings.is(&change(true)), hits)
		};
		let volume = self.settings.volume;
		#[cfg_attr(target_arch = "wasm32", allow(unused_mut))]
		let mut rows: Vec<Setting<Hit>> = vec![
			Setting::new(
				"Bot speed",
				"How long the bot waits between its actions.",
				Pick::Choices(
					BotSpeed::ALL
						.map(|speed| choice(speed.label(), Change::BotSpeed(speed)))
						.into(),
				),
			),
			on_off(
				"Animations",
				"Cards slide to their new places.",
				Change::Animations,
			),
			Setting::new(
				"Card style",
				"Clean cards with text, or the printed card art (needs the art pack).",
				Pick::Choices(vec![
					choice("Clean", Change::CardStyle(paint::CardStyle::Clean)),
					choice("Art", Change::CardStyle(paint::CardStyle::FullArt)),
				]),
			),
			Setting::new(
				"React popup",
				"When the bot plays something you could answer, wait this long for you.",
				Pick::Choices(
					REACT_TIMES
						.map(|seconds| {
							let label = if seconds == 0 {
								"Off".to_string()
							} else {
								format!("{seconds} s")
							};
							choice(&label, Change::React(seconds))
						})
						.into(),
				),
			),
			Setting::new(
				"Stop to react",
				"Always, when you can act, or when what they play chose something of yours.",
				Pick::Choices(vec![
					choice("Always", Change::Stops(Stops::Always)),
					choice("If I can act", Change::Stops(Stops::CanAct)),
					choice("If it's mine", Change::Stops(Stops::Mine)),
				]),
			),
			Setting::new(
				"Your move alert",
				"Against a person: the window blinks when it is not in front, and a chime plays.",
				Pick::Choices(vec![
					choice("Off", Change::Alerts(Alerts::Off)),
					choice("Blink", Change::Alerts(Alerts::Blink)),
					choice("Blink + sound", Change::Alerts(Alerts::Sound)),
				]),
			),
			Setting::new(
				"Sound",
				"A soft sound when your turn begins or the game waits for you to react.",
				Pick::Slider {
					t: f32::from(volume) / 100.0,
					value: if volume == 0 {
						"Off".into()
					} else {
						format!("{volume}%").into()
					},
					hit: Hit::Volume,
				},
			),
			Setting::new(
				"Sound when",
				"Always, or only while the window is not in front.",
				Pick::Choices(vec![
					choice("Always", Change::SoundAway(false)),
					choice("Away", Change::SoundAway(true)),
				]),
			),
			Setting::new(
				"UI size",
				"How large the menus and the table's text are.",
				Pick::Choices(
					UiSize::ALL
						.map(|size| choice(size.label(), Change::UiSize(size)))
						.into(),
				),
			),
			on_off(
				"Tips",
				"List every legal choice on the right of the table.",
				Change::Tips,
			),
			on_off(
				"Tap to target",
				"Tap a card, then where it goes, instead of dragging it.",
				Change::TapToTarget,
			),
		];
		// A phone is always full screen.
		#[cfg(not(any(target_arch = "wasm32", target_os = "android", target_os = "ios")))]
		rows.push(on_off(
			"Full screen",
			"The window fills the screen (F11 switches too).",
			Change::Fullscreen,
		));
		#[cfg(not(target_arch = "wasm32"))]
		rows.push(Setting::new(
			"Drawing",
			"CPU if the screen stays black (from the next start).",
			Pick::Choices(vec![
				choice("GPU", Change::Gpu(true)),
				choice("CPU", Change::Gpu(false)),
			]),
		));
		// Only with an art pack that holds addresses in place of images, and not in a
		// browser: a page has no other art, so it always fetches.
		if !cfg!(target_arch = "wasm32")
			&& painter.art.as_ref().is_some_and(|art| art.arts.has_links())
		{
			rows.push(on_off(
				"Fetch missing pictures online",
				"A card with no picture in a pack gets it from Riot's card gallery.",
				Change::FetchArt,
			));
		}
		// The Display tab: how things look; the rest is how a game goes.
		const DISPLAY: [&str; 6] = [
			"Animations",
			"Card style",
			"Fetch missing pictures online",
			"UI size",
			"Full screen",
			"Drawing",
		];
		let display = self.settings_tab == SettingsTab::Display;
		rows.retain(|row| DISPLAY.contains(&row.title) == display);
		// The server online games meet on: AxTable's, or another after a warning.
		let own = self.settings.server.is_empty();
		let server = arbiter_x_play::rooms::server_line(self.settings.server_address(), !own);
		if !display {
			rows.push(Setting::new(
				"Online server",
				&server,
				Pick::Choices(vec![
					(
						"Default".into(),
						own,
						Hit::Setting(Change::Server(String::new())),
					),
					("Another…".into(), !own, Hit::ServerEdit),
				]),
			));
		}
		if !display && self.installable {
			rows.push(Setting::new(
				"Install AxTable",
				"On this device, as an app of its own: no browser bars, its icon with your apps.",
				Pick::Choices(vec![("Install".into(), false, Hit::Install)]),
			));
		}
		// A tablet keeps a wide window's rows where its panel is as wide, or every help fits
		// beside its choices.
		let beside = !self.phone() && ui.settings_beside(&rows, panel.width() - 64.0);
		if compact && !beside {
			// A narrow window: the choices under their title and help; Reset is beside the
			// tabs.
			let view = panel.pad_xy(18.0, 8.0);
			ui.settings(view, Hit::List, rows, true, (0.0, &|_| {}));
			ui.button(
				reset_small.top_strip(32.0),
				"Reset",
				Style::Ghost,
				Hit::Setting(Change::Reset),
			);
			return;
		}
		// The rows and the keys scroll in a window too short for them (a phone on its
		// side); Reset stays under them.
		let mut view = panel.pad_xy(32.0, 26.0);
		view.bottom = panel.bottom - 70.0;
		let foot = 4.0 + keys_shape(view.width()).1;
		let keys = |rest: Rect| self.draw_keys(&ui, rest.trim(0.0, 4.0, 0.0, 0.0));
		ui.settings(view, Hit::List, rows, false, (foot, &keys));
		let [reset, saved] = cols!(panel.pad_xy(32.0, 20.0).bottom_strip(42.0), 18.0; 200.0, FILL);
		ui.button(
			reset,
			"Reset to defaults",
			Style::Ghost,
			Hit::Setting(Change::Reset),
		);
		ui.text(saved, "Saved by itself, beside your decks.", look::note());
	}

	/// The Settings page's Packs tab: one list of every pack, card, deck and art packs alike,
	/// each with its icon, kind, game, size and where it is, Show (its file), On and Off, and
	/// Remove for the packs the player installed (copied into the player's folder; the packs
	/// that come with the program stay). Install opens the file dialog; a pack file dropped on
	/// the window is installed too.
	pub(super) fn draw_packs(
		&self,
		canvas: &Canvas,
		painter: &Painter,
		catalog: &Catalog,
		panel: Rect,
		compact: bool,
	) {
		let ui = self.ui(canvas, painter);
		let files = cfg!(not(any(
			target_arch = "wasm32",
			target_os = "android",
			target_os = "ios"
		)));
		let mut area = panel.pad_xy(if compact { 18.0 } else { 32.0 }, 0.0);
		area.top += 18.0;
		let mut column = Cut::column(area, 0.0);
		let rule = |under: Rect| {
			ui::rule(
				canvas,
				under.left - 8.0,
				under.bottom - 8.0,
				under.width() + 16.0,
			)
		};
		let title = look::head().size(theme::TEXT_HEAD_LARGE);
		let head = column.take(52.0);
		let [name, help, _, install] = cols!(head.top_strip(36.0), 12.0; painter.look_width("Packs", title), 32.0, FILL, 150.0);
		ui.text(name, "Packs", title);
		ui.button(
			help.pad_xy(0.0, 2.0),
			"?",
			Style::Normal,
			Hit::Help(Help::Packs),
		);
		if files {
			ui.button(install, "Install pack", Style::Normal, Hit::InstallPack);
		}
		let rows = self.pack_rows(catalog, painter);
		if rows.is_empty() {
			ui.text(
				column.take(32.0).top_strip(20.0),
				"No pack found.",
				look::strong(),
			);
			rule(head.top_strip(84.0));
		} else {
			rule(head);
		}
		// The rows scroll when they pass the panel: the view is wide enough for the rules
		// and for the bar past the rows.
		let row_h = if compact { 104.0 } else { 70.0 };
		let foot = if files { 114.0 } else { 0.0 };
		let mut view = column.rest();
		view.left -= 8.0;
		view.right += theme::BAR_STRIP;
		view.bottom -= 8.0;
		ui.scroll(
			Hit::List,
			view,
			rows.len() as f32 * row_h + foot,
			|content| {
				let inner = Rect::from_ltrb(area.left, content.top, area.right, content.bottom);
				let mut column = Cut::column(inner, 0.0);
				for (index, row) in rows.iter().enumerate() {
					let rect = column.take(row_h);
					self.draw_pack_row(&ui, (index, row), rect, compact, files);
					rule(rect);
				}
				// Where your files are (a desktop opens the folder: decks, settings,
				// installed packs, the running game, finished games to keep or share).
				if files {
					column.skip(14.0);
					ui.text(column.take(34.0).top_strip(26.0), "Your files", title);
					ui.text(
						column.take(26.0).top_strip(18.0),
						catalog.user_dir_shown(),
						look::help(),
					);
					ui.button(
						column.take(40.0).left_strip(180.0),
						"Open folder",
						Style::Normal,
						Hit::OpenFolder,
					);
				}
			},
		);
	}

	/// One row of the pack list: its icon, its three lines, and its controls (at the right,
	/// or under the lines in a narrow window).
	fn draw_pack_row(
		&self,
		ui: &Ui<Hit>,
		(index, row): (usize, &PackRow),
		rect: Rect,
		compact: bool,
		files: bool,
	) {
		const CHIP_W: f32 = 56.0;
		const GAP: f32 = 8.0;
		const SHOW_W: f32 = 72.0;
		const REMOVE_W: f32 = 92.0;
		let [icon, body] = cols!(rect, 14.0; 48.0, FILL);
		paint::pack_icon(
			ui.canvas,
			icon.top_strip(50.0).bottom_strip(48.0),
			row.glyph,
		);
		let show = row.file.as_ref().filter(|_| files);
		let remove = row.installed.as_ref().filter(|_| files);
		let controls_w = CHIP_W * 2.0
			+ GAP
			+ if show.is_some() { SHOW_W + GAP } else { 0.0 }
			+ if remove.is_some() {
				REMOVE_W + GAP
			} else {
				0.0
			};
		let (text, controls) = if compact {
			(body, body.top_strip(92.0).bottom_strip(30.0))
		} else {
			let [text, controls] = cols!(body, 16.0; FILL, controls_w);
			(text, controls.top_strip(41.0).bottom_strip(30.0))
		};
		let [name, what, place_at] = rows!(text.top_strip(56.0), 0.0; 22.0, 18.0, 16.0);
		ui.text(
			name,
			&format!("{}  {}", row.name, row.version),
			look::lead().bold(),
		);
		ui.text(what, &row.what, look::help());
		let place = match (&row.installed, row.replaces) {
			(Some(_), true) => "Installed, in place of the one that comes with AxTable",
			(Some(_), false) => "Installed",
			(None, _) => "Comes with AxTable",
		};
		ui.text(
			place_at,
			&match &row.file {
				Some(file) => format!("{place} · {}", file.display()),
				None => place.to_string(),
			},
			look::small(),
		);
		let mut controls = Cut::row(controls, GAP);
		if let Some(file) = show {
			ui.button(
				controls.take(SHOW_W),
				"Show",
				Style::Normal,
				Hit::ShowPack {
					row: index,
					file: file.clone(),
				},
			);
		}
		if let Some(item) = remove {
			ui.button(
				controls.take(REMOVE_W),
				"Remove",
				Style::Danger,
				Hit::RemovePack {
					row: index,
					item: item.clone(),
				},
			);
		}
		let (name, on) = &row.switch;
		for (label, wanted) in [("On", true), ("Off", false)] {
			let change = match row.glyph {
				paint::PackGlyph::Art => {
					crate::riftbound::settings::Change::Art(name.clone(), wanted)
				}
				_ => crate::riftbound::settings::Change::Pack(name.clone(), wanted),
			};
			ui.chip(
				controls.take(CHIP_W),
				label,
				wanted == *on,
				None,
				Hit::Setting(change),
			);
		}
	}

	/// Where the pack read from `label` is on disk, and the installed file it came in: asked
	/// of the disk once, then kept for `PLACES_KEPT` (the tab is drawn at every frame, and a
	/// pack installed or removed shows a moment later).
	fn pack_place(&self, catalog: &Catalog, label: &str) -> PackPlace {
		let mut places = self.pack_places.borrow_mut();
		// A pack more or less on the shelf: asked again at once.
		let shelved: usize = catalog.shelf.iter().map(|shelf| shelf.packs.len()).sum();
		if places.0.is_none_or(|since| since.elapsed() >= PLACES_KEPT) || places.1 != shelved {
			*places = (Some(Instant::now()), shelved, Vec::new());
		}
		if let Some((_, place)) = places.2.iter().find(|(named, _)| named == label) {
			return place.clone();
		}
		let file = arbiter_x_table::packs::file_of(label);
		let place = (
			file.exists().then_some(file),
			arbiter_x_table::packs::installed_item(&catalog.user_dir, label),
		);
		places.2.push((label.to_string(), place.clone()));
		place
	}

	/// Every pack: card packs, then deck packs, then art packs in the order they are read (for
	/// a card two art packs have, the later one wins).
	fn pack_rows(&self, catalog: &Catalog, painter: &Painter) -> Vec<PackRow> {
		use arbiter_x_kernel_rift::pack::PackKind;
		let shelved: Vec<_> = catalog
			.shelf
			.iter()
			.flat_map(|shelf| shelf.packs.iter())
			.filter(|shelved| shelved.manifest.kind != PackKind::Arts)
			.collect();
		let mut rows = Vec::new();
		for kind in [PackKind::Cards, PackKind::Decks] {
			for pack in shelved.iter().filter(|pack| pack.manifest.kind == kind) {
				let manifest = &pack.manifest;
				let name = pack.name();
				let off = self.settings.packs_off.contains(&name);
				let (label, count) = match kind {
					PackKind::Cards => ("Cards", format!("{} cards", grouped(pack.size()))),
					_ => ("Decks", format!("{} deck lists", grouped(pack.size()))),
				};
				let (file, installed) = self.pack_place(catalog, &pack.label);
				rows.push(PackRow {
					glyph: if kind == PackKind::Cards {
						paint::PackGlyph::Cards
					} else {
						paint::PackGlyph::Decks
					},
					name: manifest.name.clone(),
					version: manifest.version.clone(),
					what: format!("{label} · Riftbound · {count}"),
					file,
					replaces: installed.is_some() && catalog.replaced.contains(&name),
					installed,
					switch: (name, !off),
				});
			}
		}
		for part in painter.art.as_ref().map_or(&[][..], |art| art.parts()) {
			let (file, installed) = self.pack_place(catalog, &part.from);
			rows.push(PackRow {
				glyph: paint::PackGlyph::Art,
				name: part.name.clone(),
				version: part.version.clone(),
				what: format!("Art · {} cards", grouped(part.cards())),
				file,
				installed,
				replaces: false,
				switch: (part.id.clone(), !self.settings.art_off.contains(&part.id)),
			});
		}
		rows
	}

	/// The keys of a game, in columns under the settings rows.
	fn draw_keys(&self, ui: &Ui<Hit>, area: Rect) {
		let mut column = Cut::column(area, 0.0);
		ui.text(
			column.take(30.0).top_strip(26.0),
			"Keys in a game",
			look::strong(),
		);
		ui.keys(column.rest(), keys_shape(area.width()).0, &KEYS);
	}
}

/// The keys of a game (`Client::key`) and what each does.
pub(crate) const KEYS: [(&str, &str); 12] = [
	("Space", "pass or end the turn"),
	("Esc", "cancel, close"),
	("Right click", "show a card whole"),
	("U", "undo"),
	("R", "redo"),
	("F", "stop at every window"),
	("T", "tips"),
	("A", "card style"),
	("N", "new game"),
	("M", "menu"),
	("← →", "a turn, in a replay"),
	("F11", "full screen"),
];

/// The key list in a panel this wide: its columns, and its height with its title.
fn keys_shape(width: f32) -> (usize, f32) {
	let columns = if width < 800.0 { 3 } else { 4 };
	(columns, 30.0 + 26.0 * KEYS.len().div_ceil(columns) as f32)
}

/// A pack's file on disk, and the installed file it came in.
pub(super) type PackPlace = (Option<std::path::PathBuf>, Option<std::path::PathBuf>);
/// What the Packs tab asked of the disk: when, for how many packs on the shelf, and each
/// pack's answer by its label.
pub(super) type PackPlaces = (Option<Instant>, usize, Vec<(String, PackPlace)>);
/// How long an answer of the disk is kept.
const PLACES_KEPT: std::time::Duration = std::time::Duration::from_secs(1);

/// One row of the Packs tab.
struct PackRow {
	glyph: paint::PackGlyph,
	name: String,
	version: String,
	/// Its kind, game and size ("Cards · Riftbound · 1,098 cards").
	what: String,
	/// The file or folder it was read from, when it is on disk.
	file: Option<std::path::PathBuf>,
	/// The installed file or folder it came in (removable); none for a pack that comes with
	/// the program.
	installed: Option<std::path::PathBuf>,
	/// An installed pack that took the place of one that comes with the program.
	replaces: bool,
	/// On or Off: the name saved in the settings (`id.kind`, or an art pack's id) and whether
	/// it is on.
	switch: (String, bool),
}
