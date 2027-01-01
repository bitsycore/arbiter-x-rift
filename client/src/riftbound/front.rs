//! The screens around a game, after the way digital card games present them: a hub with a big
//! Play button, a play screen with deck boxes and an opponent, the collection as a binder with
//! filters and Energy cost gems, deck boxes and a deck page, and a deck builder (collection on
//! the left, the deck as card tiles with art strips on the right).

use arbiter_x_play::rooms::{Act, ServerAct, server_typed};
pub(crate) use arbiter_x_play::words::sentence;
use std::time::Duration;

use crate::platform::Instant;
use crate::platform::clipboard::Wait;

use arbiter_x_kernel::CardId;
use arbiter_x_kernel_rift::cards::{CardDef, CardType, Domain};
use arbiter_x_kernel_rift::pack::Status;
use skia_safe::{Canvas, Point, Rect};

use crate::riftbound::board::{CARD_RATIO, HEIGHT};
use crate::riftbound::deckbuild::{self, Catalog, Draft, Origin, Section};
use crate::riftbound::lan::Net;
use crate::riftbound::paint::{self, CardSize, Painter};
use crate::riftbound::session::{BotKind, Recipe};
use crate::theme;
use crate::ui::{self, Style};
use arbiter_x_kit::edit::{Edit, EditKey};
use arbiter_x_kit::input::{Host, Input, Key, Kind};
use arbiter_x_kit::place::{Classes, SizeClass};
use arbiter_x_kit::widgets::{Dialog, Ui};
use arbiter_x_play::rooms::Desk;
use arbiter_x_play::words::plural;
pub use game::GamePage;
pub use stats::{StatsPage, StatsTab};

mod click;
mod input;
mod kit;
mod model;
mod motion;

pub use model::*;

mod about;
pub(crate) use about::about_sections;
mod builder;
mod cards;
mod decks;
mod game;
mod hub;
mod play;
mod played;
mod report;
mod rooms;
mod settings;
mod setup;
mod stats;
#[cfg(test)]
pub(crate) use settings::KEYS;
#[cfg(test)]
pub(crate) use setup::WATCHABLE;
mod tips;
mod tools;
mod waiting;

pub(crate) use cards::card_tile;
use hub::card_wall;
pub(crate) use hub::{WALL_PICTURE, hub_fan, hub_tiles, wall_cards};

const DOMAINS: [Domain; 6] = [
	Domain::Fury,
	Domain::Calm,
	Domain::Mind,
	Domain::Body,
	Domain::Chaos,
	Domain::Order,
];
const TYPES: [(CardType, &str); 6] = [
	(CardType::Unit, "Units"),
	(CardType::Spell, "Spells"),
	(CardType::Gear, "Gear"),
	(CardType::Legend, "Legends"),
	(CardType::Battlefield, "Battlefields"),
	(CardType::Rune, "Runes"),
];
const SETS: [&str; 6] = ["OGN", "OGS", "SFD", "UNL", "VEN", "RAD"];
/// How long a page takes to fade and rise in.
const PAGE_IN: Duration = Duration::from_millis(180);
/// The hub's cards dealt in on open: each takes `DEAL_TIME` seconds, `DEAL_STAGGER` apart.
const DEAL_TIME: f32 = 0.55;
const DEAL_STAGGER: f32 = 0.08;
/// How long the hub's fan waits for its pictures before it is dealt in without them.
const FAN_WAIT: Duration = Duration::from_secs(4);
/// How fast the card wall slides, in pixels per second.
const WALL_SPEED: f32 = 9.0;
/// The moment the embers are drawn at when nothing moves, in seconds.
const EMBERS_AT_REST: f32 = 40.0;

