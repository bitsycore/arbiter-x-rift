//! Riftbound's client as the window hosts see it (`crate::client::Client`): each call goes to
//! the app, and the keys get their Riftbound meaning.

use std::path::PathBuf;

use skia_safe::{Canvas, Rect};

use crate::client::{Client, Key};
use crate::riftbound::app::App;
use crate::riftbound::front::{Page, SettingsTab};
use crate::riftbound::launch;
use crate::riftbound::session::BotKind;

impl Client for App {
	fn quit(&self) -> bool {
		self.quit
	}

	fn close(&mut self) {
		self.quit = true;
	}

	fn fullscreen(&self) -> bool {
		self.fullscreen
	}

	fn toggle_fullscreen(&mut self) {
		App::toggle_fullscreen(self);
	}

	fn canvas(&self) -> crate::design::Canvas {
		App::canvas(self)
	}

	fn set_size(&mut self, width: f32, height: f32) {
		App::set_size(self, width, height);
	}

	fn set_zoom(&mut self, zoom: f32) {
		App::set_zoom(self, zoom);
	}

	fn set_frame(&mut self, frame: Rect, safe: (f32, f32)) {
		App::set_frame(self, frame, safe);
	}

	fn tick(&mut self) -> bool {
		App::tick(self)
	}

	/// The choice of a game, asked on the hub. The game left is on disk before another reads
	/// it; what is online is parked as this app is dropped, as when the window closes.
	fn next(&mut self) -> Option<Box<dyn Client>> {
		if !std::mem::take(&mut self.leaving) {
			return None;
		}
		self.flush_saves();
		arbiter_x_table::games::choice(self.fullscreen)
	}

	fn take_alert(&mut self) -> Option<crate::client::Alert> {
		App::take_alert(self)
	}

	fn alerts_wanted(&self) -> bool {
		App::alerts_wanted(self)
	}

	fn draw(&self, canvas: &Canvas) {
		App::draw(self, canvas);
	}

	fn animating(&self) -> bool {
		App::animating(self)
	}

	fn ambient_only(&self) -> bool {
		App::ambient_only(self)
	}

	fn flush_saves(&self) {
		App::flush_saves(self);
	}

	fn release_memory(&mut self) {
		App::release_memory(self);
	}

	fn mouse_moved(&mut self) {
		App::mouse_moved(self);
	}

	fn pointer_moved(&mut self, x: f32, y: f32) -> bool {
		App::pointer_moved(self, x, y)
	}

	fn pointer_gone(&mut self) {
		App::pointer_gone(self);
	}

	fn pointer_canceled(&mut self) {
		// A held card goes back, a press presses nothing.
		self.quiet_behind();
		self.panels.cancel_press();
		self.front.input.cancel_press();
		App::pointer_gone(self);
	}

	fn touched(&mut self, x: f32, y: f32) {
		App::touched(self, x, y);
	}

	fn pressed(&mut self, x: f32, y: f32) {
		App::pressed(self, x, y);
	}

	fn released(&mut self, x: f32, y: f32) {
		App::released(self, x, y);
	}

	fn right_click(&mut self, x: f32, y: f32) {
		App::right_click(self, x, y);
	}

	fn touch(&self) -> bool {
		self.touch
	}

	fn wheel(&mut self, x: f32, y: f32, delta: f32) {
		App::wheel(self, x, y, delta);
	}

	fn wants_text(&self) -> bool {
		App::wants_text(self)
	}

	fn text_focus_rect(&self) -> Option<Rect> {
		App::text_focus_rect(self)
	}

	fn text(&mut self, text: &str) {
		App::text(self, text);
	}

	fn edit_key(&mut self, key: crate::client::EditKey, shift: bool) {
		App::edit_key(self, key, shift);
	}

	fn edit_step(&mut self, down: bool, shift: bool) {
		App::edit_step(self, down, shift);
	}

	fn tab(&mut self, back: bool) {
		App::tab(self, back);
	}

	fn cursor(&self) -> arbiter_x_kit::hits::Cursor {
		App::cursor(self)
	}

	fn copy(&mut self, cut: bool) {
		App::copy(self, cut);
	}

	fn enter_text(&mut self) {
		App::enter_text(self);
	}

	fn paste(&mut self) {
		self.paste_into_field();
	}

	fn at_home(&self) -> bool {
		matches!(self.screen, crate::riftbound::app::Screen::Front)
			&& self.front.page == crate::riftbound::front::Page::Hub
			&& self.inspect.is_none()
			&& self.front.help.is_none()
			&& self.front.notice.is_none()
	}

	/// Escape closes what is open over the table first (a popup, a drag), else goes back.
	fn escape(&mut self) {
		if self.popup.is_none() && self.drag.is_none() {
			App::escape(self);
		} else {
			self.back();
		}
	}

