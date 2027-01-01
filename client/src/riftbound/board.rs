//! The board as a list of elements, built from the human's `GameView` and legal choices after
//! each engine change. Every legal choice gets an anchor: a card, a place or a player on the
//! board when it names one that is shown, else a button (in a choice panel over the board, or in
//! the tips list, where every choice is listed). The layout follows the window's width.

use std::collections::{BTreeMap, HashMap};

use arbiter_x_kernel::{CardId, ObjectId, PlayerId};
use arbiter_x_kernel_rift::cards::{CardDef, CardPool, CardType};
use arbiter_x_kernel_rift::view::{CardView, ZoneView};
use arbiter_x_kernel_rift::{Choice, Decision, GameView, Location};
use skia_safe::{Contains, Point, Rect};

use crate::cardkit::hand::{even_row, fit_row, row};
pub use crate::design::{COMPACT_WIDTH, HEIGHT, is_compact};

/// The tallest canvas the table takes: past it, the window keeps its background above and
/// below (a window as tall as it is wide gets 1152 units at the least width).
pub const TALLEST: f32 = 1200.0;
/// The shortest canvas the wide table is laid out for (a window wider than the widest
/// table: a short wide one, a phone on its side): the battlefields and the hand give up
/// their spare room, so the table is shown larger.
pub const SHORTEST: f32 = 780.0;
/// A phone on its side: a window lower than `LOW_BELOW` density-independent pixels gets
/// the wide table packed for its height, so everything on it is larger: a canvas
/// `LOW_HEIGHT` units tall and between `LOW_WIDTH`'s two ends wide. The opponent's hand is
/// only the number on their plate, each player's piles stand at the end of their base,
/// your hand shows its upper part and the right rail's panels are closer.
pub const LOW_BELOW: f32 = 520.0;
pub const LOW_HEIGHT: f32 = 600.0;
pub const LOW_WIDTH: (f32, f32) = (1100.0, 1800.0);

/// True for a canvas too short for the wide table, or for a wide page's card sheet.
pub fn is_low(height: f32) -> bool {
	height < SHORTEST - 0.5
}

/// The table's canvas: a table's height, bent where a bar would stand, and the low layout.
pub const CANVAS: crate::design::Canvas =
	crate::design::table(SHORTEST, TALLEST).low(LOW_BELOW, LOW_HEIGHT, LOW_WIDTH);
use crate::riftbound::session::{Session, me, them};
use crate::theme;

mod build;
pub mod subject;

pub use subject::{Moved, Subject};

/// Width over height of a portrait card.
pub const CARD_RATIO: f32 = 0.716;
/// An attached Equipment's size, as a share of its unit's, and how far each one after the
/// first sits from the one before.
const GEAR_SCALE: f32 = 0.44;
const GEAR_STEP: f32 = 0.5;

/// Stable identity of an element across rebuilds (for hover and tweens).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Key {
	Object(ObjectId),
	/// A hidden card: owner, zone kind, position.
	Hidden(PlayerId, u8, usize),
	Place(Location),
	Hero(PlayerId),
	/// A button of the choice panel or the tips list (index into the legal list).
	Action(usize),
	/// A closing button (end turn, pass, confirm, cancel): index into the legal list.
	End(usize),
	Confirm,
	/// The panel behind the choice buttons.
	Panel,
	/// The card being played or the source of the question, shown in the left column.
	Stage,
	Tips,
	Style,
	Menu,
	/// Takes back your last decision (and the bot's moves after it).
	Undo,
	/// Plays again what Undo took back.
	Redo,
	/// Opens the timeline of decisions (go back or forward several at once).
	History,
	/// Sends the planned moves.
	MoveGo,
	/// Drops the planned moves.
	MoveClear,
	/// Hides the question window, or shows it again.
	AskToggle,
	/// Sends the picks held (select, then confirm).
	BatchGo,
	/// A phone's Log button: the log over the table.
	Log,
	/// Drops the picks held.
	BatchCancel,
	/// An icon of the action bar: something minimized, shown again by a tap.
	BarIcon(BarIcon),
	/// One of a player's piles, where a card flies from: 0 the Main Deck, 1 the trash, 2
	/// the runes. No element has this key: it names the pile's spot (`app/fx.rs`).
	Pile(PlayerId, u8),
	/// A player's piles beside their base.
	Piles(PlayerId),
}

/// What an action bar icon brings back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BarIcon {
	/// The question window, hidden to see the table.
	Question,
	/// A phone's chain dialog (with how many items are on the chain).
	Chain,
	/// The reaction popup, minimized while you wait.
	React,
	/// The cards revealed, put away.
	Reveal,
	/// Cards you may play from outside your hand (a trash, banished, a permit), with their
	/// count: a tap shows them as cards in the question window.
	Elsewhere,
}