pub struct Front {
	/// When the hub's cards started being dealt in: once their pictures are there (`fan_asked`),
	/// so the deal is not played through the frames that fetch and decode them.
	opened: std::cell::Cell<Option<Instant>>,
	/// Since when the hub's fan waits for its pictures (`FAN_WAIT` at most).
	fan_asked: std::cell::Cell<Option<Instant>>,
	/// The card wall's clock (it drifts slowly).
	born: Instant,
	/// No motion at all (screenshots and tests): the cards dealt, the wall at rest.
	pub still: bool,
	/// The finished games on the History page, newest first (read when the page opens).
	pub history: Vec<crate::riftbound::history::Saved>,
	/// The games saved at will, on the same page, newest first.
	pub saves: Vec<crate::riftbound::history::Saved>,
	pub page: Page,
	/// The player's preferences (the Settings page changes them; the app applies them).
	pub settings: crate::riftbound::settings::Settings,
	/// The Settings page's tab.
	pub settings_tab: SettingsTab,
	/// The builder on a phone shows the deck instead of the cards to add.
	pub builder_deck: bool,
	/// The Play page shows the opponent's decks to pick from (`Hit::PickOpponent`).
	pub picking_theirs: bool,
	/// The Play page shows your decks to pick from (`Hit::PickYours`).
	pub picking_yours: bool,
	/// The pointer, what is under it and what it pressed, which field has the keyboard with
	/// its caret, selection and undo, the held slider, the tooltips.
	pub input: Input<Hit>,
	/// The app's icon, the phone hub's logo (`assets/icon/icon.png`, built in).
	logo: Option<skia_safe::Image>,
	/// A phone's filter panel is open (over the card grid).
	pub filters_open: bool,
	/// When the page shown came in (it fades and slides in: `PAGE_IN`).
	page_since: Option<Instant>,
	pub width: f32,
	/// The canvas's height: a page's follows the window (`design::pages`).
	pub tall: f32,
	/// The whole window in design units: the background fills it (`App::set_frame`).
	pub frame: Rect,
	/// What the screen's own bars cover at the top and bottom, in design units: the pages lay
	/// out in the box between (`height`), drawn that far down; backgrounds bleed past it.
	pub pad: (f32, f32),
	/// A game can be resumed.
	pub resumable: bool,
	/// Settings or the bug report were opened from a game's pause menu: back returns to the game.
	pub from_game: bool,
	pub yours: Option<usize>,
	pub theirs: Option<usize>,
	pub bot: BotKind,
	/// The match: the best of 1 game (battlefields at random) or of 3 (chosen).
	pub best_of: u8,
	/// The ban list is on: a deck with a banned card starts no game, a bot's deck taken at
	/// random has none.
	pub ban_list: bool,
	pub deck_filter: DeckFilter,
	/// Domains the decks shown must all have, and a legend or deck name to look for.
	pub deck_domains: Vec<Domain>,
	pub deck_search: String,
	pub filter: Filter,
	pub draft: Option<Draft>,
	/// The draft as the builder opened it: one that differs is not saved yet.
	pub draft_was: Option<Draft>,
	/// A question asked before something is lost, when open.
	pub ask: Option<Ask>,
	/// Import was asked: the clipboard's text is awaited (a browser reads it later or takes
	/// the next Ctrl+V).
	pub import_wanted: Wait,
	/// A pack install or removal asked on the Packs tab, for the app to carry out (it reads
	/// every pack again).
	pub pack_action: Option<PackAction>,
	pack_places: std::cell::RefCell<settings::PackPlaces>,
	/// The builder's deck as last checked (a hash of it), and what the check said.
	problem_kept: std::cell::RefCell<(Option<u64>, Option<String>)>,
	/// The import dialog is open with this text (edited, pasted into).
	pub import_text: Option<String>,
	/// Import was pressed on the History page: the clipboard's text is awaited as a game.
	pub game_wanted: Wait,
	/// A dialog was open at the last tick (`dialog_open`).
	pub dialog_was: bool,
	/// The help popup that is open.
	pub help: Option<Help>,
	/// Something to read and close, too long for a toast (why an online game did not start).
	pub notice: Option<(&'static str, String)>,
	/// The dialog naming another online server, when open.
	pub server_edit: Option<ServerEdit>,
	/// Games on the local network are not offered (a page on a public site has no relay).
	pub no_lan: bool,
	/// The page can be installed on the device as an app (a browser's offer): Settings
	/// then has the row.
	pub installable: bool,
	/// The player asked for it; the page takes the request.
	pub install_asked: bool,
	pub section: Section,
	/// The other player is on the local network (the Play page's LAN choice).
	pub lan: bool,
	/// Bot v Bot: a bot of the chosen level plays your deck too, and you watch.
	pub watch: bool,
	/// Where the other player of a game is found: the code typed, the rooms.
	pub desk: Desk,
	pub lan_shown: LanShown,
	/// The waiting room this player is in.
	pub lobby: Option<Lobby>,
	/// The room open is on a saved game: the deck of the seat the guest takes.
	pub inviting: Option<String>,
	/// The last thing said (`say`): a toast itself goes by, and shows on the menus only.
	pub said: Option<String>,
	/// The bug report being written.
	pub report: ReportForm,
	/// The Statistics page, and the game whose numbers `Page::Game` shows.
	pub stats: StatsPage,
	pub game: Option<GamePage>,
	/// The About page's facts as text, as last drawn: what its Copy button copies.
	about_report: std::cell::RefCell<String>,
	/// The cards the filter kept last (`filtered`), with what they were kept for.
	filtered: std::cell::RefCell<Option<(FilterKey, std::rc::Rc<[CardId]>)>>,
}

impl Front {
	pub fn new() -> Front {
		Front {
			history: Vec::new(),
			saves: Vec::new(),
			page: Page::Hub,
			settings: crate::riftbound::settings::Settings::default(),
			settings_tab: SettingsTab::General,
			builder_deck: false,
			picking_theirs: false,
			picking_yours: false,
			input: Input::default(),
			width: 1600.0,
			tall: HEIGHT,
			frame: Rect::from_xywh(0.0, 0.0, 1600.0, HEIGHT),
			pad: (0.0, 0.0),
			filters_open: false,
			page_since: None,
			logo: skia_safe::Image::from_encoded(skia_safe::Data::new_copy(arbiter_x_table::LOGO)),
			resumable: false,
			from_game: false,
			yours: None,
			theirs: None,
			bot: BotKind::Skilled,
			best_of: 1,
			ban_list: false,
			deck_filter: DeckFilter::All,
			deck_domains: Vec::new(),
			deck_search: String::new(),
			filter: Filter::default(),
			draft: None,
			draft_was: None,
			ask: None,
			import_wanted: Wait::default(),
			pack_action: None,
			pack_places: std::cell::RefCell::default(),
			problem_kept: std::cell::RefCell::default(),
			import_text: None,
			game_wanted: Wait::default(),
			dialog_was: false,
			help: None,
			notice: None,
			server_edit: None,
			lobby: None,
			desk: Desk::default(),
			no_lan: false,
			installable: false,
			install_asked: false,
			section: Section::Main,
			lan: false,
			watch: false,
			lan_shown: LanShown::Idle,
			inviting: None,
			said: None,
			report: ReportForm::default(),
			stats: StatsPage::default(),
			game: None,
			about_report: std::cell::RefCell::default(),
			filtered: std::cell::RefCell::new(None),
			opened: std::cell::Cell::new(None),
			fan_asked: std::cell::Cell::new(None),
			born: Instant::now(),
			still: false,
		}
	}

