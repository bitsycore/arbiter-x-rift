//! Drawing the table: the board's elements, the left column (heroes, stage, log), the strip,
//! the held card, the react popup and popups, onto any Skia canvas in design units.

use super::*;
use crate::cardkit;
use crate::cardkit::fx::arrow_to;
use crate::cardkit::hand::{Hand, Pose};
use crate::cardkit::{shown, spent};
use crate::riftbound::board::BarIcon;
use crate::text::Look;
use crate::theme;
use crate::ui::Within;

mod ask;
mod elements;
mod panels;
mod places;
impl App {
	// ==================
	// MARK: Drawing
	// ==================

	/// Draws the whole screen in design units (`width`×900).
	pub fn draw(&self, canvas: &Canvas) {
		canvas.clear(theme::table());
		// The panels over the table draw their widgets into this frame.
		self.panels.begin();
		if self.scenes_awaited() {
			crate::loading::scene(&self.painter, canvas, self.frame, self.width);
			return;
		}
		// A phone's card sheet covers the whole screen: nothing under it is drawn (scrolling
		// redraws only the sheet).
		let covered = self.inspect.is_some() && self.sheet_full();
		match (&self.screen, &self.cards) {
			_ if covered => {}
			(Screen::Front, Cards::Pack(catalog)) => {
				self.front.draw(canvas, &self.painter, catalog)
			}
			_ => self.draw_game(canvas),
		}
		if let Some(inspect) = &self.inspect
			&& let Some(card) = self.card_def(&inspect.card)
		{
			if covered {
				canvas.draw_rect(self.frame, &paint::fill(theme::panel()));
			}
			crate::riftbound::inspect::draw(
				canvas,
				&self.painter,
				&card,
				inspect.live.as_ref(),
				&self.inspect_facts(inspect),
				self.screen_rect(),
				&self.sheet,
			);
			if covered {
				let kit = arbiter_x_kit::widgets::Ui::new(
					canvas,
					&self.painter,
					&self.panels,
					self.frame,
				);
				kit.close(
					crate::riftbound::inspect::close_rect(self.screen_rect()),
					pause::Panel::SheetClose,
				);
			}
		}
	}

	fn draw_game(&self, canvas: &Canvas) {
		// The backgrounds fill the whole window, past the design area; zoomed cards stay out
		// of the screen's own bars.
		let screen = self.frame;
		let bounds = Rect::from_ltrb(0.0, self.safe.0, self.width, self.height - self.safe.1);
		if self.kickoff.is_some() {
			ui::background(&self.painter, canvas, screen);
			self.draw_kickoff(canvas);
			return;
		}
		let (Some(session), Some(board)) = (&self.session, &self.board) else {
			ui::background(&self.painter, canvas, screen);
			return;
		};
		let geometry = board.layout;
		self.shown_cards.borrow_mut().clear();
		self.painter.take_links();
		self.draw_table(canvas, &geometry);
		let question = crate::riftbound::app::question_of(session);
		let look = self.look(board, question.is_none());
		self.draw_elements(canvas, session, board, &look);
		// Damage, deaths and fights starting, over the cards.
		self.draw_fx(canvas);
		if let Some(question) = &question {
			self.draw_question(canvas, session, board, &look, question);
		}
		self.draw_moved(canvas, board);
		if !geometry.compact {
			self.draw_turn(canvas, board, geometry.turn);
			self.draw_chain(canvas, session, board, geometry.chain);
		}
		self.draw_prompt(canvas, session, board, question.is_some());
		self.draw_status(canvas, session, &geometry);
		if board.ask.is_none() {
			self.draw_list_edges(canvas, board);
		}
		let log_area = self.draw_stage(canvas, board);
		// On a low table the stage card takes the log's room while it shows.
		if !geometry.compact && log_area.bottom <= geometry.log.bottom + 0.5 {
			self.draw_log(canvas, session, board, log_area);
		} else if !self.log_open {
			self.log.hide();
		}
		if let Some(ask) = board.ask {
			self.draw_ask(canvas, session, board, question.as_ref(), ask);
		}
		self.draw_turn_banner(canvas, geometry.play, geometry.play.top + geometry.middle);
		self.draw_chain_box(canvas, session);
		self.draw_chain_aims(canvas, board);
		self.draw_react(canvas, session);
		self.draw_react_fly(canvas, board);
		// What the pointer holds or looks at stands over everything of the table.
		self.draw_detail(canvas, session, board, bounds);
		self.draw_drag(canvas, session);
		self.draw_foreseen(canvas, session, board);
		if self.finish_shown() && !self.pause {
			self.draw_finish(canvas, session);
		}
		self.draw_timeline(canvas);
		self.draw_reveal(canvas);
		// A phone's log, opened from a player's bar, over everything on the table (a tap
		// anywhere else closes it).
		if geometry.compact && self.log_open {
			ui::panel(canvas, log_area, true);
			self.draw_log(canvas, session, board, log_area.with_inset((12.0, 10.0)));
		}
		self.draw_tooltip(canvas, board, bounds);
		self.draw_chat(canvas);
		self.draw_damage(canvas);
		self.draw_payment(canvas);
		self.draw_undo(canvas);
		if self.pause {
			self.draw_pause(canvas);
		}
		self.draw_pile(canvas);
		self.draw_popup(canvas);
		// The card names painted in a text are found under the pointer as the small cards are.
		self.shown_cards
			.borrow_mut()
			.extend(self.painter.take_links());
	}