/// What clicking an element does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
	None,
	/// Indexes into the legal list: one is sent, several open a popup.
	Choices(Vec<usize>),
	/// Mulligan: tick or untick a hand card.
	Toggle(ObjectId),
	/// Mulligan: send the ticked cards.
	ConfirmMulligan,
	ToggleTips,
	ToggleStyle,
	OpenMenu,
	Undo,
	Redo,
	History,
	/// A card used by dragging it (play, Hide, an ability, a move): a click only says so.
	Drag,
	/// Sends the planned moves.
	ConfirmMoves,
	/// Drops the planned moves.
	ClearMoves,
	/// Hides the question window, or shows it again.
	ToggleAsk,
	/// Shows a phone's chain dialog again.
	ShowChain,
	/// Shows the reaction popup again.
	ShowReact,
	/// Shows the cards revealed again.
	ShowReveal,
	/// Shows the cards playable from outside your hand, or hides them again.
	ToggleElsewhere,
	/// Sends the picks held.
	ConfirmBatch,
	/// Drops the picks held.
	CancelBatch,
	/// Takes back a pick (index into `Session::marks`).
	Unpick(usize),
	/// Opens this player's trash and banished cards.
	OpenPile(PlayerId),
	/// Opens a phone's game log over the board (a tap on a player's bar).
	ToggleLog,
}

impl Action {
	/// A tap that only opens something to look at (a trash, the log): never an answer, so
	/// it gets no accent and stays under the cards on top of it.
	pub fn only_shows(&self) -> bool {
		matches!(self, Action::OpenPile(_) | Action::ToggleLog)
	}
}

/// Moves planned by dragging units, sent together by Confirm: each unit and where it goes.
pub type MovePlan = Vec<(ObjectId, Location)>;

/// Choices a card makes by being dragged, never by a click: playing it, hiding it, using one of
/// its abilities. Clicks on a card only answer questions (a target, a discard, a pick).
pub fn by_drag(choice: &Choice) -> bool {
	matches!(
		choice,
		Choice::Play { .. } | Choice::Hide { .. } | Choice::Activate { .. }
	)
}

#[derive(Debug, Clone)]
pub enum Kind {
	Card {
		view: CardView,
	},
	Back,
	Place {
		title: String,
		controller: Option<PlayerId>,
		contested: bool,
		fight: bool,
	},
	Hero(HeroInfo),
	/// A player's piles beside their base: Main Deck, trash (its top card) and runes.
	Piles(HeroInfo),
	Button {
		label: String,
		primary: bool,
	},
	Panel {
		title: String,
	},
}

/// What the board is built with besides the game.
pub struct Options {
	/// List every legal choice.
	pub tips: bool,
	pub style_label: &'static str,
	/// The canvas's width and height (`HEIGHT`, or what a window bends it to: `SHORTEST`,
	/// `TALLEST`).
	pub width: f32,
	pub height: f32,
	/// The screen's own bars at the top and bottom, in design units (`layout`).
	pub safe: (f32, f32),
	/// A question waits for the human (not a plain turn, reaction or move).
	pub question: bool,
	/// The height of the question window's header at each of `ask_widths` (the question,
	/// measured by the app).
	pub ask_header: [f32; 2],
	/// The human hid the question window to see the board.
	pub ask_hidden: bool,
	/// How far a phone's hand is scrolled sideways (when it is wider than the screen).
	pub hand_scroll: f32,
	/// Your mulligan is chosen and waits for the other player's (`App::early_mulligan`).
	pub mulligan_ready: bool,
	/// A phone's chain dialog is minimized (its icon waits in the action bar).
	pub chain_hidden: bool,
	/// The reaction popup is minimized (its icon waits in the action bar).
	pub react_hidden: bool,
	/// The cards revealed are put away (their icon waits in the action bar).
	pub reveal_hidden: bool,
	/// The cards playable from outside your hand are shown (else an icon waits in the bar).
	pub elsewhere_open: bool,
	/// What is typed in the search of a long list of names, when the question has one.
	pub search: Option<String>,
}

/// The question window: the question on top, its answers under it, its buttons at the bottom.
#[derive(Debug, Clone, Copy)]
pub struct Ask {
	pub rect: Rect,
	pub header: Rect,
	/// The search over a long list of names, under the header.
	pub search: Option<Rect>,
	/// Nothing on the table answers it (the hand may, as in the mulligan): drawn as the
	/// reaction popup is, in the middle of the table with an emblem on its top edge.
	pub popup: bool,
}

/// How far a popup-style question window's content sits below its top edge (the emblem).
pub const POPUP_EMBLEM_ROOM: f32 = 18.0;

/// The widest the question window is.
pub const ASK_WIDEST: f32 = 600.0;

/// A narrower question window, for a wide table where the widest would cover an answer.
const ASK_NARROW: f32 = 430.0;

/// The question window's widths in a layout, the one it has when it can first.
pub fn ask_widths(geometry: &Layout) -> [f32; 2] {
	let play = geometry.play.width();
	if geometry.compact {
		[play - 16.0; 2]
	} else {
		[ASK_WIDEST, ASK_NARROW].map(|width| width.min(play - 40.0))
	}
}

/// A row of cards of one player in one place: where a card added there would go.
#[derive(Debug, Clone)]
pub struct Lane {
	pub location: Location,
	pub player: PlayerId,
	pub area: Rect,
	pub widths: Vec<f32>,
	pub card_w: f32,
	pub card_h: f32,
	/// The gap between its cards.
	pub gap: f32,
	/// Cards wrap onto more rows (a phone's battlefield column).
	pub flow: bool,
}