	pub fn go(&mut self, page: Page) {
		self.from_game = false;
		if page == Page::Hub && self.page != Page::Hub {
			self.opened.set(None);
			self.fan_asked.set(None);
		}
		if page != self.page {
			self.page_since = Some(Instant::now());
			if page == Page::Builder {
				self.draft_was = self.draft.clone();
			}
		}
		// Its search ends with the page that asked for it.
		if self.page == Page::Game
			&& page != Page::Game
			&& let Some(game) = &mut self.game
			&& game
				.review
				.as_ref()
				.is_some_and(|review| review.progress().is_some())
		{
			game.review = None;
		}
		self.page = page;
		// What a question names is a place in the page's list: it does not outlive the page.
		self.ask = None;
		self.picking_theirs = false;
		self.picking_yours = false;
		self.input.scroll_reset(&Hit::Grid);
		self.input.scroll_reset(&Hit::List);
		self.input.blur();
		self.input.gone();
		self.filters_open = false;
	}

	/// Starts an empty deck in the builder, at the legend.
	pub fn new_draft(&mut self) {
		self.draft = Some(Draft {
			name: "New deck".into(),
			..Draft::default()
		});
		self.section = Section::Legend;
	}

	/// The clipboard's text came after Import or Paste: it goes into the dialog's text.
	/// True when it did.
	pub fn poll_import(&mut self) -> bool {
		let dialog = self.server_edit.is_some() || self.import_text.is_some();
		let open = dialog || self.focus() == Some(Field::Code);
		let Some(text) = self.import_wanted.poll(open) else {
			return false;
		};
		if let Some(edit) = &mut self.server_edit {
			edit.text = server_typed(&edit.text, &text);
		}
		// A pasted code replaces what was typed: it is the whole code.
		if !dialog {
			self.desk.code = self.desk.cleaned(&Act::Code, &text);
		}
		if let Some(list) = &mut self.import_text {
			if !list.is_empty() && !list.ends_with('\n') {
				list.push('\n');
			}
			list.push_str(&text.replace('\r', ""));
		}
		true
	}

