//! `Board::build`, step by step: the heroes, the hands, the table, the question window and the
//! buttons. Each step is a method of `Builder`, which holds what the steps share (the game as
//! the human sees it, the legal choices, the geometry and the elements built so far).

use super::*;
use crate::cardkit::spent;

mod bars;
mod window;

impl Board {
	/// Builds the board for the human; `checked` are the ticked mulligan cards, `plan` the
	/// moves planned by dragging.
	pub fn build(
		session: &Session,
		checked: &[ObjectId],
		plan: &[(ObjectId, Location)],
		options: &Options,
	) -> Board {
		let view = session.view();
		let legal = session.legal();
		let labels: Vec<String> = legal.iter().map(|choice| session.label(choice)).collect();
		let mut builder = Builder::new(session, options, &view, &legal, &labels);
		builder.heroes();
		builder.their_hand();
		let table = builder.table(plan);
		let (hand, hand_scroll_max) = builder.your_hand(checked);
		builder.dig_cards();
		let stage = builder.stage();
		builder.drag_movers(&table.reach);
		let answers = builder.answers();
		let window = builder.ask_window(&answers);
		let list_area = builder.tips_panel(&answers, window.list_area);
		let mut footer = window.footer.into_iter();
		builder.confirm_buttons(&answers, checked, &mut footer);
		builder.listed_buttons(&answers, list_area);
		let cancels = builder.closing_buttons(&answers, &table.plan, &mut footer);
		builder.cancel_button(&answers, cancels, &mut footer);
		builder.move_buttons(&table.plan);
		builder.phone_action_row(answers.open);
		let mut bar_icons = window.bar_icons;
		if answers.elsewhere > 0 {
			bar_icons.push(BarIcon::Elsewhere);
		}
		builder.action_bar(bar_icons);
		builder.menu_buttons();
		builder.history_buttons();
		let (moved, places) = subject::moves(session);
		let mut picked = builder.unpicks(&answers.marks);
		// A place filled in unasked is chosen all the same.
		for place in places.into_iter().map(Key::Place) {
			if !picked.iter().any(|(key, _)| *key == place) && !builder.answers_now(place) {
				picked.push((place, picked.len()));
			}
		}
		let anchors = builder.anchors();
		let Builder {
			elements,
			geometry,
			subjects,
			..
		} = builder;
		Board {
			sides: answer_sides(&elements, &view),
			elements,
			view,
			legal,
			labels,
			anchors,
			list_area,
			list_row: answers.list_row,
			lanes: table.lanes,
			located: table.located,
			area: board_area(&geometry),
			stage,
			ask: window.ask,
			layout: geometry,
			plan: table.plan,
			reach: table.reach,
			can_undo: session.can_undo(),
			elsewhere: answers.elsewhere,
			can_redo: session.can_redo(),
			hand,
			picked,
			roles: subject::roles(session),
			subjects,
			moved,
			hand_scroll_max,
		}
	}
}

/// The element a choice is made on: `anchor_of`, and a battlefield for its own ability (it
/// has no card to click).
fn anchor_in(session: &Session, choice: &Choice) -> Option<Key> {
	if let Choice::Activate { source, .. } = choice
		&& let Some(index) = session
			.game
			.state()
			.battlefields
			.iter()
			.position(|field| field.object == *source)
	{
		return Some(Key::Place(Location::Battlefield(index as u8)));
	}
	anchor_of(choice)
}

/// The board area (drops of untargeted cards): it ends where the hand starts on every size,
/// so a card let go over the hand is never played.
fn board_area(geometry: &Layout) -> Rect {
	let play = geometry.play;
	if geometry.compact {
		Rect::from_ltrb(
			play.left,
			geometry.their_base.0 - 2.0,
			play.right,
			geometry.your_base.1 + 2.0,
		)
	} else {
		Rect::from_ltrb(play.left, 80.0, play.right, geometry.hand.top)
	}
}

/// What the steps of a build share: their inputs, the geometry and the elements so far.
struct Builder<'a> {
	session: &'a Session,
	options: &'a Options,
	view: &'a GameView,
	legal: &'a [Choice],
	labels: &'a [String],
	decision: Option<&'a Decision>,
	/// The mulligan is being chosen: cards are ticked, nothing else is clicked.
	mulligan: bool,
	/// The choices each board element answers (moves are dragged, so they are left out).
	wanted: BTreeMap<Key, Vec<usize>>,
	/// What the question is about: the window leaves it in sight.
	subjects: Vec<Subject>,
	geometry: Layout,
	elements: Vec<Element>,
}

/// A base or a battlefield while the table is laid out: where it is and what stands on it.
struct PlaceSpec<'v> {
	location: Location,
	area: Rect,
	title: String,
	controller: Option<PlayerId>,
	contested: bool,
	fight: bool,
	units: Vec<&'v CardView>,
	facedown: &'v [CardView],
	/// Facedown cards the viewer may not see (the opponent's): drawn as backs.
	facedown_backs: usize,
	/// A battlefield: the share of its rows that is the opponent's side.
	split: f32,
}