/// A phone's battlefield column: the height of its header (name, then control).
pub const COLUMN_HEAD: f32 = 38.0;

impl Lane {
	/// Where one more card would be drawn in this lane.
	pub fn next_slot(&self) -> Rect {
		let mut widths = self.widths.clone();
		widths.push(self.card_w);
		let slots = if self.flow {
			arbiter_x_kit::layout::wrap_centered(self.area, &widths, self.card_h, self.gap)
		} else {
			row(self.area, &widths, self.card_h, self.gap)
		};
		let slot = slots.last().copied().unwrap_or(self.area);
		Rect::from_xywh(slot.left, slot.top, self.card_w, self.card_h)
	}
}

#[derive(Debug, Clone)]
pub struct HeroInfo {
	pub player: PlayerId,
	pub points: u32,
	pub victory: u32,
	pub hand: usize,
	pub deck: usize,
	pub trash: usize,
	pub runes_ready: usize,
	pub runes: usize,
	pub rune_domains: Vec<(arbiter_x_kernel_rift::cards::Domain, usize)>,
	/// Each rune in play: its card, its domain, and whether it is exhausted. Ready ones first.
	pub rune_cards: Vec<(CardId, Option<arbiter_x_kernel_rift::cards::Domain>, bool)>,
	pub xp: u32,
	/// This player went first.
	pub first: bool,
	/// Cards left in the Rune Deck.
	pub rune_deck: usize,
	/// The card on top of the trash (the last one put there).
	pub trash_top: Option<CardId>,
	/// The rune pool, short: "2E 1F" (Energy, then Power by domain initial); empty when bare.
	pub pool: Vec<PoolPart>,
}

/// Where the piles of `Kind::Piles` are in its rect: the Main Deck, the trash, the runes. A
/// phone's column beside the base has them as rows, top to bottom. A wide window's side column
/// has the deck and the trash as two cards side by side (the runes are on the player's plate:
/// the third is the whole rect), against the table: at the top of your column, at the bottom
/// of the opponent's, which runs off the top of the screen.
pub fn pile_spots(rect: Rect) -> [Rect; 3] {
	if rect.width() < crate::riftbound::sizes::SIDE_W {
		let row = rect.height() / 3.0;
		return [0.0, 1.0, 2.0]
			.map(|index| Rect::from_xywh(rect.left, rect.top + row * index, rect.width(), row));
	}
	let (w, h) = (
		crate::cardkit::sizes::CARD_SMALL_W,
		crate::cardkit::sizes::CARD_SMALL_H,
	);
	let top = if rect.top <= 0.0 {
		rect.bottom - h
	} else {
		rect.top
	};
	let [deck, trash] = side_slots(rect.left);
	[
		Rect::from_xywh(deck, top, w, h),
		Rect::from_xywh(trash, top, w, h),
		rect,
	]
}

/// The left edges of the two cards of a side column that starts at `left`.
fn side_slots(left: f32) -> [f32; 2] {
	let first = left
		+ (crate::riftbound::sizes::SIDE_W
			- 2.0 * crate::cardkit::sizes::CARD_SMALL_W
			- crate::riftbound::sizes::SIDE_GAP)
			/ 2.0;
	[
		first,
		first + crate::cardkit::sizes::CARD_SMALL_W + crate::riftbound::sizes::SIDE_GAP,
	]
}

#[derive(Debug, Clone)]
pub struct Element {
	pub key: Key,
	pub rect: Rect,
	pub kind: Kind,
	pub action: Action,
}

impl Element {
	pub fn actionable(&self) -> bool {
		self.action != Action::None
	}

	/// Whether a pointer at `point` is on this element, shown in `rect`. A wide window's
	/// piles answer on the trash only (what a click opens), with its count and its name.
	fn touched(&self, rect: Rect, point: Point) -> bool {
		if !rect.contains(point) {
			return false;
		}
		match self.kind {
			Kind::Piles(_) if rect.width() >= crate::riftbound::sizes::SIDE_W => {
				let trash = pile_spots(rect)[1];
				Rect::from_ltrb(trash.left, trash.top, trash.right, trash.bottom + 34.0)
					.contains(point)
			}
			_ => true,
		}
	}

	/// A button of the tips list or the question window's answers (scrolled with the list).
	pub fn listed(&self) -> bool {
		matches!(self.key, Key::Action(_))
	}

	/// An element the question window may hold: its answers and buttons.
	pub fn in_ask(&self) -> bool {
		matches!(
			self.key,
			Key::Action(_)
				| Key::End(_)
				| Key::Confirm
				| Key::AskToggle
				| Key::BatchGo
				| Key::BatchCancel
		)
	}

	pub fn card_view(&self) -> Option<&CardView> {
		match &self.kind {
			Kind::Card { view, .. } => Some(view),
			_ => None,
		}
	}

	/// A place or a panel: cards and buttons drawn on it come first for clicks.
	fn container(&self) -> bool {
		matches!(
			self.kind,
			Kind::Place { .. } | Kind::Panel { .. } | Kind::Hero(_)
		)
	}
}