	/// The dialog's list opens in the builder as a new deck, ready to check and save (unknown
	/// names or missing sections are said instead, and the dialog stays).
	pub fn import_list(&mut self, text: &str, catalog: &Catalog) {
		match arbiter_x_kernel_rift::library::parse_deck(text, &catalog.library) {
			Ok(list) => {
				let legend = catalog
					.pool()
					.get(&list.legend)
					.map_or("Imported".to_string(), |card| card.name.clone());
				self.draft = Some(Draft::from_list(&format!("{legend} import"), &list, None));
				// A list just imported is in no file yet: leaving it asks.
				self.draft_was = None;
				self.import_text = None;
				self.input.blur();
				self.section = Section::Main;
				self.go(Page::Builder);
				self.say("Imported: check it, then Save");
			}
			Err(error) => self.say(format!("Can't import this list: {error}")),
		}
	}

	pub fn say(&mut self, text: impl Into<String>) {
		let text = text.into();
		self.said = Some(text.clone());
		self.input.motion = self.motion();
		self.input.toast(text);
	}

	/// Moves the input's time on (a toast goes by): true when a frame is due for it.
	pub fn tick(&mut self) -> bool {
		self.input.motion = self.motion();
		self.input.tick()
	}

	/// The page's main grid (decks, the collection, the builder's cards), scrolled in design
	/// units: the input keeps it, by name.
	#[cfg(test)]
	pub fn grid(&self) -> std::rc::Rc<arbiter_x_kit::scroll::Scroll> {
		self.input.scroll_of(&Hit::Grid)
	}

	/// The deck's list (a deck's page, the builder's side).
	#[cfg(test)]
	pub fn list(&self) -> std::rc::Rc<arbiter_x_kit::scroll::Scroll> {
		self.input.scroll_of(&Hit::List)
	}

	/// The height of the pages' box: the canvas's height less the screen's own bars.
	pub fn height(&self) -> f32 {
		self.tall - self.pad.0 - self.pad.1
	}

	/// The pages' size classes: each page chooses its layout from them, not from a width
	/// of its own.
	pub fn classes(&self) -> Classes {
		Classes::of(self.width, self.height())
	}

	/// One column: an upright window (a phone, a tablet, a narrow window).
	pub fn upright(&self) -> bool {
		self.classes().width < SizeClass::Expanded
	}

	/// A phone's width: a row has no room for words beside its controls.
	pub fn phone(&self) -> bool {
		self.classes().width == SizeClass::Compact
	}

	/// The page's box: what its layout is cut from.
	fn screen(&self) -> Rect {
		Rect::from_wh(self.width, self.height())
	}

	/// The whole window in the pages' own coordinates (their box starts at 0): what a
	/// background fills, past the box.
	fn bleed(&self) -> Rect {
		self.frame.with_offset((0.0, -self.pad.0))
	}

	/// Draws the page in its box, below the screen's top bar (hits are kept in the box's
	/// coordinates: `App::front_point` turns the pointer's into them).
	pub fn draw(&self, canvas: &Canvas, painter: &Painter, catalog: &Catalog) {
		canvas.save();
		canvas.translate((0.0, self.pad.0));
		// A page that just came in fades in and rises a little (its background does not move:
		// it is the same behind every page).
		let t = arbiter_x_kit::anim::ease_out(self.page_in());
		self.draw_page(canvas, painter, catalog, t);
		canvas.restore();
	}

