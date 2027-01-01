//! The client's state and behavior, independent of the window: screens, input in design units,
//! drawing onto any Skia canvas (window or offscreen PNG), tweens.

use std::sync::Arc;
use std::time::Duration;

use crate::platform::Instant;

use arbiter_x_kernel::{CardId, ObjectId, PlayerId};
use arbiter_x_kernel_rift::cards::CardType;
use arbiter_x_kernel_rift::{
	CardPool, Choice, Decision, GameSetup, Location, Mode, PlayAnswer, PlayDraft, PlayStep,
	TestOverrides,
};
use skia_safe::{Canvas, Color, Contains, Point, Rect};

use crate::cardkit::hold::{DRAG_START, Hold};

use crate::riftbound::board::{self, Action, Board, Element, HEIGHT, Key, Kind, Options};
use crate::riftbound::deckbuild::Catalog;
use crate::riftbound::front::{self, Front, FrontAction, Page};
use crate::riftbound::paint::{self, CardSize, CardStyle, Painter};
use crate::riftbound::session::{BotKind, Session, me, them};
use crate::ui::{self, State, Style};

mod actions;
pub(crate) mod aim;
mod assets;
mod cardmenu;
mod chainbox;
mod chat;
pub(crate) mod damage;
mod draw;
mod equip;
pub(crate) mod finish;
mod fx;
mod input;
mod kickoff;
mod network;
pub(crate) mod pause;
mod payment;
mod pile;
mod react;
mod replay;
mod report;
mod reveal;
mod save;
mod search;
mod send;
mod sideboard;
mod stats;
mod tooltip;
mod typing;
mod undo;

pub(crate) use chainbox::chain_aims;
pub(crate) use input::Modal;
use react::*;

pub use crate::riftbound::question::{Question, question_of};
#[cfg(all(test, feature = "test-cards"))]
pub use chat::ChatHit;
#[cfg(all(test, feature = "test-cards"))]
pub use pause::PauseButton;

/// How long the react popup waits before passing.
pub const REACT_TIME: Duration = Duration::from_secs(10);
/// How long the turn banner is drawn: its three phases (the card layer's), and a few frames
/// more so the last one drawn is the clear table (else its fade stops part way until the
/// next event).
const TURN_BANNER: Duration =
	crate::cardkit::banner::TIME.saturating_add(Duration::from_millis(50));
/// Above this line a dragged card has left the hand.
const HAND_TOP: f32 = 740.0;
/// A finger held still this long opens the card under it whole: the kit's long press, its
/// time and its reach.
pub use arbiter_x_kit::input::LONG_PRESS;
use arbiter_x_kit::input::LONG_REACH;

/// Cards and decks to play with.
pub enum Cards {
	Pack(Box<Catalog>),
	#[cfg(feature = "test-cards")]
	Test,
}

/// The screens around a game (hub, play, collection, decks, builder), or the game.
pub enum Screen {
	Front,
	Game,
}

/// One line of a popup: a label and the choices it sends, in order.
#[derive(Debug, Clone, Default)]
pub struct PopupItem {
	/// Rules text: its symbols are drawn.
	pub label: String,
	pub choices: Vec<Choice>,
	/// Why the row cannot be picked: it is dimmed and says so.
	pub note: Option<String>,
	/// An ability of a card of the board: picked, it is sent, or the card is held with that
	/// ability's targets lit.
	pub ability: Option<(ObjectId, u8)>,
	/// The card is picked up as a tap does (Tap to target), to move it.
	pub pickup: Option<Key>,
}

/// A popup listing several answers of one board element or drop.
pub type Popup = crate::cardkit::menu::Menu<PopupItem>;

/// What dropping a card on a place sends.
#[derive(Debug, Clone)]
pub struct Drops {
	/// The board element (`None`: anywhere on the board).
	pub key: Option<Key>,
	pub items: Vec<PopupItem>,
	/// A planned move: the unit goes there on Confirm (nothing is sent on the drop).
	pub plan: Option<Location>,
	/// A mulligan card: the drop sets it aside, or takes it back (nothing is sent).
	pub toggle: Option<ObjectId>,
	/// A gear played by this drop is then attached to this unit (`app/equip.rs`).
	pub equip: Option<ObjectId>,
}

/// Where a dragged card may be dropped, and what dropping it there sends.
pub type DropTarget = crate::cardkit::hold::Drop<Drops>;

/// A card held by the pointer: which one, and where it is and may go (`cardkit::hold`).
pub struct Drag {
	pub from: Key,
	pub card: CardId,
	pub hold: Hold<Drops>,
}

impl std::ops::Deref for Drag {
	type Target = Hold<Drops>;

	fn deref(&self) -> &Hold<Drops> {
		&self.hold
	}
}

impl std::ops::DerefMut for Drag {
	fn deref_mut(&mut self) -> &mut Hold<Drops> {
		&mut self.hold
	}
}

/// "React now?" when something is on the chain (the opponent's or yours) and the human could
/// add to it, or has Focus: a countdown passes for them, so there is never a wait for nothing.
/// Wait, or a touch elsewhere, stops it and drops it into the action bar; a click on it
/// stops it where it is, and a drag moves it.
pub struct React {
	pub since: Instant,
	pub card: CardId,
	pub ability: bool,
	/// You have Focus in a showdown at this battlefield (the card is the battlefield's).
	pub focus: Option<u8>,
	/// The top of the chain is yours (respond to your own spell or ability, or let it go).
	pub yours: bool,
	/// Wait, the popup or the table was pressed: no countdown, it stays until you act or
	/// pass.
	pub waiting: bool,
	/// When it began to wait: its ring spreads from then (`App::react_ring`).
	pub waits_since: Instant,
	/// Minimized to an icon in the action bar (and waiting).
	pub hidden: bool,
	/// How far from the middle of the table the player moved it (this offer only).
	pub moved: Point,
	/// What the chain's top item does, in words ("Deal 2 to a unit.").
	pub effect: Option<String>,
	/// The room `effect` takes in the popup (set when the popup is made).
	pub extra: f32,
	/// A showdown's Might, yours then theirs (`focus`).
	pub sides: Option<(u32, u32)>,
}

/// How long a minimized popup takes to fly to its icon.
pub const REACT_FLY: Duration = Duration::from_millis(320);