/// The question being answered and what it is about: shown in the left column.
#[derive(Debug, Clone)]
pub struct Stage {
	pub question: String,
	/// The stage card's rect, when the source card is known.
	pub card: Option<Rect>,
	/// Targets chosen so far (arrows from the stage card).
	pub chosen: Vec<ObjectId>,
	/// The question has answers on the board (an aim arrow follows the pointer over them).
	pub aims: bool,
}

/// The built board: elements in drawing order, and where each choice is anchored.
pub struct Board {
	pub elements: Vec<Element>,
	pub view: GameView,
	pub legal: Vec<Choice>,
	pub labels: Vec<String>,
	/// Choice index -> the board element it names (not the list button).
	pub anchors: BTreeMap<usize, Key>,
	/// The list area, and its row height.
	pub list_area: Rect,
	pub list_row: f32,
	/// Where a card added to a place would go, per player.
	pub lanes: Vec<Lane>,
	/// The place of each unit shown in a base or at a battlefield.
	pub located: HashMap<ObjectId, Location>,
	/// The board area (drops of untargeted cards).
	pub area: Rect,
	pub stage: Option<Stage>,
	/// The question window, when it is open (clicks inside it reach only its own elements).
	pub ask: Option<Ask>,
	pub layout: Layout,
	/// The moves planned by dragging, kept only while each can still be made; their units
	/// stand as ghosts where they go.
	pub plan: MovePlan,
	/// Where each of your units could go on a Standard Move now.
	pub reach: HashMap<ObjectId, Vec<Location>>,
	/// Your hand's cards, left to right (drawn as a fan on the desktop).
	pub hand: Vec<Key>,
	/// Whether Undo has a decision of yours to go back to, and Redo something to play again.
	pub can_undo: bool,
	/// How many cards you may play from outside your hand now (`BarIcon::Elsewhere`).
	pub elsewhere: usize,
	pub can_redo: bool,
	/// The picks held so far (select, then confirm): the element and its order (from 0).
	pub picked: Vec<(Key, usize)>,
	/// What the cards picked are for, where it is not to be a target ("Shown off", "Cost").
	pub roles: Vec<(Key, &'static str)>,
	/// What the question is about, beside its source and its answers (`board/subject.rs`).
	pub subjects: Vec<Subject>,
	/// Where the units of the spell being played go.
	pub moved: Vec<Moved>,
	/// Whose each listed card is, when a question lists cards of both players (`answer_sides`).
	pub sides: Vec<(Key, bool)>,
	/// How far a phone's hand can scroll sideways (0: it fits).
	pub hand_scroll_max: f32,
}

/// The board place a choice names, if any.
fn anchor_of(choice: &Choice) -> Option<Key> {
	Some(match choice {
		Choice::Play { card } => Key::Object(*card),
		Choice::Target { unit } | Choice::SelectMover { unit } | Choice::AssignTo { unit } => {
			Key::Object(*unit)
		}
		Choice::PutTrigger { source, .. }
		| Choice::Replacement { source }
		| Choice::Activate { source, .. } => Key::Object(*source),
		Choice::Take { card } | Choice::Discard { card } | Choice::Hide { card, .. } => {
			Key::Object(*card)
		}
		Choice::Destination { to } | Choice::StartMove { to } => Key::Place(*to),
		Choice::ChooseFight { battlefield } => Key::Place(Location::Battlefield(*battlefield)),
		Choice::Player { player } => Key::Hero(*player),
		_ => return None,
	})
}

/// The board place a pick is marked at: an ability used on a target, at the target.
fn mark_of(choice: &Choice) -> Option<Key> {
	match choice {
		Choice::Activate {
			target: Some(target),
			..
		} => Some(Key::Object(*target)),
		_ => anchor_of(choice),
	}
}

/// Choices made by dragging a unit, not by clicking (moves).
pub fn drag_only(choice: &Choice) -> bool {
	matches!(
		choice,
		Choice::StartMove { .. } | Choice::SelectMover { .. }
	)
}

pub fn is_closing(choice: &Choice) -> bool {
	matches!(
		choice,
		Choice::EndTurn
			| Choice::Pass
			| Choice::CancelMove
			| Choice::CancelPlay
			| Choice::ConfirmMove
	)
}

fn hero_info(view: &GameView, player: PlayerId, session: &Session) -> HeroInfo {
	let state = &view.players[&player.to_string()];
	let runes: Vec<&CardView> = state
		.base
		.cards
		.iter()
		.filter(|card| is_type(session, card, CardType::Rune))
		.collect();
	let mut domains: BTreeMap<arbiter_x_kernel_rift::cards::Domain, usize> = BTreeMap::new();
	for rune in &runes {
		if let Some(def) = session.pool.get(&rune.card)
			&& let Some(domain) = def.domains.first()
		{
			*domains.entry(*domain).or_default() += 1;
		}
	}
	// The legend's domains show even before a rune of them is out (the deck's colors).
	for legend in &state.legend.cards {
		if let Some(def) = session.pool.get(&legend.card) {
			for domain in &def.domains {
				domains.entry(*domain).or_default();
			}
		}
	}
	let mut rune_cards: Vec<_> = runes
		.iter()
		.map(|rune| {
			let domain = session
				.pool
				.get(&rune.card)
				.and_then(|def| def.domains.first().copied());
			(rune.card.clone(), domain, rune.exhausted)
		})
		.collect();
	rune_cards.sort_by_key(|(_, domain, exhausted)| (*exhausted, *domain));
	HeroInfo {
		player,
		points: state.points,
		victory: view.victory_score,
		hand: state.hand.count,
		deck: state.main_deck.count,
		trash: state.trash.count,
		runes_ready: runes.iter().filter(|rune| !rune.exhausted).count(),
		runes: runes.len(),
		rune_domains: domains.into_iter().collect(),
		rune_cards,
		xp: state.xp,
		first: session.first_player == Some(player),
		rune_deck: state.rune_deck.count,
		trash_top: state.trash.cards.last().map(|card| card.card.clone()),
		pool: pool_parts(&state.rune_pool),
	}
}

/// One kind of resource in a rune pool, as its chip says it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PoolPart {
	pub amount: u32,
	pub what: Resource,
	/// What it pays for only: "spells", "gear".
	pub only: Option<&'static str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resource {
	Energy,
	/// Power of this domain, or of any.
	Power(Option<arbiter_x_kernel_rift::cards::Domain>),
}