	fn key(&mut self, key: Key) -> bool {
		// A page of the menus scrolls by its keys; the table has nothing they move.
		if matches!(key, Key::PageUp | Key::PageDown | Key::Home | Key::End) {
			return matches!(self.screen, crate::riftbound::app::Screen::Front)
				&& self.modal().is_none()
				&& self.inspect.is_none()
				&& self.front.page_key(key);
		}
		// A panel over a dimmed table keeps the keys from the game behind it (the game's end
		// takes a new game and the menu); so does a page of the menus from a game left open.
		if matches!(self.modal(), Some(crate::riftbound::app::Modal::Pause)) {
			return self.panel_key(key);
		}
		// The other panels of the kit's widgets (the game's end, the undo panels, a payment,
		// a damage split): Return presses the button Tab came to, and nothing else (a
		// Return meant for the game must not start the next one, or allow an undo).
		if self.panel_shown() && key == Key::Confirm && self.panels.focus().is_some() {
			return self.panel_key(key);
		}
		let behind = match self.modal() {
			Some(crate::riftbound::app::Modal::Finish) => !matches!(key, Key::Letter('n' | 'm')),
			Some(_) => true,
			None if self.front.dialog_open() => true,
			None => {
				matches!(self.screen, crate::riftbound::app::Screen::Front)
					&& matches!(
						key,
						Key::Confirm | Key::Left | Key::Right | Key::Letter('u' | 'r')
					)
			}
		};
		if behind {
			return false;
		}
		match key {
			Key::Confirm => self.pass(),
			Key::Left => self.replay_key(Some(false)),
			Key::Right => self.replay_key(Some(true)),
			Key::Letter('u') => self.step_back(),
			Key::Letter('r') => self.step_forward(),
			Key::Letter('t') => self.toggle_tips(),
			Key::Letter('a') => self.toggle_style(),
			Key::Letter('n') => self.new_game_key(),
			Key::Letter('m') => self.open_menu(),
			Key::Letter('f') => self.toggle_full_control(),
			_ => return false,
		}
		true
	}

	/// Packs dropped on the window are installed, and the Packs tab shows them. During a game
	/// the table stays, and its status line says what became of the file.
	fn files_opened(&mut self, paths: Vec<PathBuf>) {
		let playing = matches!(self.screen, crate::riftbound::app::Screen::Game);
		self.front.said = None;
		// An exported game goes to the History page; anything else is a pack.
		let (games, packs): (Vec<PathBuf>, Vec<PathBuf>) = paths.into_iter().partition(|path| {
			path.extension()
				.is_some_and(|ext| ext.eq_ignore_ascii_case(crate::riftbound::history::EXPORT_EXT))
		});
		for game in &games {
			match crate::platform::files::read(game) {
				Some(text) => self.import_game(&text),
				None => self.front.say("Not imported: this file can't be read"),
			}
		}
		if !packs.is_empty() {
			self.install_packs(packs.clone());
			if !playing {
				self.front.go(Page::Settings);
				self.front.settings_tab = SettingsTab::Packs;
			}
		}
		// The menus' toasts do not show over the table.
		if playing
			&& self.kickoff.is_none()
			&& let Some(session) = &mut self.session
			&& let Some(mut said) = self.front.said.clone()
		{
			// One line over the table: a file by its name, not its whole path.
			for path in &packs {
				if let Some(name) = path.file_name() {
					said = said.replace(&*path.to_string_lossy(), &name.to_string_lossy());
				}
			}
			session.status = Some(said);
		}
	}

	fn add_art(&mut self, bytes: Vec<u8>) -> Result<usize, String> {
		let mut art = self.painter.art.take().unwrap_or_default();
		let added = art.add_bytes("art pack", bytes);
		let count = art.len();
		if !art.is_empty() {
			self.set_art(art);
		}
		match added {
			Ok(0) => Err("no art pack in that file".into()),
			Ok(_) => Ok(count),
			Err(error) => Err(error),
		}
	}

	#[cfg(target_arch = "wasm32")]
	fn art_wanted(&mut self) -> Vec<String> {
		let art = self.painter.art.as_ref();
		art.map_or_else(Vec::new, |art| art.page_wanted())
	}

	#[cfg(target_arch = "wasm32")]
	fn art_fetched(&mut self, key: &str, bytes: Option<Vec<u8>>) -> bool {
		self.painter
			.art
			.as_ref()
			.is_some_and(|art| art.deliver(key, bytes))
	}

	#[cfg(target_arch = "wasm32")]
	fn page_decodes(&mut self) {
		arbiter_x_kit_card::pictures::page_decodes();
	}

	#[cfg(target_arch = "wasm32")]
	fn art_jobs(&mut self) -> Vec<(u32, std::sync::Arc<Vec<u8>>)> {
		self.painter
			.art
			.as_ref()
			.map_or_else(Vec::new, |art| art.pictures.jobs())
	}

	#[cfg(target_arch = "wasm32")]
	fn art_decoded(&mut self, ticket: u32, size: (u32, u32), pixels: Option<Vec<u8>>) -> bool {
		self.painter
			.art
			.as_ref()
			.is_some_and(|art| art.pictures.decoded(ticket, size, pixels))
	}

	fn set_hosted(&mut self) {
		self.front.no_lan = true;
		if self.front.desk.net == crate::riftbound::lan::Net::Lan {
			self.front.desk.net = crate::riftbound::lan::Net::Online;
		}
	}

	fn set_resizing(&mut self, on: bool) {
		self.painter.set_passing(on);
	}

	fn set_installable(&mut self, on: bool) -> bool {
		std::mem::replace(&mut self.front.installable, on) != on
	}

	fn take_install(&mut self) -> bool {
		std::mem::take(&mut self.front.install_asked)
	}

	fn quick_start(&mut self, yours: &str, theirs: &str, easy: bool) -> Result<(), String> {
		let pair = (
			launch::find_deck(self, yours)?,
			launch::find_deck(self, theirs)?,
		);
		let bot = if easy {
			BotKind::Novice
		} else {
			BotKind::Skilled
		};
		self.start(Some(pair), bot)
	}
}