	fn draw_page(&self, canvas: &Canvas, painter: &Painter, catalog: &Catalog, come_in: f32) {
		self.input.begin();
		let screen = self.bleed();
		match self.hub_light() {
			Some(light) => ui::table(painter, canvas, screen, light),
			None => ui::background(painter, canvas, screen),
		}
		card_wall(canvas, painter, catalog, screen, self.drift());
		let embers = if self.upright() {
			theme::embers() / 2
		} else {
			theme::embers()
		};
		ui::embers(canvas, screen, self.ember_time(), embers);
		// The page coming in: faded in, rising a little (one layer, for its short time).
		let layered = come_in < 1.0;
		if layered {
			canvas.save_layer_alpha_f(screen, come_in);
			canvas.translate((0.0, 18.0 * (1.0 - come_in)));
		}
		match self.page {
			Page::Hub => self.draw_hub(canvas, painter, catalog),
			Page::Play => self.draw_play(canvas, painter, catalog),
			Page::Collection => self.draw_collection(canvas, painter, catalog),
			Page::Decks => self.draw_decks(canvas, painter, catalog),
			Page::Deck(index) => self.draw_deck(canvas, painter, catalog, index),
			Page::Builder => self.draw_builder(canvas, painter, catalog),
			Page::Settings => self.draw_settings(canvas, painter, catalog),
			Page::History => self.draw_history(canvas, painter),
			Page::About => self.draw_about(canvas, painter, catalog),
			Page::Report => self.draw_report(canvas, painter),
			Page::Statistics => self.draw_stats(canvas, painter, catalog),
			Page::Game => self.draw_game(canvas, painter, catalog),
		}
		if layered {
			canvas.restore();
		}
		if let Some(text) = &self.import_text {
			self.draw_import(canvas, painter, text);
		}
		if let Some(edit) = &self.server_edit {
			arbiter_x_kit_card::rooms::server(&self.ui(canvas, painter), edit, |act| match act {
				ServerAct::Agree => Hit::ServerAgree,
				ServerAct::Text => Hit::Field(Field::Server),
				ServerAct::Paste => Hit::ServerPaste,
				ServerAct::Use => Hit::ServerConfirm,
				ServerAct::Cancel => Hit::ServerCancel,
			});
		}
		if self.desk.dialog.is_some() {
			let ui = self.ui(canvas, painter);
			arbiter_x_kit_card::rooms::dialog(&ui, &self.desk, self.yours.is_some(), Hit::of);
		}
		if let Some(help) = self.help {
			self.draw_help(canvas, painter, help.title(), help.text());
		} else if let Some((title, text)) = &self.notice {
			self.draw_help(canvas, painter, title, text);
		}
		if let Some(ask) = self.ask {
			self.draw_ask(canvas, painter, catalog, ask);
		}
		// The card under the pointer, large.
		if let Some(Hit::Card(id) | Hit::Look(id) | Hit::Remove(_, id)) = self.input.hover()
			&& !self.input.touch
			&& let Some(card) = catalog.pool().get(id)
		{
			zoom(canvas, painter, card, self.input.pointer(), screen);
		}
		// What was said, and the tooltip of what the pointer rests on.
		// In the pages' box: not under the screen's own bars.
		let within = Rect::from_ltrb(screen.left, 0.0, screen.right, self.height());
		Host::overlay(&self.input, canvas, painter, within);
	}

	/// The help popup over the page: a title, the text and OK; a click anywhere closes it.
	fn draw_help(&self, canvas: &Canvas, painter: &Painter, title: &str, text: &str) {
		self.ui(canvas, painter).dialog(
			Dialog::new(title)
				.text(text)
				.button("OK", Style::Primary, Hit::CloseHelp)
				.anywhere(Hit::CloseHelp),
		);
	}