/// What is in a rune pool: what pays for anything, then what has a use only.
pub fn pool_parts(pool: &arbiter_x_kernel_rift::state::RunePool) -> Vec<PoolPart> {
	let domains = pool
		.power
		.iter()
		.map(|(domain, amount)| (*amount, Resource::Power(Some(*domain)), None));
	std::iter::once((pool.energy, Resource::Energy, None))
		.chain(domains)
		.chain([
			(pool.any, Resource::Power(None), None),
			(pool.spell_energy, Resource::Energy, Some("spells")),
			(pool.spell_any, Resource::Power(None), Some("spells")),
			(pool.gear_any, Resource::Power(None), Some("gear")),
			(
				pool.unit_gear_any,
				Resource::Power(None),
				Some("units, gear"),
			),
			(pool.unit_energy, Resource::Energy, Some("units")),
			(pool.showdown_energy, Resource::Energy, Some("showdown")),
		])
		.filter(|(amount, ..)| *amount > 0)
		.map(|(amount, what, only)| PoolPart { amount, what, only })
		.collect()
}

fn is_type(session: &Session, card: &CardView, kind: CardType) -> bool {
	session
		.pool
		.get(&card.card)
		.is_some_and(|def| def.card_type == kind)
}

/// The card a view shows the face of: the one it is a copy of, else its own.
pub fn face_of<'a>(pool: &'a CardPool, view: &CardView) -> Option<&'a CardDef> {
	pool.get(view.copy_of.as_ref().unwrap_or(&view.card))
}

/// Whose each card answer of the question window is (true: yours), when both players have
/// some; empty when they are all of one player's.
fn answer_sides(elements: &[Element], view: &GameView) -> Vec<(Key, bool)> {
	let (you, seat) = (me().to_string(), me());
	let sides: Vec<(Key, bool)> = elements
		.iter()
		.filter(|element| matches!(element.key, Key::Action(_)))
		.filter_map(|element| Some((element.key, element.card_view()?)))
		.map(|(key, card)| {
			// A trash holds its owner's cards, whoever controlled them last.
			let holder = view.players.iter().find(|(_, player)| {
				[&player.trash, &player.hand, &player.banishment]
					.iter()
					.any(|zone| zone.cards.iter().any(|held| held.id == card.id))
			});
			let yours = holder.map_or(card.controller == seat, |(player, _)| *player == you);
			(key, yours)
		})
		.collect();
	// Yours alone need no word.
	if sides.iter().any(|(_, yours)| !*yours) {
		sides
	} else {
		Vec::new()
	}
}

/// The width kept at the left of each battlefield side for its Might total.
pub fn might_column(compact: bool) -> f32 {
	if compact { 34.0 } else { 46.0 }
}

/// Height of a facedown card in a phone battlefield's right column.
const FACEDOWN_H: f32 = 40.0;

/// The width a battlefield keeps on its right edge for facedown cards: on a wide mat until a
/// row without any needs it (`Builder::lane`); on a phone only while it holds some.
fn facedown_reserve(compact: bool, count: usize) -> f32 {
	match (compact, count) {
		(false, _) => 52.0,
		(true, 0) => 0.0,
		(true, _) => FACEDOWN_H * CARD_RATIO + 6.0,
	}
}