pub struct App {
	pub painter: Painter,
	pub cards: Cards,
	pub screen: Screen,
	pub front: Front,
	/// The canvas's size in design units: a table is `HEIGHT` tall, or what a window that
	/// would leave a bar bends it to (`board::SHORTEST`, `board::TALLEST`); a page's follows
	/// the window (`canvas`).
	pub width: f32,
	pub height: f32,
	/// Density-independent pixels per design unit (`Client::set_zoom`).
	pub zoom: f32,
	/// The whole window in design units (`set_frame`): backgrounds fill it.
	pub frame: Rect,
	/// What the screen's own bars cover at the top and bottom, in design units.
	pub safe: (f32, f32),
	/// The player's UI size (`Settings::ui_size`).
	pub ui_size: f32,
	pub session: Option<Session>,
	pub board: Option<Board>,
	built: u64,
	pub checked: Vec<ObjectId>,
	/// Your mulligan, confirmed while the other player still chooses theirs: sent as soon as
	/// you are asked (both choose at the same time).
	pub early_mulligan: Option<Vec<ObjectId>>,
	/// Moves planned by dragging units (ghosts until Confirm).
	pub plan: board::MovePlan,
	pub hover: Option<Key>,
	hover_point: Option<Point>,
	pressed: Option<Key>,
	pub popup: Option<Popup>,
	/// The listed answers (the question window's, or the list of every choice), scrolled:
	/// its place and size are the board's (`sync_list`).
	pub list: arbiter_x_kit::scroll::Scroll,
	/// The log line under the pointer (the lines drawn are hits of `panels`).
	log_hover: Option<usize>,
	/// The game log, kept at its newest line.
	pub(crate) log: arbiter_x_kit::scroll::Scroll,
	/// The heights of its lines.
	log_heights: arbiter_x_kit_card::log::Heights,
	/// The card under the pointer, zoomed beside it.
	pub detail: Option<(CardId, Option<arbiter_x_kernel_rift::view::CardView>)>,
	/// Small cards drawn this frame outside the board's elements (the chain's rows, the card
	/// beside the prompt): hovered they zoom, a right click or long press opens them.
	pub(crate) shown_cards: std::cell::RefCell<Vec<(Rect, CardId)>>,
	/// The card shown whole after a right click (`inspect.rs`), until a click or Esc.
	pub inspect: Option<crate::riftbound::inspect::Inspect>,
	/// A player's trash and banished cards, open over the table (`app/pile.rs`).
	pub pile: Option<PlayerId>,
	/// The cards gliding, the effects playing and the cards a flight is on its way to
	/// (`app/fx.rs`).
	stage: fx::Stage,
	/// Writes the running game after every change (`history::current_path`).
	autosave: crate::autosave::Autosave,
	/// A player's plate, bar and piles as they were, until the cards flying to or from them
	/// land.
	held_info: fx::HeldInfo,
	/// The card sheet's scroll on a phone (full screen, dragged; closed by its X or Back).
	pub sheet: arbiter_x_kit::scroll::Scroll,
	/// The button release after the click that closed the card sheet, ignored.
	swallow_release: bool,
	/// The end-of-game panel was clicked away (to look at the board).
	finish_hidden: bool,
	/// The pause menu is open over the table (Esc or Menu); the bot waits.
	pub pause: bool,
	/// Concede was pressed once in the pause menu: the next press concedes.
	pub concede_asked: bool,
	/// The pointer and the keyboard of the panels over the table that are drawn with the
	/// kit's widgets (`Panel`): what is lit, pressed, has the keyboard.
	pub(crate) panels: arbiter_x_kit::input::Input<pause::Panel>,
	/// The undo timeline is open over the table (`app/undo.rs`); the bot waits.
	pub undo_open: bool,
	/// Your undo waited for the other player's answer last frame (the answer closes the
	/// timeline).
	undo_waited: bool,
	/// The combat damage split being planned (`app/damage.rs`).
	damage_plan: std::cell::RefCell<Option<damage::DamagePlan>>,
	/// What the answer under the pointer would do (`app/aim.rs`), kept while it is the same.
	foreseen: std::cell::RefCell<aim::Foreseen>,
	/// The chat of a game on the local network is open, and the line being typed (its caret
	/// and its undo are the field's, in `panels`).
	pub chat_open: bool,
	pub chat_draft: String,
	/// The search over the names a question lists.
	pub ask_search: Option<search::AskSearch>,
	/// The press that is down began on a panel of the kit's widgets over a table that still
	/// plays (the chat, a payment, a damage split): nothing behind it follows the pointer.
	panel_held: bool,
	/// What the player did with the last reveal (`reveal.rs`).
	reveal_peek: Option<crate::cardkit::shown::Peek>,
	/// The press began on the strip of cards revealed: its release puts it away.
	reveal_held: bool,
	/// A game about to start: the dice for who goes first (`kickoff.rs`).
	pub kickoff: Option<kickoff::Kickoff>,
	/// The match the games are part of, when it is more than one game (`kickoff::Series`).
	pub series: Option<kickoff::Series>,
	/// The game being started is watched: bots play both seats (Bot v Bot).
	pub watch: bool,
	/// What the art worker was last asked to decode ahead: the hub's fan, then the game of
	/// this seed (`prefetch_art`).
	art_ahead: (bool, Option<u64>),
	/// When the app opened (`scenes_awaited`).
	opened: Instant,
	/// Fetches the card images an art pack only has the address of, made when first needed.
	#[cfg(not(target_arch = "wasm32"))]
	art_fetcher: Option<arbiter_x_play::fetch::Fetcher>,
	/// Where art packs are read (the player's installed packs last), to read them again after
	/// an install or a removal.
	pub art_places: Vec<std::path::PathBuf>,
	/// A game on the local network being set up (hosting, looking, connected).
	meeting: Option<arbiter_x_play_rift::meeting::Meeting>,
	/// Whether new games roll for who goes first (the real client; tests start at once).
	pub dice_roll: bool,
	/// The status line on screen and when it appeared (it fades out after `STATUS_TIME`).
	status_seen: Option<(String, Instant)>,
	/// The element under the pointer and since when (a hand card opens large after
	/// `HAND_ZOOM`).
	hover_since: Option<(Key, Instant)>,
	/// The button pressed since the pointer came on it: its tooltip stays away.
	tip_pressed: Option<Key>,
	/// A game in progress waiting aside while a finished one is watched.
	stashed: Option<Session>,
	/// The replay's timeline is being dragged (scrubbing).
	scrub: bool,
	/// This game's end was already kept in the history.
	saved_game: bool,
	/// The turn last seen (number and player), to announce a new one.
	seen_turn: Option<(u32, arbiter_x_kernel::PlayerId)>,
	/// "Your turn" / "Opponent's turn", shown a moment over the table when a turn starts.
	turn_banner: Option<(bool, Instant)>,
	/// The game waited for you in another player's turn at the last rebuild (its sound was
	/// asked).
	called: bool,
	/// The turn of yours whose beginning was called.
	called_turn: Option<u32>,
	/// The reaction popup was just minimized: its panel flies from this rect to its icon.
	pub react_fly: Option<(Rect, Instant)>,
	/// When the question on screen opened (its ring pulses once).
	pub asked: Option<Instant>,
	pub seed: u64,
	pub quit: bool,
	/// The player goes back to the choice of a game (`Client::next`).
	pub leaving: bool,
	pub animate: bool,
	/// List every legal choice on the right.
	pub tips: bool,
	/// Compact layout: the log is open over the board.
	pub log_open: bool,
	/// The question window is hidden to see the board (until the next question).
	pub ask_hidden: bool,
	/// End turn held down on a phone, and since when (it fires once held for `END_HOLD`).
	pub end_hold: Option<(Key, Instant)>,
	/// Something was moving at the last tick: once it stops, one more frame is drawn.
	moving: bool,
	/// Whether a game against a person waited for the player at the last tick, the call
	/// raised when it began to (`take_alert`), and when the last one was raised.
	your_move: bool,
	was_meeting: bool,
	alert: Option<crate::client::Alert>,
	alerted: Option<Instant>,
	pub drag: Option<Drag>,
	/// A card just dropped: its next place tweens from the drop point.
	dropped: Option<(CardId, Rect)>,
	/// A gear dropped on a unit and played, to attach once it stands (`app/equip.rs`).
	equip_after: Option<equip::EquipAfter>,
	pub react: Option<React>,
	react_grab: Option<Grab>,
	/// A phone's chain dialog is minimized; `chain_seen` is how long the chain was (a new item
	/// opens the dialog again).
	pub chain_hidden: bool,
	/// The cards playable from outside your hand are shown in the question window.
	pub elsewhere_open: bool,
	chain_seen: usize,
	/// How long the react popup waits (`None`: no popup).
	pub react_time: Option<Duration>,
	/// The window should fill the screen (the desktop host follows it).
	pub fullscreen: bool,
	/// The last press was a finger (no hover: no zoom under it, a held press reads the card).
	pub touch: bool,
	/// A finger is down: as on a phone, only what it pressed lights, and only while the finger
	/// is on it (sliding across other things lights none of them).
	finger_down: bool,
	/// A finger down and still, where and since when (`LONG_PRESS` opens the card under it).
	touch_hold: Option<(Point, Instant)>,
	/// A phone's hand scrolled sideways, and a press on it (a sideways drag scrolls it: where
	/// it started and the scroll then).
	pub hand_scroll: f32,
	/// The board card whose text the wheel scrolled, and the line it starts from.
	pub text_scroll: crate::cardkit::rules::Scrolled<ObjectId>,
	hand_press: Option<Point>,
	hand_drag: Option<(f32, f32)>,
}