	/// The table, lit at the battlefields; the rails on each side (a phone's bar rows instead).
	fn draw_table(&self, canvas: &Canvas, geometry: &board::Layout) {
		let screen = self.frame;
		let play = geometry.play;
		let light = Rect::from_ltrb(play.left, geometry.fields.0, play.right, geometry.fields.1);
		ui::table(&self.painter, canvas, screen, light);
		self.table_ground(canvas, screen, light);
		if !geometry.compact {
			for side in [geometry.left, geometry.strip] {
				canvas.draw_rect(side, &paint::fill(crate::riftbound::theme::RAIL_GLASS));
			}
			for x in [geometry.left.right, geometry.strip.left] {
				canvas.draw_line(
					(x, 0.0),
					(x, self.height),
					&paint::stroke(theme::line_hair(), theme::LINE_HAIR_W),
				);
			}
			return;
		}
		// A phone's two bar rows are panels; where the screen's own bars or a margin lie
		// beyond them, the panels run on past the screen's edge.
		let [top, bottom] = geometry.bars;
		let past = |extends: bool, edge: f32, own: f32| if extends { edge } else { own };
		let rows = [
			Rect::from_ltrb(
				play.left,
				past(screen.top < top.top - 2.5, screen.top - 24.0, top.top),
				play.right,
				top.bottom,
			),
			Rect::from_ltrb(
				play.left,
				bottom.top,
				play.right,
				past(
					screen.bottom > bottom.bottom + 2.5,
					screen.bottom + 24.0,
					bottom.bottom,
				),
			),
		];
		let turn = self.turn_player();
		for (row, player) in rows.into_iter().zip([them(), me()]) {
			ui::panel(canvas, row, false);
			if turn == Some(player) {
				turn_wash(canvas, row, theme::RADIUS_PANEL);
				self.turn_light(canvas, row, theme::RADIUS_PANEL);
			}
		}
		// The action bar between your base and your hand.
		ui::panel(canvas, geometry.bar, false);
	}

	/// The table's painting is on its way from the host (a pack that only has its address):
	/// the loading screen stays until it came, could not be had, or `SCENES_WAIT` passed.
	pub(super) fn scenes_awaited(&self) -> bool {
		self.opened.elapsed() < SCENES_WAIT
			&& self
				.painter
				.art
				.as_ref()
				.is_some_and(|art| art.awaited(&CardId(GROUND.into())))
	}

	/// The table's ground: one painting under everything, soft and dimmed, falling into the
	/// table's dark toward the corners. Without the picture (no art, or not there yet), the
	/// table as it is.
	fn table_ground(&self, canvas: &Canvas, screen: Rect, light: Rect) {
		let card = arbiter_x_kernel::CardId(GROUND.into());
		let window = paint::BATTLEFIELD_PICTURE;
		let Some(image) = self.painter.image(&card, canvas, screen, window) else {
			return;
		};
		let (art, blur) = (
			crate::riftbound::theme::TABLE_SCENE_ART,
			crate::riftbound::theme::TABLE_SCENE_BLUR,
		);
		self.painter
			.kept(canvas, screen, "table-ground", move |canvas, screen| {
				canvas.save();
				canvas.clip_rect(screen, None, false);
				let mut layer = skia_safe::Paint::default();
				layer.set_alpha_f(art);
				layer.set_image_filter(skia_safe::image_filters::blur(
					(blur, blur),
					skia_safe::TileMode::Clamp,
					None,
					None,
				));
				canvas.save_layer(&skia_safe::canvas::SaveLayerRec::default().paint(&layer));
				let reach = blur * 4.0;
				paint::draw_cover(
					canvas,
					&image,
					window,
					screen.with_outset((reach, reach)),
					1.0,
				);
				canvas.restore();
				let mut edges = skia_safe::Paint::default();
				if let Some(shader) = arbiter_x_kit::draw::radial(
					Point::new(light.center_x(), light.center_y()),
					(light.width().powi(2) + light.height().powi(2)).sqrt() * 0.7,
					&crate::riftbound::theme::TABLE_SCENE_EDGES
						.map(|alpha| theme::table().with_a(alpha)),
					Some(&[0.0, 0.55, 1.0]),
				) {
					edges.set_shader(shader);
					canvas.draw_rect(screen, &edges);
				}
				canvas.restore();
			});
	}

	/// How the board's elements are drawn this frame.
	fn look(&self, board: &Board, dim_hand: bool) -> Lit {
		// Your hand is a gentle fan on the desktop; the hovered card lifts, straightens and grows
		// a little, drawn last so it may cover its neighbors and the base row.
		// A low table's hand stands straight: its cards show only their upper part.
		let fan = !board.layout.compact && !board.layout.low && self.drag.is_none();
		Lit {
			hovered_anchor: match self.hover {
				Some(Key::Action(index)) => board.anchors.get(&index).copied(),
				_ => None,
			},
			hand: Hand {
				fan,
				lifted: self
					.hover
					.filter(|key| fan && board.hand.contains(key) && self.popup.is_none()),
				held: self
					.drag
					.as_ref()
					.filter(|drag| drag.active)
					.map(|drag| drag.from),
			},
			dim_hand,
		}
	}

	/// The board elements (the lifted hand card last), then the states as pills under the
	/// cards on the table, over every card so none is hidden.
	fn draw_elements(&self, canvas: &Canvas, session: &Session, board: &Board, look: &Lit) {
		for element in look.hand.order(&board.elements, |element| element.key) {
			self.draw_board_element(canvas, session, board, look, element);
		}
		for element in &board.elements {
			if let Kind::Card { view } = &element.kind
				&& !board.hand.contains(&element.key)
				&& look.hand.held != Some(element.key)
			{
				let rect = self.drawn_rect(element);
				if !rect.is_empty() {
					let def = board::face_of(&session.pool, view);
					let marks = paint::marks_of(session, view);
					paint::status_pills(&self.painter, canvas, rect, view, def, &marks);
				}
			}
		}
	}