	/// The question before something is lost: what, and the two answers. The one that loses
	/// nothing is the lit one.
	fn draw_ask(&self, canvas: &Canvas, painter: &Painter, catalog: &Catalog, ask: Ask) {
		let (title, text, yes, no) = match ask {
			Ask::DropDeck => (
				"Leave without saving?",
				"The changes to this deck are not saved.".to_string(),
				"Leave",
				"Keep editing",
			),
			Ask::DeleteDeck(index) => (
				"Delete this deck?",
				match catalog.decks.get(index) {
					Some(deck) => format!("{} is removed for good.", deck.name),
					None => "It is removed for good.".to_string(),
				},
				"Delete",
				"Keep",
			),
			Ask::DeleteSave(_) => (
				"Remove this saved game?",
				"It cannot be taken up again.".to_string(),
				"Remove",
				"Keep",
			),
			Ask::DeleteGame(_) => (
				"Remove this game?",
				"It cannot be watched again.".to_string(),
				"Remove",
				"Keep",
			),
		};
		self.ui(canvas, painter).dialog(
			Dialog::new(title)
				.text(&text)
				.button(no, Style::Primary, Hit::AskNo)
				.button(yes, Style::Danger, Hit::AskYes),
		);
	}

	/// True for a builder whose deck differs from the one it opened with.
	pub fn unsaved(&self) -> bool {
		self.draft.is_some() && self.draft != self.draft_was
	}

	fn top_bar(&self, canvas: &Canvas, painter: &Painter, title: &str) -> Rect {
		self.ui(canvas, painter)
			.top_bar(self.screen(), title, Hit::Back)
	}
}

impl Default for Front {
	fn default() -> Self {
		Front::new()
	}
}

fn toggle<T: PartialEq>(list: &mut Vec<T>, item: T) {
	match list.iter().position(|other| *other == item) {
		Some(position) => {
			list.remove(position);
		}
		None => list.push(item),
	}
}

/// Where the zoom of `size` goes for a pointer at `at`.
pub fn zoom_place(at: Point, size: (f32, f32), bounds: Rect) -> Rect {
	let room = Rect::from_ltrb(
		bounds.left + 8.0,
		bounds.top + 8.0,
		bounds.right,
		bounds.bottom - 8.0,
	);
	let pointer = Rect::from_xywh(at.x, at.y, 0.0, 0.0);
	crate::cardkit::shown::beside(pointer, size, 40.0, room)
}

/// The large card next to the pointer.
pub fn zoom(canvas: &Canvas, painter: &Painter, card: &CardDef, at: Point, bounds: Rect) {
	zoom_live(canvas, painter, card, None, at, bounds);
}

/// The zoom of a card on the table: drawn as printed, so all of it reads, with its live Might
/// and states beside it (`paint::live_aside`).
pub fn zoom_live(
	canvas: &Canvas,
	painter: &Painter,
	card: &CardDef,
	live: Option<(&arbiter_x_kernel_rift::view::CardView, &paint::Marks)>,
	at: Point,
	bounds: Rect,
) -> Rect {
	let landscape = card.card_type == CardType::Battlefield;
	let size = if landscape {
		(440.0, 440.0 * CARD_RATIO)
	} else {
		(300.0, 300.0 / CARD_RATIO)
	};
	let rect = zoom_place(at, size, bounds);
	ui::shadow(canvas, paint::rounded(rect, 14.0), 16.0, 10.0, 0.7);
	paint::card_face(painter, canvas, rect, card, None, CardSize::Full);
	if let Some(view) = live {
		paint::live_aside(painter, canvas, rect, card, view, bounds);
	}
	rect
}

impl Front {
	/// The field that has the keyboard.
	pub fn focus(&self) -> Option<Field> {
		match self.input.focus() {
			Some(Hit::Field(field)) => Some(*field),
			_ => None,
		}
	}

	/// Gives the keyboard to a field, its caret at its end (none: to nothing).
	pub fn set_focus(&mut self, field: Option<Field>) {
		match field {
			Some(field) => self.input.set_focus(
				Hit::Field(field),
				if matches!(field, Field::DeckText | Field::Report) {
					Kind::Area
				} else {
					Kind::Field
				},
			),
			None => self.input.blur(),
		}
	}

	fn field_text_mut(&mut self, field: Field) -> Option<&mut String> {
		Some(match field {
			Field::Search => &mut self.filter.search,
			Field::DeckSearch => &mut self.deck_search,
			Field::DeckName => &mut self.draft.as_mut()?.name,
			Field::Server => &mut self.server_edit.as_mut().filter(|edit| edit.agreed)?.text,
			Field::DeckText => self.import_text.as_mut()?,
			Field::Nickname => &mut self.settings.nickname,
			Field::RoomChat if self.lobby.is_none() => return None,
			Field::Code | Field::RoomName | Field::RoomPass | Field::RoomChat => {
				self.desk.field(&field.act()?)?
			}
			Field::Report => &mut self.report.text,
		})
	}

