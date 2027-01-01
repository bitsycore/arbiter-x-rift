//! The panels before a game: the battlefields of a match, then who goes first by the dice or
//! by the choice of the last game's loser. What they follow is `arbiter_x_play_rift::kickoff`;
//! the sideboarding's panel is `sideboard.rs`.

use super::*;
use crate::text::Look;
use crate::theme;
use arbiter_x_kernel::{CardId, PlayerId};

pub use crate::riftbound::Series;
pub use arbiter_x_play_rift::kickoff::Kickoff;
use arbiter_x_play_rift::kickoff::{BOT_PICK, ROLL, Step};

/// The buttons of the panels before a game: who goes first, and the sideboarding's.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum KickoffButton {
	First,
	Second,
	/// The bot's choice, without waiting for it.
	Start,
	SideReset,
	SideChampion,
	SideDone,
	/// A battlefield of yours to bring: its place among them.
	Field(u16),
	/// A row of the sideboarding panel to swap (its place among the rows), and its eye,
	/// which opens the card.
	SideRow(u16),
	SideEye(u16),
}

/// A battlefield to choose on the panel: the card, where it is, whether it may be brought.
pub struct FieldRect {
	pub card: CardId,
	pub rect: Rect,
	pub free: bool,
}

/// The parts of the dice panel: the panel, then the two answer buttons (yours: "I go first"
/// and "Opponent goes first"; the bot's: one Start button, in the first slot).
pub struct KickoffRects {
	pub panel: Rect,
	pub first: Rect,
	pub second: Rect,
	/// The bot's Start button, centered.
	pub start: Rect,
}

impl App {
	/// Starts a game, by the dice when the host asks for them (`dice_roll`), at once otherwise.
	pub(super) fn begin(
		&mut self,
		setup: GameSetup,
		names: [String; 2],
		bot: BotKind,
		seed: u64,
	) -> Result<(), String> {
		crate::riftbound::session::set_seat(PlayerId(0));
		crate::riftbound::session::set_opponent("Opponent");
		if !self.dice_roll {
			let mut session = Session::new(self.pool(), setup, seed, bot, names)?;
			if self.watch {
				session.watch();
			}
			self.enter(session);
			return Ok(());
		}
		let kickoff =
			Kickoff::against_bot(setup, names, bot, seed, self.series.as_mut(), self.watch);
		// Two bots: nothing is asked, the dice's winner (or the last game's loser) goes first.
		if self.watch {
			let first = if kickoff.you_won() { me() } else { them() };
			self.kickoff = Some(kickoff);
			self.show_kickoff();
			self.kickoff_go(first);
			return Ok(());
		}
		self.kickoff = Some(kickoff);
		self.show_kickoff();
		Ok(())
	}

	/// The next game of the match: the same decks and players, the next seed (on the local
	/// network, both players go on by themselves; the link is kept).
	pub fn next_game(&mut self) {
		// Not before a match taken up again stands as the other player's.
		if self.session.as_ref().is_some_and(|session| session.syncing) {
			return;
		}
		let Some(mut session) = self.session.take() else {
			return;
		};
		self.watch = session.watched();
		self.finish_hidden = false;
		self.saved_game = false;
		self.seen_turn = None;
		self.clear_motion();
		if let Some(kickoff) = Kickoff::next(&mut session, self.series.as_mut()) {
			self.kickoff = Some(kickoff);
			self.show_kickoff();
			return;
		}
		// A match against a person whose link is gone has no next game: never one against a
		// bot in their place (the seats would not even be the same).
		if session.on_lan {
			self.series = None;
			self.session = Some(session);
			self.new_game();
			return;
		}
		let (setup, names) = (session.setup.clone(), session.deck_names.clone());
		if let Err(error) = self.begin(setup, names, session.bot_kind, session.seed + 1) {
			self.set_status(&error);
		}
	}

	pub(super) fn show_kickoff(&mut self) {
		self.keep_unfinished();
		// An online game left for another one is over: nothing to come back to.
		if self.session.as_ref().is_some_and(|session| session.online)
			&& let Cards::Pack(catalog) = &self.cards
		{
			self.autosave
				.remove(crate::riftbound::history::current_path(&catalog.user_dir));
		}
		self.session = None;
		self.board = None;
		self.pause = false;
		self.screen = Screen::Game;
		self.front.resumable = false;
	}