impl App {
	#[cfg_attr(not(feature = "test-cards"), allow(irrefutable_let_patterns))]
	pub fn new(cards: Cards, seed: u64) -> App {
		let screen = match &cards {
			Cards::Pack(_) => Screen::Front,
			#[cfg(feature = "test-cards")]
			Cards::Test => Screen::Game,
		};
		let mut app = App {
			art_ahead: (false, None),
			opened: Instant::now(),
			#[cfg(not(target_arch = "wasm32"))]
			art_fetcher: None,
			art_places: Vec::new(),
			painter: Painter::new(),
			cards,
			screen,
			front: Front::new(),
			width: 1600.0,
			height: HEIGHT,
			zoom: 1.0,
			frame: Rect::from_xywh(0.0, 0.0, 1600.0, HEIGHT),
			safe: (0.0, 0.0),
			ui_size: 1.0,
			log_hover: None,
			log: arbiter_x_kit::scroll::Scroll::from_end(),
			log_heights: arbiter_x_kit_card::log::Heights::default(),
			session: None,
			board: None,
			built: 0,
			checked: Vec::new(),
			early_mulligan: None,
			plan: Vec::new(),
			hover: None,
			hover_point: None,
			pressed: None,
			popup: None,
			list: arbiter_x_kit::scroll::Scroll::default(),
			detail: None,
			shown_cards: Default::default(),
			inspect: None,
			pile: None,
			stage: fx::Stage::default(),
			autosave: crate::autosave::Autosave::new(),
			held_info: fx::HeldInfo::default(),
			sheet: arbiter_x_kit::scroll::Scroll::default(),
			swallow_release: false,
			finish_hidden: false,
			pause: false,
			concede_asked: false,
			panels: arbiter_x_kit::input::Input::default(),
			undo_open: false,
			undo_waited: false,
			damage_plan: Default::default(),
			foreseen: Default::default(),
			chat_open: false,
			chat_draft: String::new(),
			ask_search: None,
			panel_held: false,
			reveal_peek: None,
			reveal_held: false,
			kickoff: None,
			series: None,
			watch: false,
			meeting: None,
			dice_roll: false,
			status_seen: None,
			hover_since: None,
			tip_pressed: None,
			stashed: None,
			scrub: false,
			saved_game: false,
			seen_turn: None,
			turn_banner: None,
			called: false,
			called_turn: None,
			react_fly: None,
			asked: None,
			seed,
			quit: false,
			leaving: false,
			animate: true,
			tips: false,
			log_open: false,
			ask_hidden: false,
			end_hold: None,
			moving: false,
			your_move: false,
			was_meeting: false,
			alert: None,
			alerted: None,
			drag: None,
			dropped: None,
			equip_after: None,
			react: None,
			react_grab: None,
			chain_hidden: false,
			elsewhere_open: false,
			chain_seen: 0,
			react_time: Some(REACT_TIME),
			fullscreen: false,
			touch: false,
			finger_down: false,
			touch_hold: None,
			hand_scroll: 0.0,
			text_scroll: Default::default(),
			hand_press: None,
			hand_drag: None,
		};
		app.sync_unplayed();
		if let Cards::Pack(catalog) = &app.cards {
			app.front.settings = crate::riftbound::settings::Settings::load(&catalog.user_dir);
			app.front.bot = app.front.settings.level;
			app.front.best_of = app.front.settings.best_of;
			app.front.ban_list = app.front.settings.ban_list;
			// A game left running when the app closed: the hub offers to resume it.
			app.front.resumable = crate::platform::files::read(
				&crate::riftbound::history::current_path(&catalog.user_dir),
			)
			.is_some();
		}
		app.apply_settings();
		app
	}

	fn options(&self) -> Options {
		let (question, ask_header) = match &self.session {
			// Without a question, the window only says "Also possible" over its rows.
			Some(session) => match question_of(session) {
				Some(question) => {
					let widths = crate::riftbound::board::ask_widths(&self.layout());
					(
						true,
						widths.map(|width| self.ask_header_height(session, &question, width)),
					)
				}
				None => (false, [PLAIN_ASK_HEADER; 2]),
			},
			None => (false, [0.0; 2]),
		};
		Options {
			tips: self.tips,
			style_label: self.painter.style.label(),
			width: self.width,
			height: self.height,
			safe: self.safe,
			question,
			ask_header,
			ask_hidden: self.ask_hidden,
			hand_scroll: self.hand_scroll,
			mulligan_ready: self.early_mulligan.is_some(),
			chain_hidden: self.chain_hidden,
			react_hidden: self.react.as_ref().is_some_and(|react| react.hidden),
			reveal_hidden: self.reveal_hidden(),
			elsewhere_open: self.elsewhere_open,
			search: self.ask_search.as_ref().map(|search| search.text.clone()),
		}
	}