/// What laying out the table leaves for the board.
struct Table {
	lanes: Vec<Lane>,
	located: HashMap<ObjectId, Location>,
	reach: HashMap<ObjectId, Vec<Location>>,
	plan: MovePlan,
}

/// The legal choices sorted for the buttons, and the question window's state.
struct Answers {
	/// Closing choices and Skip, as large buttons.
	closing: Vec<usize>,
	/// Choices with no board element to click (or every one, with tips): listed as rows.
	listed: Vec<usize>,
	/// The closing choices shown in the question window's footer.
	footer: Vec<usize>,
	list_row: f32,
	/// Answers the question window lists (none while the tips list holds them).
	rows: usize,
	/// The question window is wanted, and open (not hidden).
	window: bool,
	open: bool,
	/// The picks held so far, and whether some wait for Confirm.
	marks: Vec<Choice>,
	held: bool,
	batch_cancel: bool,
	/// Every listed answer is a card off the table (in a trash, a deck being looked at): they
	/// show as card faces in a grid, in `listed` order, instead of rows of words.
	cards: Vec<CardView>,
	/// How many cards you may play from outside your hand (`BarIcon::Elsewhere`).
	elsewhere: usize,
	/// A card's size in the grid.
	tile: (f32, f32),
}

/// The size of a card answer in the question window, and the gap between them.
const ANSWER_CARD_W: f32 = 92.0;
const ANSWER_CARD_W_COMPACT: f32 = 76.0;
const ANSWER_CARD_GAP: f32 = 10.0;

/// How large the cards looked at are when they take two rows.
const TWO_ROWS: f32 = 0.72;

/// The least height of a card in a crowded row: under it, only its art shows.
const CARD_LEAST_H: f32 = 80.0;

/// The question window as placed: its rects, the list area and the footer's button slots
/// (right to left), and the bar icons it starts.
struct Window {
	ask: Option<Ask>,
	list_area: Rect,
	footer: Vec<Rect>,
	bar_icons: Vec<BarIcon>,
}

/// How far the Equipment on a unit sticks out of it, for `count` pieces `gear_w` wide.
fn gear_room(gear_w: f32, count: usize) -> f32 {
	match count {
		0 => 0.0,
		count => gear_w * (0.35 + GEAR_STEP * (count - 1) as f32),
	}
}

/// The Equipment attached to unit `id`.
fn gears_of<'v>(attached: &[&'v CardView], id: ObjectId) -> Vec<&'v CardView> {
	attached
		.iter()
		.copied()
		.filter(|gear| gear.attached_to == Some(id))
		.collect()
}

/// Where a place's cards go: a base is an open row with its label on the left; a battlefield a
/// mat with a header.
fn place_inner(area: Rect, location: Location, compact: bool) -> Rect {
	match (location, compact) {
		(Location::Base(_), false) => Rect::from_ltrb(
			area.left + crate::riftbound::sizes::BASE_LABEL_W,
			area.top + 6.0,
			area.right - 6.0,
			area.bottom - 6.0,
		),
		(Location::Battlefield(_), false) => Rect::from_ltrb(
			area.left + 10.0,
			area.top + crate::riftbound::sizes::MAT_HEADER_H + 4.0,
			area.right - 10.0,
			area.bottom - 6.0,
		),
		// A phone's base: its name is drawn behind the cards, so they take it all.
		(Location::Base(_), true) => area.with_inset((4.0, 4.0)),
		(Location::Battlefield(_), true) => Rect::from_ltrb(
			area.left + 4.0,
			area.top + COLUMN_HEAD,
			area.right - 4.0,
			area.bottom - 4.0,
		),
	}
}

impl Answers {
	/// How many cards of the grid stand in a row of a list `width` wide.
	fn per_row(&self, width: f32) -> usize {
		(((width + ANSWER_CARD_GAP) / (self.tile.0 + ANSWER_CARD_GAP)) as usize).max(1)
	}

	/// How many rows the answers take in a list `width` wide.
	fn rows_in(&self, width: f32) -> usize {
		if self.cards.is_empty() {
			self.rows
		} else {
			self.rows.div_ceil(self.per_row(width))
		}
	}

	/// How many buttons the question window's footer holds.
	fn footer_count(&self, mulligan: bool) -> usize {
		self.footer.len()
			+ usize::from(self.open && mulligan)
			+ usize::from(self.open && self.held)
			+ usize::from(self.open && self.batch_cancel)
	}
}