	/// Hands the focused field's text to `change` with the input that keeps its caret; a
	/// changed text then takes the field's own rules (a code's letters, a name's length, an
	/// address's characters). What `change` answers comes back.
	fn edit_field<T>(
		&mut self,
		change: impl FnOnce(&mut Input<Hit>, &mut String) -> T,
	) -> Option<T> {
		let field = self.focus()?;
		let mut text = std::mem::take(self.field_text_mut(field)?);
		let before = text.clone();
		let answer = change(&mut self.input, &mut text);
		if text != before {
			text = self.as_taken(field, text);
		}
		// A code's boxes show no caret: it stays at the end.
		if field == Field::Code {
			Host::set_edit(&self.input, Edit::end(&text));
		}
		let changed = text != before;
		*self.field_text_mut(field)? = text;
		if changed && matches!(field, Field::Search | Field::DeckSearch) {
			self.input.scroll_reset(&Hit::Grid);
		}
		Some(answer)
	}

	/// A key that moves in the focused field or edits it (Ctrl+Z and Ctrl+Y too).
	pub fn edit_key(&mut self, key: EditKey, shift: bool) {
		self.edit_field(|input, text| input.edit_key(text, key, shift));
	}

	/// Tab: the keyboard goes to the next field drawn (the one before with `back`), around;
	/// on a dialog, among its own fields.
	pub fn tab(&mut self, back: bool) {
		if self.help.is_some() || self.notice.is_some() {
			return;
		}
		// The input goes through buttons too: the menus stop at fields only.
		let before = self.input.focus().cloned();
		let mut seen: Vec<Hit> = Vec::new();
		loop {
			self.input.key(Key::Tab { back });
			match self.input.focus().cloned() {
				Some(Hit::Field(_)) => return,
				Some(hit) if !seen.contains(&hit) => seen.push(hit),
				_ => break,
			}
		}
		// No field here: the keyboard stays where it was.
		match before {
			Some(Hit::Field(field)) => self.set_focus(Some(field)),
			_ => self.input.blur(),
		}
	}

	/// What the pointer looks like where it is: the text's over a field, a hand over what
	/// a click acts on.
	pub fn cursor(&self) -> arbiter_x_kit::hits::Cursor {
		use arbiter_x_kit::hits::Cursor;
		match self.input.hover() {
			// A dialog closes on a click anywhere on it: not a button to point at.
			Some(Hit::CloseHelp) => Cursor::Arrow,
			_ => self.input.cursor(),
		}
	}

	/// Up or Down in a text of several lines (answered where it is drawn).
	pub fn edit_step(&mut self, down: bool, shift: bool) {
		self.input.step(down, shift);
	}

	/// What is selected in the focused field, for the clipboard; with `cut` it leaves the
	/// field.
	pub fn copy(&mut self, cut: bool) -> Option<String> {
		self.edit_field(|input, text| input.copy(text, cut))?
	}
}

impl Front {
	/// What was typed in a field, as it takes it.
	fn as_taken(&self, field: Field, mut text: String) -> String {
		match field {
			Field::Server => return server_typed(&text, ""),
			Field::Nickname => {
				text = text
					.chars()
					.filter(|c| !c.is_control())
					.take(crate::riftbound::lan::NAME_MAX)
					.collect();
			}
			Field::DeckText => text.retain(|letter| letter != '\r'),
			Field::Report => {
				text = text
					.chars()
					.filter(|letter| *letter == '\n' || !letter.is_control())
					.take(arbiter_x_play::report::TEXT_MAX)
					.collect();
			}
			Field::Code | Field::RoomName | Field::RoomPass | Field::RoomChat => {
				if let Some(act) = field.act() {
					text = self.desk.cleaned(&act, &text);
				}
			}
			Field::Search | Field::DeckSearch | Field::DeckName => {
				text.retain(|letter| !letter.is_control());
			}
		}
		text
	}
}