	/// Follows the window's shape: a new design width rebuilds the board.
	pub fn set_size(&mut self, width: f32, height: f32) {
		if (width - self.width).abs() < 0.5 && (height - self.height).abs() < 0.5 {
			return;
		}
		self.width = width;
		self.height = height;
		self.front.width = width;
		self.front.tall = height;
		self.frame = Rect::from_xywh(0.0, 0.0, width, height);
		self.front.frame = self.frame;
		self.clear_motion();
		self.drag = None;
		self.popup = None;
		self.rebuild();
	}

	/// True while a page is shown, not the table: its canvas follows the window.
	fn on_pages(&self) -> bool {
		matches!((&self.screen, &self.cards), (Screen::Front, Cards::Pack(_)))
			&& !self.scenes_awaited()
	}

	/// The canvas the screen shown now asks for: a page's at the player's UI size, the
	/// table's one height, scaled to fit.
	pub fn canvas(&self) -> crate::design::Canvas {
		if self.on_pages() {
			crate::design::pages(self.ui_size)
		} else {
			board::CANVAS
		}
	}

	pub fn set_zoom(&mut self, zoom: f32) {
		self.zoom = zoom;
		self.fit_text();
	}

	/// The text's own scale: what the canvas does not already give of the player's UI size.
	/// The table's canvas gives none of it (it scales to fit), and a page's only what the
	/// window allows; text is never made smaller than it was laid out for.
	fn fit_text(&mut self) {
		let most = self.ui_size.max(1.0);
		let scale = if self.on_pages() {
			(self.ui_size / self.zoom.max(0.01)).clamp(1.0, most)
		} else {
			most
		};
		// Steps of a twentieth: a window being resized does not make every text again.
		let scale = (scale * 20.0).round() / 20.0;
		if (self.painter.scale() - scale).abs() > f32::EPSILON {
			self.painter.set_scale(scale);
			self.painter.forget_faces();
			self.rebuild();
		}
	}

	/// What the window shows around the design area and what the screen's own bars cover, in
	/// design units: backgrounds fill `frame`, a phone's layout keeps out of `safe` (top,
	/// bottom). A desktop window is the design area itself.
	pub fn set_frame(&mut self, frame: Rect, safe: (f32, f32)) {
		let safe = ((safe.0 * 2.0).round() / 2.0, (safe.1 * 2.0).round() / 2.0);
		self.frame = frame;
		self.front.frame = frame;
		self.front.pad = safe;
		if safe != self.safe {
			self.safe = safe;
			self.clear_motion();
			self.drag = None;
			self.popup = None;
			self.rebuild();
		}
	}

	/// The board's geometry for the current width.
	pub fn layout(&self) -> board::Layout {
		board::layout(self.width, self.height, self.safe)
	}

	fn rebuild(&mut self) {
		if let Some(session) = &self.session {
			self.board = Some(Board::build(
				session,
				&self.checked,
				&self.plan,
				&self.options(),
			));
		}
		self.sync_list();
	}

	/// The list's scroll takes the board's list: where it is and how tall its rows are
	/// together (no frame is needed for a drag or the wheel to find it).
	fn sync_list(&self) {
		match &self.board {
			Some(board) if board.list_rows() > 0 => {
				self.list.set_extent(board.list_area, board.list_height());
			}
			_ => self.list.hide(),
		}
	}

	/// Hands the painter the cards the engine does not fully play (their faces get a warning
	/// sign) and the banned ones (a band in the menus), after the packs were read.
	fn sync_unplayed(&mut self) {
		let unplayed = match &self.cards {
			Cards::Pack(catalog) => catalog
				.statuses
				.iter()
				.filter(|(_, status)| **status != arbiter_x_kernel_rift::pack::Status::Implemented)
				.map(|(id, status)| (id.clone(), *status))
				.collect(),
			#[cfg(feature = "test-cards")]
			Cards::Test => Default::default(),
		};
		self.painter.set_unplayed(unplayed);
		let banned = match &self.cards {
			Cards::Pack(catalog) => catalog
				.pool()
				.iter()
				.filter(|card| catalog.pack.banned.holds(&card.name))
				.map(|card| card.id.clone())
				.collect(),
			#[cfg(feature = "test-cards")]
			Cards::Test => Default::default(),
		};
		self.painter.set_banned(banned);
	}

	pub(crate) fn pool(&self) -> Arc<CardPool> {
		match &self.cards {
			Cards::Pack(catalog) => catalog.pack.pool.clone(),
			#[cfg(feature = "test-cards")]
			Cards::Test => Arc::new(CardPool::test_pool()),
		}
	}

	/// Starts a game: two pack decks (by index), or the test decks.
	pub fn start(&mut self, decks: Option<(usize, usize)>, bot: BotKind) -> Result<(), String> {
		let (setup, names) = match (&self.cards, decks) {
			(Cards::Pack(catalog), Some((yours, theirs))) => {
				let list = |index: usize| {
					let deck = catalog.decks.get(index).ok_or("no such deck")?;
					match (&deck.list, &deck.problem) {
						(Some(list), None) => Ok(list.clone()),
						(_, problem) => Err(format!(
							"{}: {}",
							deck.label,
							problem.as_deref().unwrap_or("unreadable")
						)),
					}
				};
				(
					GameSetup {
						ask_single: vec![arbiter_x_kernel::PlayerId(0)],
						mode: Mode::Duel,
						decks: vec![list(yours)?, list(theirs)?],
						overrides: TestOverrides::default(),
					},
					[
						catalog.decks[yours].label.clone(),
						catalog.decks[theirs].label.clone(),
					],
				)
			}
			#[cfg(feature = "test-cards")]
			_ => (
				GameSetup {
					ask_single: vec![arbiter_x_kernel::PlayerId(0)],
					mode: Mode::Duel,
					decks: vec![
						arbiter_x_kernel_rift::mixed_test_deck(),
						arbiter_x_kernel_rift::mixed_test_deck(),
					],
					overrides: TestOverrides {
						skip_deck_validation: true,
						..Default::default()
					},
				},
				["test deck".to_string(), "test deck".to_string()],
			),
			#[cfg(not(feature = "test-cards"))]
			_ => return Err("pick two decks".into()),
		};
		self.stashed = None;
		self.series = kickoff::Series::of(self.front.best_of);
		self.begin(setup, names, bot, self.seed)
	}