impl<'a> Builder<'a> {
	fn new(
		session: &'a Session,
		options: &'a Options,
		view: &'a GameView,
		legal: &'a [Choice],
		labels: &'a [String],
	) -> Self {
		let decision = session.decision();
		let mut wanted: BTreeMap<Key, Vec<usize>> = BTreeMap::new();
		for (index, choice) in legal.iter().enumerate() {
			if drag_only(choice) {
				continue;
			}
			if let Some(key) = anchor_in(session, choice) {
				wanted.entry(key).or_default().push(index);
			}
		}
		Builder {
			session,
			options,
			view,
			legal,
			labels,
			decision,
			mulligan: matches!(decision, Some(Decision::Mulligan { .. })) && !session.watched(),
			wanted,
			subjects: subject::subjects(session),
			geometry: layout(options.width, options.height, options.safe),
			elements: Vec::new(),
		}
	}

	/// What a click on the element `key` does. A card's own actions are dragged; a click on it
	/// only answers a question.
	fn action_for(&self, key: Key) -> Action {
		match self.wanted.get(&key) {
			Some(indexes) if !self.mulligan => {
				let clicks: Vec<usize> = indexes
					.iter()
					.copied()
					.filter(|index| {
						let choice = &self.legal[*index];
						// A card's own actions are dragged; an ability, a battlefield's too, is
						// picked in its menu.
						!(matches!(key, Key::Object(_)) && by_drag(choice)
							|| matches!(choice, Choice::Activate { .. }))
					})
					.collect();
				if clicks.is_empty() {
					Action::Drag
				} else {
					Action::Choices(clicks)
				}
			}
			_ => Action::None,
		}
	}

	/// A card's element at `rect`.
	fn card(&self, view: &CardView, rect: Rect) -> Element {
		Element {
			key: Key::Object(view.id),
			rect,
			kind: Kind::Card { view: view.clone() },
			action: self.action_for(Key::Object(view.id)),
		}
	}

	/// Whether a click on the element `key` answers now, a pick held left aside.
	fn answers_now(&self, key: Key) -> bool {
		self.elements
			.iter()
			.any(|element| element.key == key && matches!(element.action, Action::Choices(_)))
	}

	/// An element drawn as a button.
	fn button(&mut self, key: Key, rect: Rect, label: String, primary: bool, action: Action) {
		self.elements.push(Element {
			key,
			rect,
			kind: Kind::Button { label, primary },
			action,
		});
	}

	// ============
	//  Heroes and hands

	/// Heroes: the score and the runes on the left rail's plates, the legend and the champion as
	/// cards at the right end of the base (a phone: all of it in its bars).
	fn heroes(&mut self) {
		let view = self.view;
		let compact = self.geometry.compact;
		for player in [them(), me()] {
			let area = if compact {
				self.geometry.bars[usize::from(player == me())]
			} else {
				self.geometry.plates[usize::from(player == me())]
			};
			self.elements.push(Element {
				key: Key::Hero(player),
				rect: area,
				kind: Kind::Hero(hero_info(view, player, self.session)),
				// Choosing a player first; else a phone's bar opens the log (a desktop shows it
				// beside the plates; the trash opens from the piles on the base).
				action: match self.action_for(Key::Hero(player)) {
					Action::None if self.geometry.compact => Action::ToggleLog,
					action => action,
				},
			});
			let state = &view.players[&player.to_string()];
			let first = self.elements.len();
			let cards: Vec<&CardView> = state
				.legend
				.cards
				.iter()
				.chain(state.champion_zone.cards.iter())
				.collect();
			// A wide window: the legend then the champion, each in its slot of the side column
			// (an exhausted one lies on its side over it).
			if !compact {
				let column = self.geometry.side[usize::from(player == me())];
				let (card_w, card_h) = (
					crate::cardkit::sizes::CARD_SMALL_W,
					crate::cardkit::sizes::CARD_SMALL_H,
				);
				for (view_card, left) in cards.into_iter().zip(side_slots(column.left)) {
					let (w, h) = spent::size((card_w, card_h), view_card.exhausted);
					let rect = Rect::from_xywh(
						left + (card_w - w) / 2.0,
						column.center_y() - h / 2.0,
						w,
						h,
					);
					self.elements.push(self.card(view_card, rect));
				}
				self.legend_answers(player, first);
				continue;
			}
			// A compact bar keeps its legend and champion small at its right end.
			let (card_w, card_h, gap) = {
				let card_h = area.height() - 8.0;
				(card_h * CARD_RATIO, card_h, 4.0)
			};
			let widths: Vec<f32> = cards
				.iter()
				.map(|view_card| spent::size((card_w, card_h), view_card.exhausted).0)
				.collect();
			let total = widths.iter().sum::<f32>() + gap * widths.len() as f32;
			let cards_area =
				Rect::from_xywh(area.right - total - 2.0, area.top + 4.0, total, card_h);
			let slots = row(cards_area, &widths, card_h, gap);
			for (view_card, slot) in cards.into_iter().zip(slots) {
				self.elements.push(self.card(
					view_card,
					spent::place(slot, (card_w, card_h), view_card.exhausted),
				));
			}
			self.legend_answers(player, first);
		}
	}