	/// The game starts with `first` going first.
	fn kickoff_go(&mut self, first: PlayerId) {
		let Some(kickoff) = self.kickoff.take() else {
			return;
		};
		let made = kickoff.start(self.pool(), first);
		match made {
			Ok(mut session) => {
				if self.watch && !session.on_lan {
					session.watch();
				}
				self.enter(session)
			}
			Err(error) => {
				self.open_menu();
				self.front.say(format!("The game can't start: {error}"));
			}
		}
	}

	/// The battlefields you choose from, on the panel (none once the dice are next).
	pub fn kickoff_fields(&self) -> Vec<FieldRect> {
		let Some(kickoff) = self.kickoff.as_ref().filter(|kickoff| kickoff.choosing()) else {
			return Vec::new();
		};
		let panel = self.kickoff_rects().panel;
		let fields = kickoff.fields_of(me());
		let gap = 14.0;
		let count = fields.len().max(1) as f32;
		let width = ((panel.width() - 48.0 - gap * (count - 1.0)) / count).min(240.0);
		let height = width * board::CARD_RATIO;
		let total = width * count + gap * (count - 1.0);
		let left = panel.center_x() - total / 2.0;
		fields
			.into_iter()
			.enumerate()
			.map(|(index, (card, free))| FieldRect {
				card,
				rect: Rect::from_xywh(
					left + index as f32 * (width + gap),
					panel.top + 112.0,
					width,
					height,
				),
				free,
			})
			.collect()
	}

	pub fn kickoff_rects(&self) -> KickoffRects {
		let choosing = self.kickoff.as_ref().is_some_and(Kickoff::choosing);
		let width = if choosing { 820.0f32 } else { 560.0 }.min(self.width - 32.0);
		let panel = if choosing {
			Rect::from_xywh(self.width / 2.0 - width / 2.0, 210.0, width, 430.0)
		} else {
			Rect::from_xywh(self.width / 2.0 - width / 2.0, 250.0, width, 380.0)
		};
		let button_w = (width - 48.0 - 12.0) / 2.0;
		let top = panel.bottom - 24.0 - theme::BUTTON_PRIMARY_H;
		let first = Rect::from_xywh(panel.left + 24.0, top, button_w, theme::BUTTON_PRIMARY_H);
		let second = Rect::from_xywh(first.right + 12.0, top, button_w, theme::BUTTON_PRIMARY_H);
		let start = Rect::from_xywh(
			panel.center_x() - button_w / 2.0,
			top,
			button_w,
			theme::BUTTON_PRIMARY_H,
		);
		KickoffRects {
			panel,
			first,
			second,
			start,
		}
	}

	/// The buttons on the panel now, each with where it is.
	pub(super) fn kickoff_buttons(&self) -> Vec<(KickoffButton, Rect)> {
		let Some(kickoff) = &self.kickoff else {
			return Vec::new();
		};
		if kickoff.choosing() {
			// Yours to bring, until one is chosen.
			if kickoff.picked(me()).is_some() {
				return Vec::new();
			}
			return self
				.kickoff_fields()
				.iter()
				.enumerate()
				.filter(|(_, field)| field.free)
				.map(|(index, field)| (KickoffButton::Field(index as u16), field.rect))
				.collect();
		}
		if kickoff.siding() {
			let Some(rects) = self.siding_rects() else {
				return Vec::new();
			};
			// A card opens from its eye, also once you are done; the rest waits then.
			let waiting = kickoff.sided(me());
			let mut buttons = Vec::new();
			let rows = rects.rows.iter().enumerate();
			for (index, row) in rows.filter(|(_, row)| row.card.is_some()) {
				if !waiting {
					buttons.push((KickoffButton::SideRow(index as u16), row.rect));
				}
				buttons.push((KickoffButton::SideEye(index as u16), row.eye));
			}
			if waiting {
				return buttons;
			}
			buttons.push((KickoffButton::SideReset, rects.reset));
			buttons.push((KickoffButton::SideDone, rects.done));
			if let Some(rect) = rects.champion {
				buttons.push((KickoffButton::SideChampion, rect));
			}
			return buttons;
		}
		let rects = self.kickoff_rects();
		if !kickoff.settled() {
			Vec::new()
		} else if kickoff.you_won() {
			vec![
				(KickoffButton::First, rects.first),
				(KickoffButton::Second, rects.second),
			]
		} else if kickoff.link.is_none() {
			vec![(KickoffButton::Start, rects.start)]
		} else {
			Vec::new()
		}
	}