	/// A game of the test deck with other battlefields (tests).
	#[cfg(all(test, feature = "test-cards"))]
	pub fn start_at(&mut self, battlefields: [&str; 3]) -> Result<(), String> {
		let mut deck = arbiter_x_kernel_rift::mixed_test_deck();
		deck.battlefields = battlefields.iter().map(|id| CardId::new(*id)).collect();
		let setup = GameSetup {
			ask_single: vec![arbiter_x_kernel::PlayerId(0)],
			mode: Mode::Duel,
			decks: vec![deck.clone(), deck],
			overrides: TestOverrides {
				skip_deck_validation: true,
				..Default::default()
			},
		};
		let names = ["test deck".to_string(), "test deck".to_string()];
		self.stashed = None;
		self.begin(setup, names, BotKind::Tactical, self.seed)
	}

	/// Puts a session on the table (a new game, or a finished one to watch).
	pub(crate) fn enter(&mut self, session: Session) {
		// The game on the table, left for this one, goes to History.
		if self.session.is_some() {
			self.keep_unfinished();
		}
		crate::riftbound::session::set_seat(session.seat);
		crate::riftbound::session::set_opponent(&session.opponent_name);
		self.chat_open = false;
		self.chat_draft.clear();
		// A game taken up already ended (a match between two games) was kept when it ended.
		self.saved_game = session.replay.is_none() && session.over();
		self.session = Some(session);
		self.scrub = false;
		self.pause = false;
		self.seen_turn = None;
		self.log = arbiter_x_kit::scroll::Scroll::from_end();
		self.screen = Screen::Game;
		self.finish_hidden = false;
		self.apply_settings();
		self.front.resumable = true;
		self.board = None;
		self.built = 0;
		self.clear_motion();
		self.checked.clear();
		self.popup = None;
		self.drag = None;
		self.react = None;
		self.refresh();
	}

	/// Rebuilds the board after an engine change, starting tweens for cards that moved.
	pub fn refresh(&mut self) {
		let Some(session) = &self.session else {
			return;
		};
		if self.board.is_some() && session.revision == self.built {
			return;
		}
		// The events since the last rebuild play as effects (not while scrubbing a replay).
		let (animate, scrub) = (self.animate, self.scrub);
		let fx_events = match self.session.as_mut() {
			Some(session) if animate && !scrub => std::mem::take(&mut session.fresh),
			Some(session) => {
				session.fresh.clear();
				Vec::new()
			}
			None => Vec::new(),
		};
		self.sync_search();
		let Some(session) = &self.session else {
			return;
		};
		// The cards a text may name: every card of this game.
		let state = session.game.state();
		let mut named = std::collections::HashSet::new();
		self.painter.set_names(
			state
				.objects
				.iter()
				.filter(|object| named.insert(&object.card))
				.filter_map(|object| session.pool.get(&object.card))
				.collect(),
		);
		if self.built != session.revision {
			self.ask_hidden = false;
			self.checked.clear();
			self.plan.clear();
			self.popup = None;
			self.drag = None;
		}
		let next = Board::build(session, &self.checked, &self.plan, &self.options());
		if let Some(previous) = &self.board
			&& self.animate
			&& !self.scrub
		{
			let old = self.stage.drawn(
				previous
					.elements
					.iter()
					.filter(|element| matches!(element.key, Key::Object(_) | Key::Hidden(..)))
					.map(|element| {
						(
							element.key,
							element.rect,
							element.card_view().map(|view| view.card.clone()),
						)
					}),
			);
			let new: Vec<(Key, Rect, Option<CardId>)> = next
				.elements
				.iter()
				.filter(|element| matches!(element.key, Key::Object(_) | Key::Hidden(..)))
				.map(|element| {
					(
						element.key,
						element.rect,
						element.card_view().map(|view| view.card.clone()),
					)
				})
				.collect();
			self.stage.change(&old, &new, self.dropped.take());
		}
		let changed = self.built != session.revision;
		self.built = session.revision;
		// A new turn: announce whose it is (not the first one: the mulligan is on screen).
		let turn = (next.view.turn, next.view.turn_player);
		if self.seen_turn.is_some_and(|seen| seen != turn) && self.animate && !self.scrub {
			self.turn_banner = Some((turn.1 == me(), Instant::now()));
		}
		self.seen_turn = Some(turn);
		let built_with = (
			self.chain_hidden,
			self.react.as_ref().is_some_and(|react| react.hidden),
		);
		// A popup to react that was not there before this change.
		let mut fresh_react = false;
		if changed {
			let old = self.react.take();
			self.react = self.react_time.and_then(|_| react_for(session, &next));
			let width = 520.0f32.min(self.layout().play.width() - 16.0) - 190.0;
			if let Some(react) = &mut self.react
				&& let Some(effect) = &react.effect
			{
				let size = crate::theme::TEXT_NOTE;
				react.extra = self
					.painter
					.rules(effect, width, size, crate::theme::ink_muted())
					.0
					.height()
					.min(3.0 * size * 1.45)
					+ 8.0;
			}
			// The same offer after a change (a payment, a pick): it keeps waiting or hidden,
			// and its place.
			fresh_react = self.react.is_some();
			if let (Some(new), Some(old)) = (&mut self.react, old)
				&& new.card == old.card
				&& new.focus == old.focus
			{
				new.waiting = old.waiting;
				new.waits_since = old.waits_since;
				new.hidden = old.hidden;
				new.moved = old.moved;
				new.since = old.since;
				fresh_react = false;
			}
			let chain = next.view.chain.len();
			if chain > self.chain_seen || chain == 0 {
				self.chain_hidden = false;
			}
			self.chain_seen = chain;
			self.asked = (self.animate && question_of(session).is_some()).then(Instant::now);
		}
		// The game waits for you after another player acted: a soft sound, once a wait in
		// their turn, once when your turn begins (not for each play of your own turn), and
		// when a popup to react opens, in your turn too.
		let waits = session.human_turn() && !session.passed_for_you() && !self.scrub;
		let theirs = next.view.turn_player != me();
		let called = waits && theirs;
		let begins = waits && !theirs && self.called_turn != Some(next.view.turn);
		if (called && !self.called) || begins || (fresh_react && !self.scrub) {
			arbiter_x_kit::sound::play(crate::sound::ASKED);
			// The chime of a game against a person does not ring over it. With the sound
			// off nothing was heard, and that game's own call (a blink, a notification) is
			// left to come.
			if arbiter_x_kit::sound::level() > 0 {
				self.alerted = Some(Instant::now());
				if let Some(alert) = &mut self.alert {
					alert.sound = false;
				}
			}
		}
		self.called = called;
		if waits && !theirs {
			self.called_turn = Some(next.view.turn);
		}
		let finished = changed
			&& !self.saved_game
			&& session.replay.is_none()
			&& matches!(
				session.game.pending(),
				arbiter_x_kernel::Pending::GameOver { .. }
			);
		if changed {
			self.save_running();
		}
		self.send_saved();
		let old = self.board.take();
		self.add_fx(&fx_events, old.as_ref(), &next);
		self.board = Some(next);
		// The bar's icons follow what is minimized now.
		if built_with
			!= (
				self.chain_hidden,
				self.react.as_ref().is_some_and(|react| react.hidden),
			) {
			self.rebuild();
		}
		if finished {
			if let (Some(series), Some(session)) = (&mut self.series, &self.session)
				&& let arbiter_x_kernel::Pending::GameOver { winner } = session.game.pending()
			{
				series.record(*winner, &session.setup.overrides.battlefields);
			}
			self.keep_game();
			// With the match as it now stands.
			self.save_running();
		}
		self.sync_list();
		if changed {
			self.equip_waiting();
		}
	}