	/// A player is chosen for their legend: the legend, among the elements from `first`, answers
	/// as their plate does.
	fn legend_answers(&mut self, player: PlayerId, first: usize) {
		if !subject::asks_legend(self.decision) {
			return;
		}
		let action = self.action_for(Key::Hero(player));
		let legends = &self.view.players[&player.to_string()].legend.cards;
		for element in &mut self.elements[first..] {
			if action != Action::None
				&& legends
					.iter()
					.any(|card| element.key == Key::Object(card.id))
			{
				element.action = action.clone();
			}
		}
	}

	/// The opponent's hand: backs, or the cards the human may see (none on a phone).
	fn their_hand(&mut self) {
		let geometry = self.geometry;
		if geometry.their_hand.is_empty() {
			return;
		}
		let them = them();
		let their_hand = &self.view.players[&them.to_string()].hand;
		let back_h = geometry.their_hand.height() - 3.0;
		let backs = even_row(
			geometry.their_hand,
			their_hand.count,
			back_h * CARD_RATIO,
			back_h,
			if geometry.compact { 3.0 } else { 6.0 },
		);
		for (index, rect) in backs.into_iter().enumerate() {
			// A card shown to choose it is large in the question's own cards, a back here.
			let shown = their_hand.cards.get(index).filter(|card| {
				!self.wanted.contains_key(&Key::Object(card.id))
					&& !matches!(self.decision, Some(Decision::Dig { cards, .. }) if cards.contains(&card.id))
			});
			let element = match shown {
				Some(view_card) => self.card(view_card, rect),
				None => Element {
					key: Key::Hidden(them, 0, index),
					rect,
					kind: Kind::Back,
					action: Action::None,
				},
			};
			self.elements.push(element);
		}
	}

	/// Your hand, and how far a phone's can scroll sideways. A card you can't play now sits a
	/// little lower; ticked mulligan cards stand higher.
	fn your_hand(&mut self, checked: &[ObjectId]) -> (Vec<Key>, f32) {
		let geometry = self.geometry;
		let hand = &self.view.players[&me().to_string()].hand.cards;
		let (card_w, card_h) = geometry.hand_card;
		let hand_gap = if geometry.compact {
			6.0
		} else {
			crate::cardkit::sizes::CARD_GAP
		};
		let hand_w = hand.len() as f32 * (card_w + hand_gap) - hand_gap;
		// A phone's hand wider than the screen scrolls sideways instead of overlapping.
		let hand_scroll_max = if geometry.compact {
			(hand_w - geometry.hand.width()).max(0.0)
		} else {
			0.0
		};
		let slots = if hand_scroll_max > 0.0 {
			let scroll = self.options.hand_scroll.clamp(0.0, hand_scroll_max);
			let top = geometry.hand.center_y() - card_h / 2.0;
			(0..hand.len())
				.map(|index| {
					Rect::from_xywh(
						geometry.hand.left - scroll + (card_w + hand_gap) * index as f32,
						top,
						card_w,
						card_h,
					)
				})
				.collect()
		} else {
			even_row(geometry.hand, hand.len(), card_w, card_h, hand_gap)
		};
		let question = self
			.decision
			.is_some_and(crate::riftbound::session::is_question);
		let hand_keys: Vec<Key> = hand.iter().map(|card| Key::Object(card.id)).collect();
		for (view_card, mut rect) in hand.iter().zip(slots) {
			let mut element = self.card(view_card, rect);
			if self.mulligan {
				// Chosen early: the picks stand still until they are sent.
				element.action = if self.options.mulligan_ready {
					Action::None
				} else {
					Action::Toggle(view_card.id)
				};
				if checked.contains(&view_card.id) {
					rect.offset((0.0, -18.0));
					element.rect = rect;
				}
			} else if !question && !element.actionable() {
				// A card you can't play now sits a little lower (and is drawn darker).
				rect.offset((0.0, if geometry.compact { 8.0 } else { 14.0 }));
				element.rect = rect;
			}
			self.elements.push(element);
		}
		(hand_keys, hand_scroll_max)
	}