/// Board geometry, in design units, for a design width.
#[derive(Debug, Clone, Copy)]
pub struct Layout {
	pub left: Rect,
	pub play: Rect,
	pub strip: Rect,
	pub log: Rect,
	pub menu: Rect,
	pub prompt: Rect,
	pub end: Rect,
	/// The action bar: a phone's band between the table and the hand (the prompt, the
	/// buttons, the icons); the right rail on a wide window.
	pub bar: Rect,
	/// Where the action bar's icons line up, right to left.
	pub icons: Rect,
	/// End turn when it is not the main action; Pass beside it.
	pub end_turn: Rect,
	pub pass: Rect,
	pub cancel: Rect,
	/// The right rail's turn panel, the Undo button under it and the chain panel (desktop).
	pub turn: Rect,
	pub undo: Rect,
	pub chain: Rect,
	/// The left rail's player plates: opponent, you (desktop).
	pub plates: [Rect; 2],
	/// A wide window's side columns (opponent, you): the legend and the champion at the right
	/// end of the base, the deck and the trash at the right end of the hand.
	pub side: [Rect; 2],
	pub piles: [Rect; 2],
	pub tips: Rect,
	/// The one-column layout of a narrow window: the players are bars at the top and bottom,
	/// the log opens over the board and the stage's question is the prompt.
	pub compact: bool,
	/// The wide table packed for a low window (a phone on its side): a phone's piles, a
	/// straight hand, closer panels.
	pub low: bool,
	/// Where the two sides of the table meet (the glow of whose turn it is stops there).
	pub middle: f32,
	/// Compact layout: the players' bars (opponent, you).
	pub bars: [Rect; 2],
	/// Bases and battlefields: their base, the battlefields, your base (top, bottom).
	pub their_base: (f32, f32),
	pub fields: (f32, f32),
	pub your_base: (f32, f32),
	/// The opponent's hand and yours.
	pub their_hand: Rect,
	pub hand: Rect,
	/// The size of a hand card.
	pub hand_card: (f32, f32),
}

/// `safe` is what the screen's own bars and cutout cover at the top and bottom, in design
/// units: a phone's layout keeps its controls out of it (its bars' backgrounds run under it).
pub fn layout(width: f32, height: f32, safe: (f32, f32)) -> Layout {
	// What the window gives past a table's height: the battlefields take half of it, each
	// base a quarter; the hand and the rails' ends stay at the bottom.
	// What a wide window takes back: five sixths from the battlefields, the rest from the hand.
	let low = is_low(height);
	let extra = (height - HEIGHT).clamp(SHORTEST - HEIGHT, TALLEST - HEIGHT);
	if is_compact(width) {
		return compact_layout(width, extra.max(0.0), safe);
	}
	let tall = if low { LOW_HEIGHT } else { HEIGHT + extra };
	let (base_extra, field_extra) = if low {
		(-5.5, -116.5)
	} else if extra < 0.0 {
		(0.0, extra * 5.0 / 6.0)
	} else {
		(extra / 4.0, extra / 2.0)
	};
	// Three columns (theme "Midnight gold"): the players and the log on the left rail, the
	// table, the turn, chain, prompt and actions on the right rail.
	let rail = (width * 0.156).clamp(200.0, crate::riftbound::sizes::RAIL_W);
	let pad = crate::riftbound::sizes::RAIL_PADDING;
	let left = Rect::from_xywh(0.0, 0.0, rail, tall);
	let strip = Rect::from_xywh(width - rail, 0.0, rail, tall);
	let play = Rect::from_ltrb(rail, 0.0, width - rail, tall);
	let x0 = strip.left + pad;
	let inner_w = rail - pad * 2.0;
	let bottom = tall - pad;
	// End turn stands alone at the very bottom, in red, apart from every other button.
	let end_turn = Rect::from_xywh(x0, bottom - theme::BUTTON_H, inner_w, theme::BUTTON_H);
	let pass = Rect::from_xywh(
		x0,
		end_turn.top - if low { 10.0 } else { 34.0 } - theme::BUTTON_SECONDARY_H,
		inner_w,
		theme::BUTTON_SECONDARY_H,
	);
	let cancel = Rect::from_xywh(
		x0,
		pass.top - 8.0 - theme::BUTTON_H,
		inner_w,
		theme::BUTTON_H,
	);
	let end = Rect::from_xywh(
		x0,
		cancel.top - 8.0 - theme::BUTTON_PRIMARY_H,
		inner_w,
		theme::BUTTON_PRIMARY_H,
	);
	// A low table's rail: the panels closer and shorter, so the chain keeps two rows.
	let (gap, prompt_h, turn_h) = if low {
		(8.0, 64.0, 78.0)
	} else {
		(12.0, 100.0, 100.0)
	};
	let prompt = Rect::from_xywh(x0, end.top - gap - prompt_h, inner_w, prompt_h);
	let turn = Rect::from_xywh(x0, pad + 30.0 + gap, inner_w, turn_h);
	let undo = Rect::from_xywh(x0, turn.bottom + 8.0, inner_w, 30.0);
	let chain = Rect::from_ltrb(x0, undo.bottom + gap, x0 + inner_w, prompt.top - gap);
	let plates = [
		// Both as tall: the name, the score, the runes.
		Rect::from_xywh(pad, pad, rail - pad * 2.0, crate::riftbound::sizes::PLATE_H),
		Rect::from_xywh(
			pad,
			tall - pad - crate::riftbound::sizes::PLATE_H,
			rail - pad * 2.0,
			crate::riftbound::sizes::PLATE_H,
		),
	];
	let top = if low {
		6.0
	} else {
		crate::riftbound::sizes::OPPONENT_HAND_H
	};
	let their_base = (top, top + crate::riftbound::sizes::BASE_ROW_H + base_extra);
	let fields = (
		their_base.1,
		their_base.1 + crate::riftbound::sizes::BATTLEFIELD_ROW_H + field_extra,
	);
	let your_base = (
		fields.1,
		fields.1 + crate::riftbound::sizes::BASE_ROW_H + base_extra,
	);
	let side_left =
		play.right - crate::riftbound::sizes::BOARD_GUTTER - crate::riftbound::sizes::SIDE_W;
	let side = |top: f32, bottom: f32| {
		Rect::from_ltrb(
			side_left,
			top,
			side_left + crate::riftbound::sizes::SIDE_W,
			bottom,
		)
	};
	Layout {
		compact: false,
		low,
		side: [
			side(their_base.0, their_base.1),
			side(your_base.0, your_base.1),
		],
		piles: if low {
			// As on a phone: a narrow column at the end of each base, left of the legend.
			let column = |(top, bottom): (f32, f32)| {
				Rect::from_ltrb(side_left - 68.0, top + 6.0, side_left - 6.0, bottom - 6.0)
			};
			[column(their_base), column(your_base)]
		} else {
			[side(0.0, their_base.0 - 4.0), side(your_base.1 + 6.0, tall)]
		},
		middle: (fields.0 + fields.1) / 2.0,
		bars: [Rect::default(); 2],
		their_base,
		fields,
		your_base,
		their_hand: if low {
			Rect::default()
		} else {
			Rect::from_ltrb(
				play.left,
				-14.0,
				side_left - 8.0,
				crate::riftbound::sizes::CARD_BACK_H - 14.0,
			)
		},
		hand: Rect::from_ltrb(
			play.left,
			your_base.1 + 4.0,
			if low {
				play.right - crate::riftbound::sizes::BOARD_GUTTER
			} else {
				side_left - 8.0
			},
			tall,
		),
		hand_card: if low {
			(106.0, 150.0)
		} else {
			(
				crate::cardkit::sizes::CARD_HAND_W,
				crate::cardkit::sizes::CARD_HAND_H,
			)
		},
		left,
		play,
		strip,
		log: Rect::from_ltrb(
			pad,
			plates[0].bottom + 14.0,
			rail - pad,
			plates[1].top - 12.0,
		),
		menu: Rect::from_xywh(x0, pad, inner_w, 30.0),
		bar: strip,
		icons: Rect::from_xywh(x0, prompt.top - 40.0, inner_w, 32.0),
		prompt,
		end,
		end_turn,
		pass,
		cancel,
		turn,
		undo,
		chain,
		plates,
		tips: Rect::from_xywh(play.right - 384.0, 96.0, 376.0, 480.0),
	}
}