	/// Pretends the pointer has rested on its element for `HAND_ZOOM` already (tests).
	#[cfg(all(test, feature = "test-cards"))]
	pub fn rest_pointer(&mut self) {
		if let Some((_, since)) = &mut self.hover_since
			&& let Some(earlier) = since.checked_sub(HAND_ZOOM + Duration::from_millis(400))
		{
			*since = earlier;
		}
	}

	/// Only slow ambient motion is left (a menu's drifting card wall): drawn at a lower rate.
	/// Only slow motion is left, which a lower frame rate shows as well: a menu's drifting
	/// wall, or on the table the time left to react or the ring of a popup that waits, while
	/// nothing else moves.
	pub fn ambient_only(&self) -> bool {
		if let Screen::Front = self.screen {
			return self.inspect.is_none() && self.front.ambient_only();
		}
		self.react_moves() && !self.moving()
	}

	pub fn animating(&self) -> bool {
		if let Screen::Front = self.screen {
			return self.front.animating();
		}
		self.react_moves() || self.moving()
	}

	/// The time left to react is running, or the popup that waits calls the player.
	fn react_moves(&self) -> bool {
		self.react
			.as_ref()
			.is_some_and(|react| !react.waiting || self.animate)
	}

	/// Something on the table moves at the full frame rate.
	fn moving(&self) -> bool {
		self.kickoff.as_ref().is_some_and(kickoff::Kickoff::moving)
			|| self.chat_bubble().is_some()
			|| self.revealing()
			|| self.stage.animating()
			|| self
				.react_fly
				.is_some_and(|(_, since)| since.elapsed() < REACT_FLY)
			|| self.status_seen.as_ref().is_some_and(|(_, since)| {
				// Its first frames (it may appear between two draws), then its fade.
				let shown = since.elapsed();
				shown < Duration::from_millis(100) || shown + STATUS_FADE >= STATUS_TIME
			})
			|| self.session.as_ref().is_some_and(Session::holding_step)
			|| self
				.hover_since
				.is_some_and(|(_, since)| since.elapsed() < HAND_ZOOM + Duration::from_millis(200))
			|| self.log.animating()
			|| self.log.dragging()
			|| self.list.animating()
			|| self.list.dragging()
			|| self
				.turn_banner
				.is_some_and(|(_, since)| since.elapsed() < TURN_BANNER)
			|| self
				.asked
				.is_some_and(|since| since.elapsed() < QUESTION_PULSE)
			|| self.drag.as_ref().is_some_and(|drag| drag.active)
			|| self.popup.as_ref().is_some_and(Popup::opening)
			|| (self.kit_shown() && self.panels.animating())
			|| self.end_hold.is_some()
			|| self.touch_hold.is_some()
			|| (self.inspect.is_some() && (self.sheet.animating() || self.sheet.dragging()))
	}

	/// A choice held until its save is written goes to the other player (`Session::saves_first`).
	fn send_saved(&mut self) {
		let holding = self
			.session
			.as_ref()
			.and_then(|session| session.link.as_ref())
			.is_some_and(crate::riftbound::lan::Link::holding);
		if !holding {
			return;
		}
		self.autosave.flush();
		if let Some(link) = self
			.session
			.as_mut()
			.and_then(|session| session.link.as_mut())
		{
			link.release();
		}
	}

	/// Nothing glides, plays or waits any more: the places it was drawn at are gone (a new
	/// size, a new game).
	pub(crate) fn clear_motion(&mut self) {
		self.stage.clear();
		self.held_info.clear();
	}

	fn drawn_rect(&self, element: &Element) -> Rect {
		let rect = match &self.board {
			Some(board) => board.shown_rect(element, self.list.offset()),
			None => element.rect,
		};
		self.stage.rect(element.key, rect)
	}

	/// Bot moves, auto-pass and the react countdown; true when something changed, or when the
	/// last motion just ended: its last frame was drawn a moment before the end (a card still
	/// waiting for its flight, a tween short of its place), so the table at rest is drawn once.
	pub fn tick(&mut self) -> bool {
		self.fit_text();
		// Never in place of the step: images coming one after another must not hold the game.
		let art = self.prefetch_art();
		if let Some(session) = &mut self.session {
			session.saves_first = true;
		}
		self.send_saved();
		if let Some(why) = self.autosave.failure() {
			self.set_status(&format!("The game is not saved: {why}"));
		}
		// A panel that opened by itself (the game's end, the other player's question) leaves
		// nothing lit or held behind it.
		let mut quieted = self.modal().is_some() && self.quiet_behind();
		let kit = self.kit_shown();
		quieted |= kit && self.panels.tick();
		// A panel that closed leaves the keyboard with nothing: Return at the next one
		// must not press what Tab came to in this one.
		if !self.panel_shown() && self.table_field().is_none() && self.panels.focus().is_some() {
			self.panels.blur();
		}
		self.table_focus();
		// Nor a button lit or held: the next panel opens with nothing under the pointer
		// until it moves.
		if !kit {
			self.panels.gone();
			self.panels.cancel_press();
		}
		// A dialog that opens over a page: what the pointer rested on behind it is no longer
		// lit (the dialog's own buttons light as the pointer moves).
		let dialog = self.front.dialog_open();
		if dialog && !std::mem::replace(&mut self.front.dialog_was, dialog) {
			self.front.input.gone();
			quieted = true;
		}
		self.front.dialog_was = dialog;
		let said = self.front.tick();
		let counted = self.stats_tick();
		let peeked = self.follow_reveal();
		let changed = self.step() || peeked || art || quieted || said || counted;
		self.watch_your_move();
		let moving = self.animating();
		let ended = self.moving && !moving;
		self.moving = moving;
		changed || ended
	}