	/// What a button of the panel does, while the panel shows it.
	pub(super) fn kickoff_press(&mut self, button: KickoffButton) {
		if !self
			.kickoff_buttons()
			.iter()
			.any(|(shown, _)| *shown == button)
		{
			return;
		}
		match button {
			KickoffButton::First | KickoffButton::Second => {
				let first = if button == KickoffButton::First {
					me()
				} else {
					them()
				};
				if let Some(kickoff) = &mut self.kickoff {
					kickoff.choose_first(first);
				}
				self.kickoff_go(first);
			}
			KickoffButton::Start => {
				if let Some(pick) = self.kickoff.as_ref().map(Kickoff::bot_pick) {
					self.kickoff_go(pick);
				}
			}
			KickoffButton::Field(index) => {
				let field = self.kickoff_fields().into_iter().nth(usize::from(index));
				if let (Some(field), Some(kickoff)) = (field, &mut self.kickoff) {
					kickoff.bring(&field.card);
				}
			}
			KickoffButton::SideReset
			| KickoffButton::SideChampion
			| KickoffButton::SideDone
			| KickoffButton::SideRow(_)
			| KickoffButton::SideEye(_) => self.siding_press(button),
		}
	}

	/// Moves the choices before a game on: it starts, or there is none. True when what is
	/// shown changed.
	pub(super) fn kickoff_tick(&mut self) -> bool {
		let Some(mut kickoff) = self.kickoff.take() else {
			return false;
		};
		let before = kickoff.changes();
		let step = kickoff.tick(|| self.pool(), self.series.as_ref());
		let changed = kickoff.changes() != before;
		self.kickoff = Some(kickoff);
		match step {
			Step::Waits => return changed,
			Step::Starts(first) => self.kickoff_go(first),
			Step::Left(why) => {
				self.open_menu();
				self.front.say(why);
			}
		}
		true
	}