/// The phone layout, in fixed bands top to bottom: the opponent's bar; the table (their base,
/// the battlefields side by side as columns, your base); the context strip (the prompt or the
/// question); the action row; your hand (or the listed answers); your bar with Undo, Log, Tips
/// and Menu. Nothing floats over the table but the Log and Tips.
fn compact_layout(width: f32, extra: f32, safe: (f32, f32)) -> Layout {
	// The bands above the battlefields move down by the top inset, the ones below up by the
	// bottom inset; the battlefields give up the room. On a canvas taller than a table,
	// the bands below go down with its bottom and the battlefields take the room.
	let (t, b) = (safe.0.clamp(0.0, 80.0), safe.1.clamp(0.0, 80.0) - extra);
	let play = Rect::from_ltrb(6.0, 0.0, width - 6.0, HEIGHT + extra);
	let menu = Rect::from_xywh(width - 6.0 - 158.0, 848.0 - b, 158.0, 46.0);
	// The action bar, between your base and your hand: the prompt and the icons on top, the
	// action row under them (Cancel on the left, the main answer in the middle, End turn or
	// Pass on the right).
	let bar = Rect::from_ltrb(play.left, 624.0 - b, play.right, 708.0 - b);
	let (row, row_h) = (bar.top + 34.0, 46.0);
	let overlay = Rect::from_ltrb(10.0, 62.0 + t, width - 10.0, 620.0 - b);
	let fields = (176.0 + t, 506.0 - b);
	Layout {
		left: Rect::default(),
		play,
		strip: Rect::default(),
		log: overlay,
		menu,
		// The context strip: the prompt, or the question with the card it is about.
		prompt: Rect::from_ltrb(bar.left + 10.0, bar.top + 2.0, bar.right - 10.0, row - 2.0),
		end: Rect::from_xywh(play.center_x() - 70.0, row, 140.0, row_h),
		bar,
		icons: Rect::from_ltrb(bar.left + 6.0, bar.top + 3.0, bar.right - 6.0, row - 3.0),
		// End turn ("End", held to end the turn) and Pass share the action row's right end.
		end_turn: Rect::from_xywh(bar.right - 4.0 - 120.0, row, 120.0, row_h),
		pass: Rect::from_xywh(bar.right - 4.0 - 120.0, row, 120.0, row_h),
		cancel: Rect::from_xywh(bar.left + 4.0, row, 110.0, row_h),
		turn: Rect::default(),
		undo: Rect::default(),
		chain: Rect::default(),
		plates: [Rect::default(); 2],
		side: [Rect::default(); 2],
		piles: [Rect::default(); 2],
		tips: overlay,
		compact: true,
		low: false,
		middle: (fields.0 + fields.1) / 2.0,
		bars: [
			Rect::from_xywh(play.left, 2.0 + t, play.width(), 54.0),
			Rect::from_xywh(play.left, 844.0 - b, menu.left - 6.0 - play.left, 54.0),
		],
		their_base: (60.0 + t, 172.0 + t),
		fields,
		your_base: (510.0 - b, 622.0 - b),
		their_hand: Rect::default(),
		hand: Rect::from_xywh(play.left, 712.0 - b, play.width(), 128.0),
		hand_card: (86.0, 120.0),
	}
}