	/// Raises a call when a game against a person begins to wait for the player: the other
	/// player joined, or made their move. Not twice within `ALERT_GAP`: priority passed back
	/// and forth must not ring every time.
	fn watch_your_move(&mut self) {
		const ALERT_GAP: Duration = Duration::from_secs(2);
		let mine = matches!(self.screen, Screen::Game)
			&& self
				.session
				.as_ref()
				.is_some_and(|session| session.on_lan && session.human_turn());
		// The other player came: the game begins (its first questions may not be a move yet).
		let meeting = self.meeting.is_some();
		let met = self.was_meeting
			&& !meeting
			&& (self.kickoff.is_some()
				|| self.session.as_ref().is_some_and(|session| session.on_lan));
		self.was_meeting = meeting;
		let began = met || (mine && !self.your_move);
		self.your_move = mine;
		let alerts = self.front.settings.alerts;
		if !began
			|| alerts == crate::riftbound::settings::Alerts::Off
			|| self.alerted.is_some_and(|at| at.elapsed() < ALERT_GAP)
		{
			return;
		}
		self.alerted = Some(Instant::now());
		self.alert = Some(crate::client::Alert {
			sound: alerts == crate::riftbound::settings::Alerts::Sound,
		});
	}

	/// The call raised since the last time it was asked for.
	pub fn take_alert(&mut self) -> Option<crate::client::Alert> {
		self.alert.take()
	}

	/// Whether a call may come: a game against a person is on or being met, calls not off.
	pub fn alerts_wanted(&self) -> bool {
		self.front.settings.alerts != crate::riftbound::settings::Alerts::Off
			&& (self.meeting.is_some()
				|| self.session.as_ref().is_some_and(|session| session.on_lan))
	}

	fn step(&mut self) -> bool {
		self.prune_fx();
		// A deck list asked for by Import may come from the clipboard (or a paste) later.
		if self.front.poll_import() {
			return true;
		}
		if self.send_early_mulligan() {
			return true;
		}
		if self.pack_work() {
			return true;
		}
		if self.rooms_tick() || self.poll_game_import() || self.report_tick() {
			return true;
		}
		if self.meeting.is_some() && self.meeting_tick() {
			return true;
		}
		if let Some((point, since)) = self.touch_hold
			&& since.elapsed() >= LONG_PRESS
		{
			self.touch_hold = None;
			self.long_press(point.x, point.y);
			return true;
		}
		// End turn held long enough on a phone: sent without waiting for the finger to lift;
		// slid off, it is let go.
		if let Some((key, since)) = self.end_hold {
			if self.pressed != Some(key) || self.hover != Some(key) {
				self.end_hold = None;
			} else if since.elapsed() >= END_HOLD
				&& let Key::End(index) = key
			{
				self.end_hold = None;
				self.pressed = None;
				self.swallow_release = true;
				self.choose(index, false);
				return true;
			}
		}
		if self.chat_open
			&& let Some(session) = &mut self.session
		{
			session.chat.read();
		}
		if self.kickoff.is_some() {
			return self.kickoff_tick();
		}
		if let Some(session) = &mut self.session {
			match (&session.status, &self.status_seen) {
				(Some(text), Some((seen, since))) if text == seen => {
					if since.elapsed() >= STATUS_TIME {
						session.status = None;
						self.status_seen = None;
						return true;
					}
				}
				(Some(text), _) => self.status_seen = Some((text.clone(), Instant::now())),
				(None, _) => self.status_seen = None,
			}
		}
		self.undo_tick();
		if self.pause || self.undo_open {
			// A game with someone goes on under the menu and the timeline: the link is kept
			// (a cut is seen, the seat taken again) and what they say is heard, the answer to
			// an undo asked from the timeline first.
			let heard = self.session.as_mut().is_some_and(Session::link_tick);
			if heard {
				self.refresh();
			}
			return heard;
		}
		// Reading a card (the sheet open, or a finger held to open it) stops the countdown.
		// So does a card's menu, or a card held.
		if (self.inspect.is_some()
			|| self.touch_hold.is_some()
			|| self.popup.is_some()
			|| self.drag.is_some())
			&& let Some(react) = &mut self.react
		{
			react.since = Instant::now();
		}
		if let (Some(react), Some(limit)) = (&self.react, self.react_time)
			&& !react.waiting
			&& react.since.elapsed() >= limit
		{
			self.react = None;
			self.drag = None;
			self.popup = None;
			if self.legal_has(&Choice::Pass) {
				self.send(Choice::Pass);
			}
			return true;
		}
		let hold = if self.replaying() {
			self.scrub
		} else {
			self.stage.moves.animating() || self.popup.is_some() || self.drag.is_some()
		};
		let moved = self
			.session
			.as_mut()
			.is_some_and(|session| session.tick(hold));
		if moved {
			self.refresh();
		}
		moved
	}

	// ==================
	// MARK: Input
	// ==================

	/// Whether a choice is legal on the board shown (tests).
	#[cfg(all(test, feature = "test-cards"))]
	pub fn legal_has_public(&self, choice: &Choice) -> bool {
		self.legal_has(choice)
	}

	fn legal_has(&self, choice: &Choice) -> bool {
		self.board
			.as_ref()
			.is_some_and(|board| board.legal.contains(choice))
	}

	fn front_action(&mut self, action: FrontAction) {
		match action {
			FrontAction::None => {}
			FrontAction::Inspect(card) => {
				self.inspect = Some(crate::riftbound::inspect::Inspect { card, live: None });
				self.sheet.reset();
			}
			FrontAction::Quit => self.quit = true,
			FrontAction::Games => self.leaving = true,
			FrontAction::Resume => {
				if self.session.is_none() {
					self.resume_saved();
				} else if let Some(session) = &self.session {
					crate::riftbound::session::set_seat(session.seat);
					crate::riftbound::session::set_opponent(&session.opponent_name);
					self.screen = Screen::Game;
					self.board = None;
					self.refresh();
				}
			}
			FrontAction::Settings => {
				self.apply_settings();
				self.save_settings();
			}
			FrontAction::Watch(index) => self.watch(index),
			FrontAction::Game(index) => self.open_game(index),
			FrontAction::WatchAt(at) => self.watch_game(at),
			FrontAction::Review => self.review_game(),
			FrontAction::LoadSave(index) => self.load_save(index),
			FrontAction::DeleteSave(index) => self.delete_save(index),
			FrontAction::InviteSave(index) => self.invite_to_save(index),
			FrontAction::ExportGame { saved, index } => self.export_game(saved, index),
			FrontAction::Host { yours, net } => self.host_lan(yours, net),
			FrontAction::Join { yours, code, net } => self.join_lan(yours, code, net),
			FrontAction::CancelLan => {
				self.cancel_lan();
				self.save_settings();
			}
			FrontAction::HostRoom { yours, room } => self.host_room(yours, room),
			FrontAction::JoinRoom { yours, code, pass } => self.join_room(yours, code, pass),
			FrontAction::OpenReport => self.open_report(),
			FrontAction::SendReport => self.send_report(),
			FrontAction::LobbySay(text) => self.lobby_say(text),
			FrontAction::LobbyStart => self.lobby_start(),
			FrontAction::Start {
				yours,
				theirs,
				bot,
				watch,
			} => {
				self.seed = self.seed.wrapping_add(1);
				self.watch = watch;
				if let Err(error) = self.start(Some((yours, theirs)), bot) {
					self.front.say(error);
				}
			}
		}
	}