	pub(super) fn draw_kickoff(&self, canvas: &Canvas) {
		let Some(kickoff) = &self.kickoff else {
			return;
		};
		if kickoff.choosing() {
			return self.draw_fields(canvas, kickoff);
		}
		if kickoff.siding() {
			return self.draw_siding(canvas, kickoff);
		}
		let painter = &self.painter;
		let rects = self.kickoff_rects();
		let panel = rects.panel;
		ui::panel(canvas, panel, true);
		painter.draw(
			canvas,
			"Who goes first?",
			Rect::from_xywh(panel.left, panel.top + 26.0, panel.width(), 40.0),
			Look::new(theme::TYPE_DISPLAY * 0.8, theme::ink())
				.display()
				.center(),
		);
		let ties = kickoff.tries - 1;
		let rule = match ties {
			_ if kickoff.by_loser() => {
				"The loser of the game before chooses who starts.".to_string()
			}
			_ if !kickoff.settled() => "The higher die chooses who starts.".to_string(),
			0 => "The higher die chooses who starts.".to_string(),
			1 => "A tie: the dice were rolled again.".to_string(),
			n => format!("{n} ties: the dice were rolled again."),
		};
		painter.draw(
			canvas,
			&rule,
			Rect::from_xywh(panel.left, panel.top + 70.0, panel.width(), 22.0),
			Look::new(theme::TYPE_BODY + 1.0, theme::ink_muted()).center(),
		);
		// No dice from the second game on: the two battlefields just chosen show in their place.
		if kickoff.by_loser() {
			let (w, gap) = (190.0f32.min((panel.width() - 60.0) / 2.0), 16.0);
			let h = w * board::CARD_RATIO;
			let pool = self.pool();
			for (side, seat) in [me(), them()].into_iter().enumerate() {
				let Some(card) = kickoff.picked(seat) else {
					continue;
				};
				let rect = Rect::from_xywh(
					panel.center_x() - w - gap / 2.0 + side as f32 * (w + gap),
					panel.top + 104.0,
					w,
					h,
				);
				let shape = paint::rounded(rect, 6.0);
				canvas.draw_rrect(shape, &paint::fill(theme::card_body()));
				if let Some(image) = painter.image(card, canvas, rect, Rect::from_wh(1.0, 1.0)) {
					canvas.save();
					canvas.clip_rrect(shape, None, true);
					paint::draw_cover(canvas, &image, Rect::from_wh(1.0, 1.0), rect, 1.0);
					canvas.restore();
				}
				canvas.draw_rrect(shape, &paint::stroke(theme::line_soft(), 1.0));
				painter.draw(
					canvas,
					pool.get(card)
						.map_or("Battlefield", |def| def.name.as_str()),
					Rect::from_xywh(rect.left, rect.bottom + 6.0, rect.width(), 18.0),
					Look::new(theme::TYPE_BODY, theme::ink()).bold().center(),
				);
			}
		}
		// The dice: tumbling, then settled; the winner's lifts and the loser's dims.
		let elapsed = kickoff.rolling();
		let settled = kickoff.settled();
		let t = (elapsed.as_secs_f32() / ROLL.as_secs_f32()).min(1.0);
		let size = 92.0;
		let centers = [
			Point::new(panel.center_x() - 90.0, panel.top + 170.0),
			Point::new(panel.center_x() + 90.0, panel.top + 170.0),
		];
		let colors = [
			paint::domain_color(arbiter_x_kernel_rift::cards::Domain::Mind),
			theme::damage(),
		];
		let labels = ["You".to_string(), crate::riftbound::session::opponent()];
		let frame = (elapsed.as_millis() / 70) as u64;
		let dice = if kickoff.by_loser() { 0 } else { 2 };
		for side in 0..dice {
			let face = if settled {
				kickoff.rolls[side]
			} else {
				((frame * 7 + side as u64 * 3 + frame / 3) % 6 + 1) as u8
			};
			let won = settled && (side == 0) == kickoff.you_won();
			// It spins down as it settles, and bounces a little.
			let spin = (1.0 - t).powi(2) * 540.0 * if side == 0 { 1.0 } else { -1.0 };
			let hop = if settled {
				0.0
			} else {
				-(t * std::f32::consts::PI * 3.0).sin().abs() * 18.0 * (1.0 - t)
			};
			let lift = if won { -6.0 } else { 0.0 };
			let center = Point::new(centers[side].x, centers[side].y + hop + lift);
			let alpha = if settled && !won { 0.45 } else { 1.0 };
			canvas.save_layer_alpha_f(
				Rect::from_xywh(center.x - size, center.y - size, size * 2.0, size * 2.0),
				alpha,
			);
			crate::cardkit::marks::die(canvas, center, size, face, colors[side], spin);
			canvas.restore();
			if won {
				ui::glow(
					canvas,
					paint::rounded(
						Rect::from_xywh(center.x - size / 2.0, center.y - size / 2.0, size, size),
						size * 0.2,
					),
					paint::with_alpha(theme::accent(), 0.8),
					theme::ACT_GLOW,
				);
			}
			painter.draw(
				canvas,
				&labels[side],
				Rect::from_xywh(centers[side].x - 80.0, centers[side].y + 62.0, 160.0, 22.0),
				Look::new(
					theme::TYPE_BODY + 2.0,
					if settled && !won {
						theme::ink_muted()
					} else {
						theme::ink()
					},
				)
				.bold()
				.center(),
			);
		}
		if !settled {
			return;
		}
		let result = if kickoff.by_loser() && kickoff.you_won() {
			"You lost the last game: choose who goes first.".to_string()
		} else if kickoff.by_loser() && kickoff.link.is_some() {
			format!(
				"{} lost the last game and is choosing who goes first…",
				crate::riftbound::session::opponent()
			)
		} else if kickoff.by_loser() {
			"The opponent lost the last game and goes first.".to_string()
		} else if kickoff.you_won() {
			"You won the roll: choose who goes first.".to_string()
		} else if kickoff.link.is_some() {
			format!(
				"{} won the roll and is choosing who goes first…",
				crate::riftbound::session::opponent()
			)
		} else {
			let pick = if kickoff.bot_pick() == me() {
				"sends you first"
			} else {
				"goes first"
			};
			format!("The opponent won the roll and {pick}.")
		};
		painter.draw(
			canvas,
			&result,
			Rect::from_xywh(panel.left, rects.first.top - 40.0, panel.width(), 24.0),
			Look::new(theme::TYPE_BODY + 2.0, theme::ink()).center(),
		);
		let kit = arbiter_x_kit::widgets::Ui::new(canvas, painter, &self.panels, self.frame);
		let hit = |button: KickoffButton| super::pause::Panel::Kickoff(button);
		if kickoff.you_won() {
			kit.button(
				rects.first,
				"I go first",
				Style::Primary,
				hit(KickoffButton::First),
			);
			kit.button(
				rects.second,
				&format!("{} goes first", crate::riftbound::session::opponent()),
				Style::Normal,
				hit(KickoffButton::Second),
			);
		} else if kickoff.link.is_none() {
			let left = (ROLL + BOT_PICK).saturating_sub(elapsed);
			kit.button(
				rects.start,
				&format!("Start ({:.0})", left.as_secs_f32().ceil()),
				Style::Primary,
				hit(KickoffButton::Start),
			);
		}
	}