impl Board {
	pub fn element(&self, key: Key) -> Option<&Element> {
		self.elements.iter().find(|element| element.key == key)
	}

	pub fn lane(&self, location: Location, player: PlayerId) -> Option<&Lane> {
		self.lanes
			.iter()
			.find(|lane| lane.location == location && lane.player == player)
	}

	/// What a click at a point goes to: the topmost card or button if it does something, else
	/// the topmost place or panel under it that does, else the topmost element.
	pub fn hit(&self, x: f32, y: f32, scroll: f32) -> Option<usize> {
		let in_ask = self
			.ask
			.is_some_and(|ask| ask.rect.contains(Point::new(x, y)));
		let under: Vec<usize> = (0..self.elements.len())
			.rev()
			.filter(|index| {
				let element = &self.elements[*index];
				(!in_ask || element.in_ask())
					&& element.touched(self.shown_rect(element, scroll), Point::new(x, y))
			})
			.collect();
		let first_thing = under
			.iter()
			.copied()
			.find(|index| !self.elements[*index].container());
		if let Some(index) = first_thing
			&& self.elements[index].actionable()
		{
			return Some(index);
		}
		// Only places can be reached through what lies on them (a unit inside a base).
		under
			.iter()
			.copied()
			.find(|index| {
				let element = &self.elements[*index];
				// A plate that only opens the trash stays under its cards (they open whole).
				element.actionable()
					&& matches!(element.kind, Kind::Place { .. } | Kind::Hero(_))
					&& !element.action.only_shows()
			})
			.or(first_thing)
			.or_else(|| under.first().copied())
	}

	/// The card drawn on top at a point, whatever a click there would do (a unit on a place
	/// that answers a question is still the card to read): `None` under a button, or where no
	/// card lies.
	pub fn card_under(&self, x: f32, y: f32, scroll: f32) -> Option<&Element> {
		let point = Point::new(x, y);
		let in_ask = self.ask.is_some_and(|ask| ask.rect.contains(point));
		self.elements
			.iter()
			.rev()
			.filter(|element| {
				(!in_ask || element.in_ask()) && self.shown_rect(element, scroll).contains(point)
			})
			.find(|element| !element.container())
			.filter(|element| matches!(element.kind, Kind::Card { .. }))
	}

	/// Where an element shows and is clicked: a listed answer moves with the list's scroll
	/// (`scroll` units from its top) and is cut at the list's edges; empty out of view.
	pub fn shown_rect(&self, element: &Element, scroll: f32) -> Rect {
		let mut seen = self.placed_rect(element, scroll);
		if element.listed() && !seen.intersect(self.list_area) {
			return Rect::new_empty();
		}
		seen
	}

	/// Where an element is drawn, whole: a listed answer where the list's scroll puts it
	/// (drawn cut at the list's edges); empty when none of it shows.
	pub fn placed_rect(&self, element: &Element, scroll: f32) -> Rect {
		if !element.listed() {
			return element.rect;
		}
		let rect = element.rect.with_offset((0.0, -scroll));
		if rect.bottom <= self.list_area.top || rect.top >= self.list_area.bottom {
			Rect::new_empty()
		} else {
			rect
		}
	}

	/// The height of the list's rows together.
	pub fn list_height(&self) -> f32 {
		self.list_rows() as f32 * self.list_row
	}

	/// How many list rows exist.
	pub fn list_rows(&self) -> usize {
		// Rows, not elements: card answers stand several to a row.
		let mut tops: Vec<i32> = self
			.elements
			.iter()
			.filter(|element| element.listed())
			.map(|element| element.rect.top.round() as i32)
			.collect();
		tops.dedup();
		tops.len()
	}

	/// The mulligan that sets aside exactly `checked`, if legal.
	pub fn mulligan_choice(&self, checked: &[ObjectId]) -> Option<Choice> {
		let mut wanted = checked.to_vec();
		wanted.sort();
		self.legal
			.iter()
			.find(|choice| {
				let Choice::Mulligan { set_aside } = choice else {
					return false;
				};
				let mut offered = set_aside.clone();
				offered.sort();
				offered == wanted
			})
			.cloned()
	}
}