	/// Cards picked from, or looked at: a dig and a Predict of several show them all, in a panel
	/// over the table.
	fn dig_cards(&mut self) {
		let cards = match self.decision {
			Some(Decision::Dig { cards, .. }) => cards.clone(),
			_ => subject::looked_at(self.session),
		};
		let geometry = self.geometry;
		let play = geometry.play;
		let shown: Vec<&CardView> = cards
			.iter()
			.filter_map(|id| self.view.find(*id))
			.filter(|card| {
				!self
					.elements
					.iter()
					.any(|element| element.key == Key::Object(card.id))
			})
			.collect();
		if shown.is_empty() {
			return;
		}
		// More than a row holds: two rows of smaller cards.
		let gap = 14.0;
		let room = play.width() - 40.0;
		let large = if geometry.compact { 160.0 } else { 230.0 };
		let rows = |card_h: f32| {
			arbiter_x_kit::layout::wrap_rows(room, &vec![card_h * CARD_RATIO; shown.len()], gap)
		};
		let card_h = if rows(large) > 1 {
			large * TWO_ROWS
		} else {
			large
		};
		let card_w = card_h * CARD_RATIO;
		let cards_h = if rows(card_h) > 1 {
			2.0 * card_h + gap
		} else {
			card_h
		};
		let width = (shown.len() as f32 * (card_w + gap) + 26.0).min(play.width() - 20.0);
		let top = if geometry.compact {
			geometry.middle - (cards_h + 70.0) / 2.0
		} else {
			250.0
		};
		let panel = Rect::from_xywh(play.center_x() - width / 2.0, top, width, cards_h + 70.0);
		self.elements.push(Element {
			key: Key::Panel,
			rect: panel,
			kind: Kind::Panel {
				// The question itself is in the window above.
				title: self.session.asker().map_or_else(
					|| self.session.prompt(),
					|asker| self.session.narrator().card(asker),
				),
			},
			action: Action::None,
		});
		let area = Rect::from_xywh(
			panel.left + 10.0,
			panel.top + 52.0,
			panel.width() - 20.0,
			cards_h,
		);
		// Still more than two rows hold: they overlap in one.
		let slots = if rows(card_h) > 2 {
			even_row(area, shown.len(), card_w, card_h, gap)
		} else {
			arbiter_x_kit::layout::wrap_centered(area, &vec![card_w; shown.len()], card_h, gap)
		};
		for (view_card, rect) in shown.iter().zip(slots) {
			self.elements.push(self.card(view_card, rect));
		}
	}

	// ============
	//  Bases and battlefields

	/// The table: the places, the cards on them and their lanes, the piles beside the bases,
	/// where your units could move and the moves still planned.
	fn table(&mut self, plan: &[(ObjectId, Location)]) -> Table {
		let view = self.view;
		let attached: Vec<&CardView> = view
			.battlefields
			.iter()
			.flat_map(|field| field.units.cards.iter())
			.chain(
				view.players
					.values()
					.flat_map(|player| player.base.cards.iter()),
			)
			.filter(|card| card.attached_to.is_some())
			.collect();
		let mut places = self.places();
		let mut located = HashMap::new();
		for place in &places {
			for unit in &place.units {
				located.insert(unit.id, place.location);
			}
		}
		let reach = self.reach(&located, plan);
		// Planned moves: each unit stands where it goes (a ghost until Confirm).
		let plan: MovePlan = plan
			.iter()
			.copied()
			.filter(|(unit, to)| reach.get(unit).is_some_and(|places| places.contains(to)))
			.collect();
		for (unit, to) in &plan {
			let Some((from, position)) = places.iter_mut().find_map(|place| {
				let position = place.units.iter().position(|card| card.id == *unit)?;
				Some((place, position))
			}) else {
				continue;
			};
			let card = from.units.remove(position);
			if let Some(place) = places.iter_mut().find(|place| place.location == *to) {
				place.units.push(card);
			}
		}
		if self.geometry.compact {
			self.fit_phone_table(&mut places);
		}
		self.piles(&mut places);
		let mut lanes = Vec::new();
		for place in places {
			self.place(place, &attached, &mut lanes);
		}
		Table {
			lanes,
			located,
			reach,
			plan,
		}
	}