	/// The battlefields panel of a match: your three as cards (those already brought dimmed),
	/// the one you chose lit, and whether the other player has chosen.
	fn draw_fields(&self, canvas: &Canvas, kickoff: &Kickoff) {
		let painter = &self.painter;
		let panel = self.kickoff_rects().panel;
		ui::panel(canvas, panel, true);
		painter.draw(
			canvas,
			"Choose your battlefield",
			Rect::from_xywh(panel.left, panel.top + 26.0, panel.width(), 40.0),
			Look::new(theme::TYPE_DISPLAY * 0.8, theme::ink())
				.display()
				.center(),
		);
		if let Some((game, best_of, wins)) = kickoff.in_match() {
			let (yours, theirs) = (wins[usize::from(me().0)], wins[usize::from(them().0)]);
			painter.draw(
				canvas,
				&format!(
					"Game {} of a best of {}  ·  You {yours} – {theirs} {}",
					game,
					best_of,
					crate::riftbound::session::opponent()
				),
				Rect::from_xywh(panel.left, panel.top + 70.0, panel.width(), 22.0),
				Look::new(theme::TYPE_BODY + 1.0, theme::ink_muted()).center(),
			);
		}
		let mine = kickoff.picked(me());
		let pool = self.pool();
		let mut bottom = panel.top + 112.0;
		let kit = arbiter_x_kit::widgets::Ui::new(canvas, painter, &self.panels, self.frame);
		for (index, field) in self.kickoff_fields().into_iter().enumerate() {
			let rect = field.rect;
			let shape = paint::rounded(rect, 6.0);
			let chosen = mine == Some(&field.card);
			// A battlefield still to choose is a button.
			let hit = super::pause::Panel::Kickoff(KickoffButton::Field(index as u16));
			let hovered = field.free && mine.is_none() && kit.spot(rect, hit).hover;
			let def = pool.get(&field.card);
			canvas.save_layer_alpha_f(
				rect.with_outset((8.0, 8.0)),
				if field.free && (mine.is_none() || chosen) {
					1.0
				} else {
					0.35
				},
			);
			// The card in the player's style: the clean face (name and text) or the printed one.
			match def {
				Some(def) => {
					paint::card_face(painter, canvas, rect, def, None, paint::CardSize::Full)
				}
				None => {
					canvas.draw_rrect(shape, &paint::fill(theme::card_body()));
				}
			}
			canvas.restore();
			if chosen {
				ui::pick_ring(canvas, shape);
			} else if hovered {
				ui::hover_glow(canvas, shape);
			}
			if field.free && mine.is_none() {
				kit.pressed(shape, &hit);
			}
			if !field.free {
				painter.draw(
					canvas,
					"Already played",
					Rect::from_xywh(rect.left, rect.bottom + 10.0, rect.width(), 16.0),
					Look::new(theme::TEXT_XS, theme::ink_muted()).center(),
				);
			}
			bottom = rect.bottom + 30.0;
		}
		// The other player's choice stays face down: the black back of a battlefield.
		let theirs = kickoff.picked(them()).is_some();
		let status = match (mine.is_some(), theirs) {
			(false, true) => format!(
				"{} has chosen. Choose yours.",
				crate::riftbound::session::opponent()
			),
			(false, false) => "Both players choose without seeing the other's.".to_string(),
			(true, _) => format!("Waiting for {}…", crate::riftbound::session::opponent()),
		};
		let row = Rect::from_xywh(
			panel.left,
			(bottom + 10.0).min(panel.bottom - 70.0),
			panel.width(),
			56.0,
		);
		let back = Rect::from_xywh(
			row.center_x() - 20.0,
			row.top,
			40.0,
			40.0 / board::CARD_RATIO,
		);
		if theirs {
			paint::card_back_of(canvas, back, crate::riftbound::art::BACK_DARK);
		} else {
			canvas.draw_rrect(
				paint::rounded(back, 4.0),
				&ui::dashed(theme::line_soft(), 1.0),
			);
		}
		painter.draw(
			canvas,
			&status,
			Rect::from_xywh(panel.left, back.bottom + 6.0, panel.width(), 20.0),
			Look::new(theme::TYPE_BODY + 1.0, theme::ink()).center(),
		);
	}
}