	/// One board element where it is drawn now: faded while it tweens in or is dragged, a hand
	/// card in its fan, darker when it can't be played.
	fn draw_board_element(
		&self,
		canvas: &Canvas,
		session: &Session,
		board: &Board,
		look: &Lit,
		element: &Element,
	) {
		if element.listed() {
			let hovered = self.hover == Some(element.key);
			return self.draw_listed(canvas, session, board, element, hovered);
		}
		let rect = self.drawn_rect(element);
		if rect.is_empty() || self.awaits_flight(element.key) {
			return;
		}
		let alpha = look.hand.alpha(element.key, self.stage.alpha(element.key));
		// A layer as small as the card (its fan turn, lift and glow included): a layer the size
		// of the screen per faded card costs a full-screen blend each frame.
		if alpha < 1.0 {
			canvas.save_layer_alpha_f(rect.with_outset((60.0, 60.0)), alpha);
		}
		let hovered = self.hover == Some(element.key) || look.hovered_anchor == Some(element.key);
		canvas.save();
		if look.turn(canvas, &board.hand, element.key, rect) {
			cardkit::hand::lifted_shadow(canvas, rect);
		}
		self.draw_element(canvas, session, element, rect, hovered);
		// An exhausted card is darker, not see-through: what is under it would show in it.
		if let Kind::Card { view, .. } = &element.kind
			&& view.exhausted
		{
			let shade = paint::with_alpha(theme::scrim(), crate::riftbound::theme::EXHAUSTED_SHADE);
			let radius = crate::cardkit::sizes::RADIUS_CARD_SMALL;
			spent::shade(canvas, rect, board::CARD_RATIO, radius, shade);
		}
		// The cards in your hand you can't play now are darker (and sit lower), so the playable
		// ones stand out; a hovered one lightens a little to be read.
		if board.hand.contains(&element.key) && look.dim_hand && !element.actionable() {
			let radius = self.mark_radius(element);
			let shade = if look.hand.lifted == Some(element.key) {
				0.5
			} else {
				0.8
			};
			canvas.draw_rrect(
				paint::rounded(rect, radius),
				&paint::fill(paint::with_alpha(theme::scrim(), shade)),
			);
		}
		canvas.restore();
		if alpha < 1.0 {
			canvas.restore();
		}
	}

	/// A listed answer where the list's scroll puts it, cut at the list's edges.
	fn draw_listed(
		&self,
		canvas: &Canvas,
		session: &Session,
		board: &Board,
		element: &Element,
		hovered: bool,
	) {
		let rect = board.placed_rect(element, self.list.offset());
		if rect.is_empty() {
			return;
		}
		canvas.save();
		canvas.clip_rect(board.list_area, None, true);
		// An exhausted card lies on its side in its place of the grid.
		let shown = match element.card_view() {
			Some(view) if view.exhausted => {
				let tall = rect.width() * crate::riftbound::board::CARD_RATIO;
				Rect::from_xywh(rect.left, rect.center_y() - tall / 2.0, rect.width(), tall)
			}
			_ => rect,
		};
		self.draw_element(canvas, session, element, shown, hovered);
		// Cards of both players: whose each one is.
		if let Some((_, yours)) = board.sides.iter().find(|(key, _)| *key == element.key) {
			let word = if *yours { "Yours" } else { "Theirs" };
			let rune = element
				.card_view()
				.and_then(|view| session.pool.get(&view.card))
				.is_some_and(|def| def.card_type == arbiter_x_kernel_rift::cards::CardType::Rune);
			// Over the art, above the name; under a card on its side; at the foot of a rune,
			// whose symbol is its middle.
			let y = if shown != rect {
				shown.bottom + 5.0
			} else if rune {
				rect.bottom - 24.0
			} else {
				rect.top + rect.height() * 0.5 - 23.0
			};
			let at = Point::new(rect.center_x(), y);
			ui::glass_chip_centered(&self.painter, canvas, word, at, theme::ink(), 0.85);
		}
		canvas.restore();
	}

	/// The list's fading edges where more rows hide, and its bar beside it.
	fn draw_list_edges(&self, canvas: &Canvas, board: &Board) {
		if !self.list.scrolls() {
			return;
		}
		self.list.begin(canvas);
		self.list
			.end(canvas, board.list_area.right + 4.0, &theme::scroll());
	}

	/// An element that answers the question on the table (a plate that only opens the trash is
	/// no answer).
	fn is_answer(&self, element: &Element) -> bool {
		element.actionable()
			&& !self.awaits_flight(element.key)
			&& !element.action.only_shows()
			&& matches!(
				element.kind,
				Kind::Card { .. } | Kind::Back | Kind::Place { .. } | Kind::Hero(_)
			)
	}

	/// An element drawn again over the question's dim, with its state pills.
	fn redraw(
		&self,
		canvas: &Canvas,
		session: &Session,
		board: &Board,
		look: &Lit,
		element: &Element,
	) {
		self.draw_board_element(canvas, session, board, look, element);
		self.draw_pills(canvas, session, board, element);
	}

	/// A card's state pills, over its rings: a ring drawn after them would cut them.
	fn draw_pills(&self, canvas: &Canvas, session: &Session, board: &Board, element: &Element) {
		if let Kind::Card { view } = &element.kind
			&& !board.hand.contains(&element.key)
		{
			let rect = self.drawn_rect(element);
			let def = board::face_of(&session.pool, view);
			paint::status_pills(
				&self.painter,
				canvas,
				rect,
				view,
				def,
				&paint::marks_of(session, view),
			);
		}
	}