	/// The bases (theirs, yours) and the battlefields side by side, with what stands on them.
	fn places(&self) -> Vec<PlaceSpec<'a>> {
		let view = self.view;
		let session = self.session;
		let geometry = self.geometry;
		let base_cards = |zone: &'a ZoneView| -> Vec<&'a CardView> {
			zone.cards
				.iter()
				.filter(|card| {
					!is_type(session, card, CardType::Rune) && card.attached_to.is_none()
				})
				.collect()
		};
		// The table: the play area less its gutters (none on a phone).
		let table = if geometry.compact {
			geometry.play
		} else {
			geometry
				.play
				.with_inset((crate::riftbound::sizes::BOARD_GUTTER, 0.0))
		};
		let mut places = Vec::new();
		for (player, (top, bottom)) in [(them(), geometry.their_base), (me(), geometry.your_base)] {
			places.push(PlaceSpec {
				location: Location::Base(player),
				area: Rect::from_ltrb(table.left, top, table.right, bottom),
				title: format!("{} base", if player == me() { "Your" } else { "Their" }),
				controller: Some(player),
				contested: false,
				fight: false,
				units: base_cards(&view.players[&player.to_string()].base),
				facedown: &[],
				facedown_backs: 0,
				split: 0.5,
			});
		}
		let fields = view.battlefields.len().max(1) as f32;
		let (fields_top, fields_bottom) = geometry.fields;
		let (fields_top, fields_bottom) = if geometry.compact {
			(fields_top, fields_bottom)
		} else {
			// As far from a base's tray as from each other.
			let inset = crate::cardkit::sizes::TRAY_PAD + crate::riftbound::sizes::BATTLEFIELD_GAP;
			(fields_top + inset, fields_bottom - inset)
		};
		let gap = if geometry.compact {
			4.0
		} else {
			crate::riftbound::sizes::BATTLEFIELD_GAP
		};
		// Side by side (a phone's are columns).
		let field_area = |index: usize| {
			let field_w = (table.width() - gap * (fields - 1.0)) / fields;
			Rect::from_xywh(
				table.left + (field_w + gap) * index as f32,
				fields_top,
				field_w,
				fields_bottom - fields_top,
			)
		};
		for (index, field) in view.battlefields.iter().enumerate() {
			places.push(PlaceSpec {
				location: Location::Battlefield(index as u8),
				area: field_area(index),
				title: session
					.pool
					.get(&field.card)
					.map_or_else(|| field.card.0.to_string(), |def| def.name.clone()),
				controller: field.controller,
				contested: field.contested_by.is_some(),
				fight: view
					.showdown
					.as_ref()
					.is_some_and(|showdown| showdown.battlefield as usize == index),
				units: field
					.units
					.cards
					.iter()
					.filter(|card| card.attached_to.is_none())
					.collect(),
				facedown: &field.facedown.cards,
				facedown_backs: field
					.facedown
					.count
					.saturating_sub(field.facedown.cards.len()),
				split: 0.5,
			});
		}
		places
	}

	/// Where each of your units could go on a Standard Move, with the other units planned to
	/// go there (a move may cost more for each unit beyond the first).
	fn reach(
		&self,
		located: &HashMap<ObjectId, Location>,
		plan: &[(ObjectId, Location)],
	) -> HashMap<ObjectId, Vec<Location>> {
		let mut reach: HashMap<ObjectId, Vec<Location>> = HashMap::new();
		if self.mulligan {
			return reach;
		}
		let session = self.session;
		for choice in self.legal {
			if let Choice::StartMove { to } = choice {
				let state = session.game.state();
				let going: Vec<ObjectId> = plan
					.iter()
					.filter(|(_, place)| place == to)
					.map(|(unit, _)| *unit)
					.collect();
				let mut movers =
					arbiter_x_kernel_rift::eligible_movers(&session.pool, state, me(), *to, &going);
				// A unit planned there stays if it could join the others.
				for unit in &going {
					let others: Vec<ObjectId> = going
						.iter()
						.copied()
						.filter(|other| other != unit)
						.collect();
					if arbiter_x_kernel_rift::eligible_movers(
						&session.pool,
						state,
						me(),
						*to,
						&others,
					)
					.contains(unit)
					{
						movers.push(*unit);
					}
				}
				for unit in movers {
					if located.get(&unit).is_some_and(|from| from != to) {
						reach.entry(unit).or_default().push(*to);
					}
				}
			}
		}
		reach
	}

	/// A phone: their base on top, yours at the bottom, the battlefields side by side between
	/// them as columns, each side half of its column; every height is fixed.
	fn fit_phone_table(&mut self, places: &mut [PlaceSpec<'_>]) {
		const GAP: f32 = 4.0;
		let geometry = &mut self.geometry;
		let play = geometry.play;
		let them = them();
		let (top, bottom) = (geometry.their_base.0, geometry.your_base.1);
		// Fixed heights: nothing on the table moves when cards come and go.
		let (their, yours) = (112.0, 112.0);
		let span = (top + their + GAP, bottom - yours - GAP);
		let count = self.view.battlefields.len().max(1) as f32;
		let field_w = (play.width() - GAP * (count - 1.0)) / count;
		let mut column = 0.0;
		for place in places {
			match place.location {
				Location::Base(player) if player == them => {
					place.area = Rect::from_ltrb(play.left, top, play.right, top + their);
				}
				Location::Base(_) => {
					place.area = Rect::from_ltrb(play.left, bottom - yours, play.right, bottom);
				}
				Location::Battlefield(_) => {
					place.area = Rect::from_xywh(
						play.left + (field_w + GAP) * column,
						span.0,
						field_w,
						span.1 - span.0,
					);
					column += 1.0;
					place.split = 0.5;
				}
			}
		}
		geometry.their_base = (top, top + their);
		geometry.your_base = (bottom - yours, bottom);
		geometry.fields = span;
		geometry.middle = (span.0 + span.1) / 2.0;
	}

	/// A phone: each base gives its right end to its player's piles (deck, trash, runes). A
	/// wide window: it gives it to the legend and the champion, and the deck and the trash
	/// stand under them (above, for the opponent), at the end of the hand. A tap on the piles
	/// opens the trash and banished cards.
	fn piles(&mut self, places: &mut [PlaceSpec<'_>]) {
		let compact = self.geometry.compact;
		for place in places {
			let Location::Base(player) = place.location else {
				continue;
			};
			let column = if compact {
				Rect::from_ltrb(
					place.area.right - 58.0,
					place.area.top,
					place.area.right,
					place.area.bottom,
				)
			} else {
				self.geometry.piles[usize::from(player == me())]
			};
			place.area.right = column.left - 4.0;
			self.elements.push(Element {
				key: Key::Piles(player),
				rect: column,
				kind: Kind::Piles(hero_info(self.view, player, self.session)),
				action: Action::OpenPile(player),
			});
		}
	}

	/// A place and everything on it: its element, a lane per player, the facedown cards.
	fn place(&mut self, mut place: PlaceSpec<'a>, attached: &[&CardView], lanes: &mut Vec<Lane>) {
		let compact = self.geometry.compact;
		self.elements.push(Element {
			key: Key::Place(place.location),
			rect: place.area,
			kind: Kind::Place {
				title: std::mem::take(&mut place.title),
				controller: place.controller,
				contested: place.contested,
				fight: place.fight,
			},
			action: self.action_for(Key::Place(place.location)),
		});
		let inner = place_inner(place.area, place.location, compact);
		match place.location {
			Location::Base(owner) => {
				lanes.push(self.lane(
					place.location,
					owner,
					(inner, 0.0),
					&place.units,
					inner.height(),
					attached,
				));
			}
			Location::Battlefield(_) => {
				let theirs = inner.height() * place.split;
				for (side, top, half) in [
					(them(), inner.top, theirs),
					(me(), inner.top + theirs, inner.height() - theirs),
				] {
					// A column on the left holds the side's Might total, one on the right the
					// facedown cards.
					let column = might_column(compact);
					let facedown = place.facedown.len() + place.facedown_backs;
					let reserve = facedown_reserve(compact, facedown);
					let spare = if facedown == 0 { reserve } else { 0.0 };
					let lane = Rect::from_xywh(
						inner.left + column,
						top,
						inner.width() - reserve - column,
						half,
					);
					let units: Vec<&CardView> = place
						.units
						.iter()
						.copied()
						.filter(|unit| unit.controller == side)
						.collect();
					let card_h = (half - 6.0).min(if compact {
						128.0
					} else {
						crate::cardkit::sizes::CARD_SMALL_H
					});
					lanes.push(self.lane(
						place.location,
						side,
						(lane, spare),
						&units,
						card_h,
						attached,
					));
				}
				self.facedown(&place, inner);
			}
		}
	}

	/// One player's units in a lane, each with its Equipment; returns the lane. It may grow by
	/// `spare` on its right when they need it.
	fn lane(
		&mut self,
		location: Location,
		side: PlayerId,
		(mut lane, spare): (Rect, f32),
		units: &[&CardView],
		card_h: f32,
		attached: &[&CardView],
	) -> Lane {
		// Each card's room in a row at a height: its footprint, plus the Equipment that sticks
		// out of it on the right.
		let widths_at = |card_h: f32| -> Vec<f32> {
			let card_w = card_h * CARD_RATIO;
			let gear_w = card_w * GEAR_SCALE;
			units
				.iter()
				.map(|unit| {
					let gears = attached
						.iter()
						.filter(|gear| gear.attached_to == Some(unit.id))
						.count();
					spent::size((card_w, card_h), unit.exhausted).0 + gear_room(gear_w, gears)
				})
				.collect()
		};
		// A phone wraps cards onto rows, as large as they can be and still fit.
		let flowing = self.geometry.compact;
		let gap = if flowing {
			6.0
		} else {
			crate::cardkit::sizes::CARD_GAP
		};
		let (card_h, gap) = if flowing {
			let mut fit = card_h.min(lane.height() - 4.0).max(28.0);
			while fit > 28.0 {
				let rows =
					arbiter_x_kit::layout::wrap_rows(lane.width(), &widths_at(fit), gap) as f32;
				if rows * fit + (rows - 1.0) * gap <= lane.height() - 4.0 {
					break;
				}
				fit -= 2.0;
			}
			(fit, gap)
		} else {
			let needed = |height: f32| {
				let widths = widths_at(height);
				widths.iter().sum::<f32>() + gap * widths.len().saturating_sub(1) as f32
			};
			if needed(card_h) > lane.width() {
				lane.right += spare;
			}
			fit_row(lane.width(), card_h, CARD_LEAST_H, gap, widths_at)
		};
		let card_w = card_h * CARD_RATIO;
		let (gear_w, gear_h) = (card_w * GEAR_SCALE, card_h * GEAR_SCALE);
		let widths = widths_at(card_h);
		let slots = if flowing {
			arbiter_x_kit::layout::wrap_centered(lane, &widths, card_h, gap)
		} else {
			row(lane, &widths, card_h, gap)
		};
		// Equipment lies over every unit of the row: in a squeezed row the next unit would
		// cover it, and it could not be seen or clicked.
		let mut over = Vec::new();
		for (unit, slot) in units.iter().zip(slots) {
			let gears = gears_of(attached, unit.id);
			// Equipment as small cards over a free corner of the unit: the lower right one, or
			// the lower left one on an exhausted unit (turned clockwise, its Might badge is at
			// the lower right). Its room in the row is on that side.
			let rect = spent::place(slot, (card_w, card_h), unit.exhausted);
			let rect = if unit.exhausted {
				rect.with_offset((gear_room(gear_w, gears.len()), 0.0))
			} else {
				rect
			};
			self.elements.push(self.card(unit, rect));
			for (index, gear) in gears.iter().enumerate() {
				let (w, h) = spent::size((gear_w, gear_h), gear.exhausted);
				let step = gear_w * GEAR_STEP * index as f32;
				let left = if unit.exhausted {
					rect.left - gear_w * 0.35 - step
				} else {
					rect.right - gear_w * 0.65 + step
				};
				let bottom = rect.bottom + 2.0;
				over.push(self.card(gear, Rect::from_xywh(left, bottom - h, w, h)));
			}
		}
		self.elements.append(&mut over);
		Lane {
			location,
			player: side,
			area: lane,
			widths,
			card_w,
			card_h,
			gap,
			flow: flowing,
		}
	}

	/// A battlefield's facedown cards: a narrow column on the right edge at the middle line, one
	/// above the other.
	fn facedown(&mut self, place: &PlaceSpec<'_>, inner: Rect) {
		let Location::Battlefield(field) = place.location else {
			return;
		};
		let count = place.facedown.len() + place.facedown_backs;
		let middle = inner.top + inner.height() * place.split;
		let (w, h, edge) = match self.geometry.compact {
			true => (FACEDOWN_H * CARD_RATIO, FACEDOWN_H, 1.0),
			false => (40.0, 56.0, 5.0),
		};
		// More than the place's height holds: they overlap.
		let step = match count {
			0 | 1 => 0.0,
			_ => (h + 4.0).min((inner.height() - h) / (count - 1) as f32),
		};
		let total = h + step * count.saturating_sub(1) as f32;
		let top = (middle - total / 2.0)
			.min(inner.bottom - total)
			.max(inner.top);
		let mut rects = (0..count)
			.map(|at| Rect::from_xywh(inner.right - w - edge, top + at as f32 * step, w, h));
		for (hidden, rect) in place.facedown.iter().zip(rects.by_ref()) {
			self.elements.push(self.card(hidden, rect));
		}
		// The opponent's: card backs (who hid them is not known either; the zone kind 10 + the
		// battlefield keeps their keys apart).
		for (index, rect) in rects.take(place.facedown_backs).enumerate() {
			self.elements.push(Element {
				key: Key::Hidden(them(), 10 + field, index),
				rect,
				kind: Kind::Back,
				action: Action::None,
			});
		}
	}

	// ============
	//  The stage and the answers

	/// The stage: what the question is about, its card in the left column (desktop).
	fn stage(&mut self) -> Option<Stage> {
		let source = match self.decision {
			Some(
				Decision::Play { card, .. }
				| Decision::Predict { card }
				| Decision::ChooseTarget { source: card, .. }
				| Decision::ChooseDestination { source: card, .. }
				| Decision::ChoosePlayer { source: card, .. }
				| Decision::UseAbility { source: card, .. }
				| Decision::ChooseMode { source: card, .. }
				| Decision::PayUnless { source: card, .. }
				| Decision::UseReplacement { source: card, .. },
			) if self.session.human_turn() => *card,
			_ => return None,
		};
		let mut chosen: Vec<ObjectId> = match self.decision {
			Some(Decision::Play { targets, .. }) => targets.iter().flatten().copied().collect(),
			Some(
				Decision::ChooseDestination { unit, .. }
				| Decision::UseReplacement { unit, .. }
				| Decision::OrderReplacements { unit, .. },
			) => vec![*unit],
			_ => Vec::new(),
		};
		chosen.retain(|id| *id != source);
		// The compact layout has no left column: the prompt asks the question instead.
		let mut card = None;
		if !self.geometry.compact
			&& let Some(view_card) = self.view.find(source)
		{
			// Over the log, above your plate on a low table.
			let tall = 168.0 / CARD_RATIO;
			let top = 248.0_f32.min(self.geometry.log.bottom - 8.0 - tall);
			let rect = Rect::from_xywh(26.0, top, 168.0, tall);
			self.elements.push(Element {
				key: Key::Stage,
				rect,
				kind: Kind::Card {
					view: view_card.clone(),
				},
				action: Action::None,
			});
			card = Some(rect);
		}
		let aims = self
			.legal
			.iter()
			.any(|choice| matches!(choice, Choice::Target { .. } | Choice::Destination { .. }));
		Some(Stage {
			question: self.session.prompt(),
			card,
			chosen,
			aims,
		})
	}

	/// Your units that could start a Standard Move are dragged (planned, then confirmed).
	fn drag_movers(&mut self, reach: &HashMap<ObjectId, Vec<Location>>) {
		for element in &mut self.elements {
			if let Key::Object(id) = element.key
				&& reach.contains_key(&id)
				&& element.action == Action::None
			{
				element.action = Action::Drag;
			}
		}
	}
}