	/// The whole screen in design units.
	pub fn screen_rect(&self) -> Rect {
		Rect::from_ltrb(0.0, self.safe.0, self.width, self.height - self.safe.1)
	}

	/// A point in the window's design units, in the front pages' box (`Front::pad`).
	fn front_point(&self, x: f32, y: f32) -> Point {
		Point::new(x, y - self.front.pad.0)
	}

	/// The card sheet fills the screen and scrolls (a phone).
	pub fn sheet_full(&self) -> bool {
		crate::riftbound::inspect::full(self.width, self.height)
	}

	/// Applies the Settings page's choices to the table, the bot and the window.
	pub fn apply_settings(&mut self) {
		self.switch_packs();
		let settings = self.front.settings.clone();
		self.switch_art();
		self.painter.style = settings.card_style;
		self.tips = settings.tips;
		self.animate = settings.animations;
		arbiter_x_kit::sound::set_level(settings.volume);
		crate::sound::set_away_only(settings.sound_away);
		self.react_time = settings.react_time();
		self.fullscreen = settings.fullscreen;
		if let Some(session) = &mut self.session {
			session.bot_delay = settings.bot_speed.delay();
			session.stops = settings.stops;
		}
		self.ui_size = settings.ui_size.scale();
		self.fit_text();
		self.rebuild();
	}

	/// Keeps the settings beside the player's decks (no pack: not kept).
	#[cfg_attr(not(feature = "test-cards"), allow(irrefutable_let_patterns))]
	pub fn save_settings(&mut self) {
		if let Cards::Pack(catalog) = &self.cards
			&& let Err(error) = self.front.settings.save(&catalog.user_dir)
		{
			self.front.say(format!("Settings not saved: {error}"));
		}
	}

	/// A card's definition, from the pack (or the game's pool with the test cards).
	pub fn card_def(&self, card: &CardId) -> Option<arbiter_x_kernel_rift::cards::CardDef> {
		match &self.cards {
			Cards::Pack(catalog) => catalog.pool().get(card).cloned(),
			#[cfg(feature = "test-cards")]
			Cards::Test => self.session.as_ref()?.pool.get(card).cloned(),
		}
	}

	/// What the card sheet shows beside the card: its status in the pack and, in play, who
	/// controls it and what it is attached to.
	#[cfg_attr(not(feature = "test-cards"), allow(irrefutable_let_patterns))]
	pub fn inspect_facts(
		&self,
		inspect: &crate::riftbound::inspect::Inspect,
	) -> crate::riftbound::inspect::Facts {
		let mut facts = crate::riftbound::inspect::Facts::default();
		if let Cards::Pack(catalog) = &self.cards {
			facts.status = Some(catalog.status(&inspect.card));
		}
		let (Some(live), Some(session), Some(board)) = (&inspect.live, &self.session, &self.board)
		else {
			return facts;
		};
		let name = |card: &CardId| {
			session
				.pool
				.get(card)
				.map_or_else(|| card.0.to_string(), |def| def.name.clone())
		};
		facts.yours = live.controller == me();
		facts.attached_to = live
			.attached_to
			.and_then(|unit| board.view.find(unit))
			.map(|unit| name(&unit.card));
		facts.attachments = board
			.view
			.players
			.values()
			.flat_map(|player| [&player.base].into_iter())
			.chain(board.view.battlefields.iter().map(|field| &field.units))
			.flat_map(|zone| zone.cards.iter())
			.filter(|card| card.attached_to == Some(live.id))
			.map(|card| name(&card.card))
			.collect();
		facts.copy_of = live.copy_of.as_ref().map(name);
		// Might from other cards (public: auras and Equipment are on the table).
		let state = session.game.state();
		if live.id.0 < state.objects.len() as u32 {
			facts.might_from = arbiter_x_kernel_rift::might_sources(&session.pool, state, live.id)
				.into_iter()
				.map(|(source, amount)| {
					let label = if source == live.id {
						if state.object(source).empowered {
							"Empowered".to_string()
						} else {
							"its own ability".to_string()
						}
					} else {
						let object = state.object(source);
						let field = state
							.battlefields
							.iter()
							.any(|field| field.object == source);
						let card = name(&object.card);
						if field {
							format!("{card} (battlefield)")
						} else {
							card
						}
					};
					(label, amount)
				})
				.collect();
		}
		facts.in_showdown = state.showdown.is_some();
		if live.cost.is_some()
			&& let Some((_, _, sources)) =
				arbiter_x_kernel_rift::cost_now(&session.pool, state, live.id)
		{
			facts.cost_from = sources
				.into_iter()
				.map(|source| match source {
					arbiter_x_kernel_rift::CostSource::Card(source) => {
						name(&state.object(source).card)
					}
					arbiter_x_kernel_rift::CostSource::Next => {
						"your next card costs less".to_string()
					}
					arbiter_x_kernel_rift::CostSource::Own => "its own text".to_string(),
				})
				.collect();
		}
		facts
	}
}

const HEIGHT_STATUS: f32 = 730.0;

/// The first step of a play with more than one answer, after the single-answer steps the engine
/// answers by itself, and the draft so far (where a unit goes when nothing is asked).
fn preview(session: &Session, card: ObjectId) -> (Option<(PlayStep, Vec<PlayAnswer>)>, PlayDraft) {
	let pool = &session.pool;
	let state = session.game.state();
	let mut draft = PlayDraft::new(me(), card);
	for _ in 0..24 {
		match draft.answers(pool, state) {
			Some((_, answers)) if answers.len() == 1 => {
				draft = draft.answered(pool, state, answers[0].clone());
			}
			Some((step, answers)) if !answers.is_empty() => return (Some((step, answers)), draft),
			_ => break,
		}
	}
	(None, draft)
}

/// How long a status line ("Drag it: …", "Undone.") stays, and how long it takes to fade.
pub const STATUS_TIME: Duration = Duration::from_millis(3200);
/// How long a hand card is pointed at before it opens large.
pub const HAND_ZOOM: Duration = Duration::from_millis(600);
pub const STATUS_FADE: Duration = Duration::from_millis(500);
/// How long a phone's End turn is held before the turn ends.
pub const END_HOLD: Duration = Duration::from_millis(1000);

/// How long a new question's ring takes to pulse once.
pub const QUESTION_PULSE: Duration = Duration::from_millis(700);

/// The question window's header when no question waits but choices are listed.
pub const PLAIN_ASK_HEADER: f32 = 44.0;