	/// Draws `mark` (given the card's rect) for the element `key`: marks ride a hand card's
	/// tilt or lift in its fan, and a card partway through turning (`spent::marks`).
	fn in_fan(
		&self,
		canvas: &Canvas,
		board: &Board,
		look: &Lit,
		key: Key,
		mark: impl FnOnce(Rect),
	) {
		canvas.save();
		let element = board.element(key);
		let rect = element.map_or(Rect::new_empty(), |element| self.drawn_rect(element));
		look.turn(canvas, &board.hand, key, rect);
		let rect = match element {
			Some(element) if is_card(element) => spent::marks(canvas, rect, board::CARD_RATIO),
			_ => rect,
		};
		mark(rect);
		canvas.restore();
	}

	/// A question waits: the table dims, its answers stay lit with what a click does, the card
	/// it comes from is ringed in ivory, and a banner on top asks it.
	fn draw_question(
		&self,
		canvas: &Canvas,
		session: &Session,
		board: &Board,
		look: &Lit,
		question: &crate::riftbound::app::Question,
	) {
		canvas.draw_rect(
			board.layout.play,
			&paint::fill(crate::riftbound::theme::QUESTION_DIM),
		);
		// Choice panels and their buttons answer too: above the dim.
		for element in board.elements.iter().filter(|element| {
			matches!(
				element.key,
				Key::Panel
					| Key::Action(_)
					| Key::Confirm
					| Key::AskToggle
					| Key::BarIcon(_)
					| Key::BatchGo
					| Key::BatchCancel
			)
		}) {
			self.draw_board_element(canvas, session, board, look, element);
		}
		// The cards looked at (a dig) lie on their panel, right after it: all of them show, the
		// ones that can't be taken too (the answers are drawn again below, with their marks).
		for (index, _) in board
			.elements
			.iter()
			.enumerate()
			.filter(|(_, element)| element.key == Key::Panel)
		{
			for card in board.elements[index + 1..]
				.iter()
				.take_while(|element| is_card(element))
				.filter(|element| !self.is_answer(element))
			{
				self.draw_board_element(canvas, session, board, look, card);
			}
		}
		// Places that answer, with the cards on them.
		for place in board
			.elements
			.iter()
			.filter(|element| self.is_answer(element) && matches!(element.kind, Kind::Place { .. }))
		{
			self.redraw_place(canvas, session, board, look, place);
		}
		self.draw_subjects(canvas, session, board, look);
		if let Some(source) = question.source
			&& let Some(element) = board.element(Key::Object(source))
			&& !self.is_answer(element)
			// Not over the cards it asks about, in their panel over the table.
			&& !board
				.element(Key::Panel)
				.is_some_and(|panel| panel.rect.intersects(self.drawn_rect(element)))
			// A card looked at is asked about, not used.
			&& !board.subjects.iter().any(|about| about.key == element.key)
		{
			self.redraw(canvas, session, board, look, element);
			self.in_fan(canvas, board, look, element.key, |rect| {
				canvas.draw_rrect(
					paint::rounded(
						rect.with_outset((3.0, 3.0)),
						crate::cardkit::sizes::RADIUS_CARD_SMALL + 3.0,
					),
					&paint::stroke(theme::ink(), 2.0),
				);
				let at = Point::new(rect.center_x(), rect.top - 9.0);
				ui::glass_chip_centered(&self.painter, canvas, "using", at, theme::ink(), 0.85);
			});
		}
		self.draw_chosen(canvas, session, board, look);
		self.draw_answer_marks(canvas, session, board, look, question);
	}

	/// A place drawn again over the question's dim, with the cards on it.
	fn redraw_place(
		&self,
		canvas: &Canvas,
		session: &Session,
		board: &Board,
		look: &Lit,
		place: &Element,
	) {
		self.draw_board_element(canvas, session, board, look, place);
		for card in board.elements.iter().filter(|element| {
			is_card(element) && place.rect.contains(self.drawn_rect(element).center())
		}) {
			self.redraw(canvas, session, board, look, card);
		}
	}

	/// What the question is about, over the dim: the unit "it" is, the place "here" is, each
	/// lit in an ivory ring, with a word where there is one ("Dying", "Kept"). An answer keeps
	/// its own mark.
	fn draw_subjects(&self, canvas: &Canvas, session: &Session, board: &Board, look: &Lit) {
		let mut about: Vec<_> = board
			.subjects
			.iter()
			.filter_map(|subject| Some((board.element(subject.key)?, subject.word)))
			.filter(|(element, _)| !self.is_answer(element))
			.collect();
		// The places under the cards.
		about.sort_by_key(|(element, _)| is_card(element));
		for (element, word) in about {
			if is_card(element) {
				self.draw_board_element(canvas, session, board, look, element);
			} else {
				self.redraw_place(canvas, session, board, look, element);
			}
			self.in_fan(canvas, board, look, element.key, |rect| {
				ui::pick_ring(canvas, paint::rounded(rect, self.mark_radius(element)));
				if let Some(word) = word {
					let at = Point::new(rect.center_x(), rect.top - 9.0);
					ui::glass_chip_centered(&self.painter, canvas, word, at, theme::ink(), 0.85);
				}
			});
			self.draw_pills(canvas, session, board, element);
		}
	}

	/// Where the units of the spell being played go: an arrow from each to its place, also for
	/// a place that was the only one.
	fn draw_moved(&self, canvas: &Canvas, board: &Board) {
		for moved in &board.moved {
			if let (Some(unit), Some(place)) = (
				board.element(Key::Object(moved.unit)),
				board.element(Key::Place(moved.to)),
			) {
				let from = self.drawn_rect(unit).center();
				arrow_to(canvas, from, place.rect, theme::ink());
			}
		}
	}

	/// What the question already holds, over the dim: each target chosen so far with a white
	/// ring and its number, the unit a destination is asked for, the unit that may be saved.
	fn draw_chosen(&self, canvas: &Canvas, session: &Session, board: &Board, look: &Lit) {
		let Some(stage) = &board.stage else {
			return;
		};
		let word = match session.decision() {
			Some(Decision::ChooseDestination { .. }) => "Moves",
			Some(Decision::UseReplacement { .. } | Decision::OrderReplacements { .. }) => "Dying",
			_ => "Target",
		};
		for (index, chosen) in stage.chosen.iter().enumerate() {
			let Some(element) = board.element(Key::Object(*chosen)) else {
				continue;
			};
			if board.hand.contains(&element.key) {
				continue;
			}
			self.draw_board_element(canvas, session, board, look, element);
			let label = if stage.chosen.len() > 1 {
				format!("{word} {}", index + 1)
			} else {
				word.to_string()
			};
			self.in_fan(canvas, board, look, element.key, |rect| {
				ui::pick_ring(canvas, paint::rounded(rect, self.mark_radius(element)));
				crate::cardkit::marks::picked_chip(
					&self.painter,
					canvas,
					&label,
					Point::new(rect.center_x(), rect.top - 10.0),
					0.85,
				);
			});
			self.draw_pills(canvas, session, board, element);
		}
	}

	/// The question's answers over the dim: a pulse when it is asked, and a ring and chip on
	/// each card picked.
	fn draw_answer_marks(
		&self,
		canvas: &Canvas,
		session: &Session,
		board: &Board,
		look: &Lit,
		question: &crate::riftbound::app::Question,
	) {
		let pulse = self
			.asked
			.map(|since| {
				since.elapsed().as_secs_f32() / crate::riftbound::app::QUESTION_PULSE.as_secs_f32()
			})
			.filter(|t| *t < 1.0);
		for element in board
			.elements
			.iter()
			.filter(|element| self.is_answer(element))
		{
			let place = matches!(element.kind, Kind::Place { .. });
			if !place {
				self.redraw(canvas, session, board, look, element);
			}
			if let Some(t) = pulse {
				self.in_fan(canvas, board, look, element.key, |rect| {
					let grow = 3.0 + 16.0 * t;
					canvas.draw_rrect(
						paint::rounded(
							rect.with_outset((grow, grow)),
							self.mark_radius(element) + grow,
						),
						&paint::stroke(
							paint::with_alpha(theme::accent(), 1.0 - t),
							3.0 * (1.0 - t) + 1.0,
						),
					);
				});
			}
			// Candidates only glow (the question says what they are for); a card picked gets a
			// chip saying what happens to it (a mulligan card: recycled; a pick held: its order),
			// and a white ring unless it can be picked again now. A place wears its own
			// (`place_mark`).
			let checked = self
				.checked
				.iter()
				.any(|id| element.key == Key::Object(*id));
			let label = match pick_label(&board.picked, &board.roles, element.key) {
				_ if place => continue,
				Some(label) => label,
				None if checked => question.verb.to_string(),
				None => continue,
			};
			let held = session
				.batch
				.as_ref()
				.is_some_and(|batch| batch.held.is_some())
				&& board
					.picked
					.iter()
					.max_by_key(|(_, order)| *order)
					.is_some_and(|(key, _)| *key == element.key);
			let ringed = checked || held || matches!(element.action, Action::Unpick(_));
			self.in_fan(canvas, board, look, element.key, |rect| {
				if ringed {
					ui::pick_ring(canvas, paint::rounded(rect, self.mark_radius(element)));
				}
				let top = Point::new(rect.center_x(), rect.top - 10.0);
				crate::cardkit::marks::picked_chip(&self.painter, canvas, &label, top, 0.85);
			});
			self.draw_pills(canvas, session, board, element);
		}
	}

	/// The prompt in the strip (the stage banner asks it instead when a card is staged).
	fn draw_prompt(&self, canvas: &Canvas, session: &Session, board: &Board, question: bool) {
		let asking = board.ask.is_some() && question;
		// A plain turn (nothing to answer, no move planned) says only "Your turn", faint, as
		// "… is thinking" does; the ? help keeps the long explanation.
		let plain_turn = session.human_turn()
			&& board.stage.is_none()
			&& self.plan.is_empty()
			&& matches!(session.decision(), Some(Decision::MainAction));
		let color = if session.human_turn() && !plain_turn {
			theme::ink()
		} else {
			theme::ink_muted()
		};
		let text = if asking {
			String::new()
		} else {
			match &board.stage {
				Some(stage) => stage.question.clone(),
				None if plain_turn => "Your turn".to_string(),
				None => session.prompt(),
			}
		};
		if board.layout.compact {
			self.draw_phone_prompt(canvas, session, board, asking, &text, color);
		} else {
			self.draw_rail_prompt(canvas, session, board, asking, &text, color);
		}
	}

	/// A phone's action bar says what is going on, in the middle of its room: the top of the
	/// chain (its card and name; a long press shows it whole), else the prompt.
	fn draw_phone_prompt(
		&self,
		canvas: &Canvas,
		session: &Session,
		board: &Board,
		asking: bool,
		text: &str,
		color: Color,
	) {
		let painter = &self.painter;
		let prompt = board.layout.prompt;
		if !asking
			&& let Some(top) = board.view.chain.last()
			&& self.prompt_card(session, board).as_ref() == Some(&top.card)
			&& let Some(def) = session.pool.get(&top.card)
		{
			let who = if top.controller == me() {
				"You"
			} else {
				"Opponent"
			};
			let thumb_h = prompt.height().min(44.0) - 4.0;
			let thumb = Rect::from_xywh(
				prompt.left,
				prompt.center_y() - thumb_h / 2.0,
				thumb_h * crate::riftbound::board::CARD_RATIO,
				thumb_h,
			);
			paint::card_face(painter, canvas, thumb, def, None, paint::CardSize::Small);
			painter.draw(
				canvas,
				&format!(
					"{} · {who}{}",
					def.name,
					chain_aims(session, top, false)
						.map_or_else(String::new, |aims| format!(" {aims}"))
				),
				Rect::from_ltrb(thumb.right + 8.0, prompt.top, prompt.right, prompt.bottom),
				Look::new(theme::TEXT_BODY, color).bold(),
			);
		} else if !text.is_empty() {
			let size = theme::TEXT_NOTE;
			let laid = painter.rules(&painter.link(text), prompt.width(), size, color);
			let top = prompt.center_y() - laid.0.height().min(prompt.height()) / 2.0;
			canvas.save();
			canvas.clip_rect(prompt, None, true);
			painter.paint_rules(canvas, &laid, Point::new(prompt.left, top));
			canvas.restore();
		}
	}

	/// The card the prompt is about: the one paid for, or the top of the chain when you may
	/// answer it or wait. Another question has its own window.
	pub(crate) fn prompt_card(&self, session: &Session, board: &Board) -> Option<CardId> {
		match session.decision().filter(|_| session.human_turn()) {
			Some(Decision::PayPower { .. }) => self.payment_card(),
			Some(decision) if crate::riftbound::session::is_question(decision) => None,
			_ => board.view.chain.last().map(|top| top.card.clone()),
		}
	}

	/// The right rail's prompt, just above the main button; the card it is about stands at the
	/// left of the words. Faint while a staged card's question window asks.
	fn draw_rail_prompt(
		&self,
		canvas: &Canvas,
		session: &Session,
		board: &Board,
		asking: bool,
		text: &str,
		color: Color,
	) {
		let dim = board.stage.is_some() && board.ask.is_some();
		let painter = &self.painter;
		let prompt = board.layout.prompt;
		let size = theme::TEXT_NOTE;
		let top_card = (!asking && board.stage.is_none())
			.then(|| self.prompt_card(session, board))
			.flatten()
			.and_then(|card| session.pool.get(&card));
		let text_left = if top_card.is_some() {
			prompt.left + 54.0
		} else {
			prompt.left
		};
		let linked = painter.link(text);
		let height = painter
			.rules(&linked, prompt.right - text_left, size, color)
			.0
			.height();
		let top = (prompt.bottom - height.max(if top_card.is_some() { 64.0 } else { 0.0 }))
			.max(prompt.top);
		if let Some(def) = top_card {
			let thumb = Rect::from_xywh(prompt.left, top, 44.0, 61.0);
			ui::shadow(canvas, paint::rounded(thumb, 4.0), 6.0, 3.0, 0.4);
			paint::card_face(painter, canvas, thumb, def, None, paint::CardSize::Small);
			self.shown_cards.borrow_mut().push((thumb, def.id.clone()));
		}
		let laid = painter.rules(
			&linked,
			prompt.right - text_left,
			size,
			if dim { theme::ink_muted() } else { color },
		);
		painter.paint_rules(canvas, &laid, Point::new(text_left, top));
	}

	/// The session's status line as a banner over the table, fading out.
	fn draw_status(&self, canvas: &Canvas, session: &Session, geometry: &board::Layout) {
		let Some(status) = &session.status else {
			return;
		};
		let painter = &self.painter;
		let width = (painter.width(status, theme::TEXT_BODY, crate::text::Face::Bold) + 32.0)
			.min(geometry.play.width());
		let banner = Rect::from_xywh(
			geometry.play.center_x() - width / 2.0,
			if geometry.compact {
				geometry.prompt.center_y() - 13.0
			} else {
				HEIGHT_STATUS
			},
			width,
			26.0,
		);
		// A layer only while it fades, and no larger than the banner and its shadow.
		let alpha = self.status_alpha();
		let fading = alpha < 1.0;
		if fading {
			canvas.save_layer_alpha_f(banner.with_outset((24.0, 24.0)), alpha);
		}
		ui::banner(painter, canvas, banner, status, 14.0);
		if fading {
			canvas.restore();
		}
	}

	/// The stage: arrows from its card to what it chose and to the legal target under the
	/// pointer (the question itself is the banner on top of the table, `draw_ask`). Returns
	/// the log's area, which starts under the stage card.
	fn draw_stage(&self, canvas: &Canvas, board: &Board) -> Rect {
		let geometry = board.layout;
		let log_area = geometry.log;
		let Some(stage) = board.stage.as_ref().filter(|_| !geometry.compact) else {
			return log_area;
		};
		let top = stage
			.card
			.map_or(geometry.log.top, |card| card.bottom + 8.0);
		if let Some(card) = stage.card {
			let from = Point::new(card.right - 8.0, card.center_y());
			// Units that say what they are ("Dying") need no arrow: it would cover the word.
			let said = board.subjects.iter().any(|subject| subject.word.is_some());
			for chosen in stage.chosen.iter().filter(|_| !said) {
				if let Some(target) = board.element(Key::Object(*chosen)) {
					arrow_to(
						canvas,
						from,
						target.rect,
						paint::with_alpha(theme::accent(), 0.8),
					);
				}
			}
			let aimed = self.hover.and_then(|key| board.element(key)).filter(|element| {
				stage.aims
					&& matches!(element.key, Key::Object(_) | Key::Place(_) | Key::Hero(_))
					&& matches!(&element.action, Action::Choices(choices) if choices.iter().any(|index| matches!(board.legal[*index], Choice::Target { .. } | Choice::Destination { .. } | Choice::Player { .. })))
			});
			if let Some(target) = aimed {
				arrow_to(canvas, from, target.rect, theme::accent());
			}
		}
		Rect::from_ltrb(
			log_area.left,
			top + 10.0,
			log_area.right,
			log_area.bottom.max(top + 60.0),
		)
	}

	/// The hovered hand card, enlarged in place; any other card, zoomed beside the pointer. A
	/// finger has no hover: a held finger opens the card whole instead (`LONG_PRESS`).
	fn draw_detail(&self, canvas: &Canvas, session: &Session, board: &Board, bounds: Rect) {
		let painter = &self.painter;
		let geometry = board.layout;
		if self.drag.is_some() || self.popup.is_some() || self.touch {
			return;
		}
		let Some((card, live)) = &self.detail else {
			return;
		};
		let shown = match live {
			Some(view) => board::face_of(&session.pool, view),
			None => session.pool.get(card),
		};
		let Some(def) = shown else {
			return;
		};
		let marks = live
			.as_ref()
			.map_or_else(paint::Marks::default, |view| paint::marks_of(session, view));
		let in_hand = matches!(self.hover, Some(Key::Object(id)) if board.view.players[&me().to_string()].hand.cards.iter().any(|card| card.id == id));
		let element = self.hover.and_then(|key| board.element(key));
		match (in_hand, element) {
			// On a wide table the hand card lifts at once and opens large after a moment, above
			// the hand.
			(true, Some(element)) if !geometry.compact => {
				let shown = self
					.hover_since
					.filter(|(key, _)| Some(*key) == self.hover)
					.map_or(0.0, |(_, since)| {
						let past = since.elapsed().saturating_sub(HAND_ZOOM);
						(past.as_secs_f32() / 0.15).min(1.0)
					});
				if shown <= 0.0 {
					return;
				}
				let size = (300.0, 300.0 / crate::riftbound::board::CARD_RATIO);
				let lifted_top = element.rect.top - crate::cardkit::sizes::HOVER_LIFT;
				let room = Rect::from_ltrb(
					geometry.play.left + 8.0,
					8.0,
					geometry.play.right - 8.0,
					self.height,
				);
				let rect = shown::above(element.rect, lifted_top, size, 12.0, room);
				let fading = shown < 1.0;
				if fading {
					canvas.save_layer_alpha_f(None, shown);
				}
				ui::shadow(canvas, paint::rounded(rect, 14.0), 16.0, 10.0, 0.7);
				paint::card_face(painter, canvas, rect, def, None, CardSize::Full);
				if let Some(view) = live {
					paint::live_aside(painter, canvas, rect, def, (view, &marks), bounds);
				}
				art_credit(painter, canvas, card, rect, bounds);
				if fading {
					canvas.restore();
				}
			}
			(true, Some(element)) => {
				let size = (element.rect.width() * 1.9, element.rect.height() * 1.9);
				let rect = shown::above(element.rect, self.height, size, 6.0, geometry.play);
				ui::shadow(canvas, paint::rounded(rect, 12.0), 14.0, 8.0, 0.7);
				paint::card_face(painter, canvas, rect, def, live.as_ref(), CardSize::Full);
			}
			_ => {
				let at = self
					.pointer_under()
					.unwrap_or(Point::new(self.width / 2.0, self.height / 2.0));
				// Opened from a chain row, it stays off what the row aims at.
				let size = (300.0, 300.0 / crate::riftbound::board::CARD_RATIO);
				let at = self.chain_zoom_at(board, at, size, bounds);
				let rect = front::zoom_live(
					canvas,
					painter,
					def,
					live.as_ref().map(|view| (view, &marks)),
					at,
					bounds,
				);
				art_credit(painter, canvas, card, rect, bounds);
			}
		}
	}

	/// The open popup menu: its frame and its rows.
	fn draw_popup(&self, canvas: &Canvas) {
		let Some(popup) = &self.popup else {
			return;
		};
		// A card's menu: each ability's cost and effect as rules text, and why a dimmed one
		// cannot be used.
		popup.draw_rows(
			&self.painter,
			canvas,
			(self.width, self.height),
			self.hover_point,
			|item| item.note.is_none(),
			|item, rect, _| {
				let ink = if item.note.is_some() {
					theme::ink_muted()
				} else {
					theme::ink()
				};
				let note = item.note.as_deref().unwrap_or_default();
				let (laid, noted) = self.menu_row(item, rect.width(), ink);
				let under = if !note.is_empty() && noted == 0.0 {
					super::cardmenu::MENU_NOTE_H
				} else {
					0.0
				};
				canvas.save();
				canvas.clip_rect(rect, None, true);
				let left = rect.left + super::cardmenu::MENU_TEXT_LEFT;
				let top = rect.top + ((rect.height() - laid.0.height() - under) / 2.0).max(0.0);
				self.painter
					.paint_rules(canvas, &laid, Point::new(left, top));
				canvas.restore();
				if under > 0.0 {
					let line = Rect::from_xywh(
						left,
						top + laid.0.height(),
						rect.right - 12.0 - left,
						under,
					);
					self.painter.draw(
						canvas,
						note,
						line,
						Look::new(theme::TEXT_XS, theme::ink_muted()),
					);
				} else if !note.is_empty() {
					self.painter.label(
						canvas,
						note,
						rect.right - 12.0 - noted + 10.0,
						rect.center_y() + 4.0,
						theme::TEXT_XS,
						theme::ink_muted(),
					);
				}
			},
		);
	}
}

/// How the board's elements are drawn this frame: the element a hovered list row names, the
/// card held by a drag, the hand's fan and its lifted card, and whether the hand's cards that
/// can't be played are darker (not while a question waits).
struct Lit {
	hovered_anchor: Option<Key>,
	hand: Hand<Key>,
	dim_hand: bool,
}

impl Lit {
	/// Turns the canvas for the hand card `key` drawn at `rect`: lifted and grown under the
	/// pointer (then true), else tilted in the fan. Other elements stay as they are.
	fn turn(&self, canvas: &Canvas, hand: &[Key], key: Key, rect: Rect) -> bool {
		let pose = match hand.iter().position(|hand| *hand == key) {
			Some(index) => self.hand.pose(key, index, hand.len()),
			None => Pose::Flat,
		};
		cardkit::hand::turn(canvas, rect, pose);
		pose == Pose::Lifted
	}
}

/// The dashed accent border of a place you can pick, thicker under the pointer.
fn dashed_mat(canvas: &Canvas, rect: Rect, hovered: bool) {
	canvas.draw_rrect(
		paint::rounded(rect, crate::cardkit::sizes::RADIUS_MAT),
		&ui::dashed(theme::accent(), if hovered { 2.5 } else { 1.5 }),
	);
}

/// The question window's header layout: the source card and its thumb's size, where the text
/// starts and how wide and tall it is, and the source's rules text, laid.
struct AskParts {
	card: Option<arbiter_x_kernel_rift::cards::CardDef>,
	thumb_size: (f32, f32),
	text_left: f32,
	text_w: f32,
	text_h: f32,
	rules: Option<std::rc::Rc<paint::Laid>>,
	/// The question, with the cards it names as links, and the lines that stand in its
	/// place (`Question::lines`), laid.
	asked: String,
	lines: Vec<std::rc::Rc<paint::Laid>>,
}

/// A card or a card's back: drawn turned in a wider rect (`spent::draw`).
fn is_card(element: &Element) -> bool {
	matches!(element.kind, Kind::Card { .. } | Kind::Back)
}

thread_local! {
	static START: Instant = Instant::now();
}

/// "Recycle 2:  [Fury] [Fury] Fury · [Body] Body": the runes a Power payment recycles, one
/// rune icon each, grouped and named by domain (rules text: the domains draw as their icons).
/// For each domain recycled, the runes of it you have and how many stay: "[Fury] 3 → 2".
fn rune_counts(board: &board::Board, recycle: &[arbiter_x_kernel_rift::cards::Domain]) -> String {
	let have = board
		.elements
		.iter()
		.find_map(|element| match &element.kind {
			Kind::Hero(info) if info.player == me() => Some(info.rune_domains.clone()),
			_ => None,
		})
		.unwrap_or_default();
	let mut domains = recycle.to_vec();
	domains.sort();
	domains.dedup();
	domains
		.iter()
		.map(|domain| {
			let owned = have
				.iter()
				.find(|(each, _)| each == domain)
				.map_or(0, |(_, count)| *count);
			let used = recycle.iter().filter(|each| *each == domain).count();
			format!("[{domain:?}] {owned} → {}", owned.saturating_sub(used))
		})
		.collect::<Vec<_>>()
		.join("   ")
}

fn rune_label(recycle: &[arbiter_x_kernel_rift::cards::Domain]) -> String {
	let mut sorted = recycle.to_vec();
	sorted.sort();
	let mut groups: Vec<String> = Vec::new();
	for (index, domain) in sorted.iter().enumerate() {
		if index > 0 && sorted[index - 1] == *domain {
			continue;
		}
		let count = sorted.iter().filter(|seen| *seen == domain).count();
		let icons = vec![format!("[{domain:?}]"); count].join(" ");
		groups.push(format!("{icons} {domain:?}"));
	}
	format!("Recycle {}:   {}", recycle.len(), groups.join("  ·  "))
}

/// The artist of a zoomed card, in a tooltip just under it (above it when there is no room).
fn art_credit(painter: &Painter, canvas: &Canvas, card: &CardId, rect: Rect, screen: Rect) {
	let Some(artist) = painter.art.as_ref().and_then(|art| art.artist(card)) else {
		return;
	};
	// The tooltip sits 36 above its anchor and is 28 high.
	let below = rect.bottom + 8.0 + 36.0;
	let y = if below <= screen.bottom - 4.0 {
		below
	} else {
		rect.top - 8.0
	};
	ui::tooltip(
		painter,
		canvas,
		Point::new(rect.center_x(), y),
		&format!("Art: {artist}"),
		screen,
	);
}

/// The react panel's emblem: its radius, and how far the panel grows upward to seat it.
const EMBLEM_RADIUS: f32 = 26.0;
const EMBLEM_ROOM: f32 = 14.0;

/// The chip of what is picked at `key`: "Picked", with its order among the cards picked when
/// there are several (a place chosen beside them does not count). A card picked for something
/// else than a target says it instead (`Board::roles`).
fn pick_label(picked: &[(Key, usize)], roles: &[(Key, &'static str)], key: Key) -> Option<String> {
	picked.iter().find(|(at, _)| *at == key)?;
	let role = |at: &Key| roles.iter().find(|(card, _)| card == at);
	if let Some((_, word)) = role(&key) {
		return Some((*word).to_string());
	}
	let cards = || {
		picked
			.iter()
			.filter(|(at, _)| matches!(at, Key::Object(_)) && role(at).is_none())
			.enumerate()
	};
	let orders: Vec<String> = cards()
		.filter(|(_, (at, _))| *at == key)
		.map(|(order, _)| (order + 1).to_string())
		.collect();
	Some(if orders.is_empty() || cards().count() < 2 {
		"Picked".to_string()
	} else {
		format!("Picked {}", orders.join(" · "))
	})
}

/// How long the loading screen waits for the table's painting (`scenes_awaited`).
const SCENES_WAIT: Duration = Duration::from_secs(6);

/// The battlefield whose painting is the table's ground.
const GROUND: &str = "rb:rad-160-167";

/// Marks the panel of the player whose turn it is: a faint ivory wash and a brighter hairline.
fn turn_wash(canvas: &Canvas, rect: Rect, radius: f32) {
	let shape = paint::rounded(rect, radius);
	canvas.draw_rrect(shape, &paint::fill(crate::riftbound::theme::TURN_WASH));
	canvas.draw_rrect(
		shape,
		&paint::stroke(crate::riftbound::theme::TURN_EDGE, theme::LINE_HAIR_W),
	);
}
