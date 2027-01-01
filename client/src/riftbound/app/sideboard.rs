//! The sideboarding panel between two games of a match: your deck and its sideboard as rows,
//! two of them tapped to swap. What it follows is `arbiter_x_play_rift::kickoff`.

use super::kickoff::{Kickoff, KickoffButton};
use super::*;
use crate::text::Look;
use crate::theme;
use arbiter_x_kernel::CardId;
use arbiter_x_kernel_rift::CardPool;

/// A row of the sideboarding panel.
pub struct SideRow {
	pub rect: Rect,
	/// In the sideboard (else in the Main Deck).
	pub side: bool,
	/// The card; none for the part's title.
	pub card: Option<CardId>,
	pub count: usize,
	/// The Chosen Champion's row.
	pub champion: bool,
	/// Where a tap opens the card.
	pub eye: Rect,
}

/// The parts of the sideboarding panel.
pub struct SidingRects {
	pub panel: Rect,
	pub rows: Vec<SideRow>,
	/// The button that takes the next champion, when the deck has several.
	pub champion: Option<Rect>,
	pub reset: Rect,
	pub done: Rect,
}

/// A row before it is placed: in the sideboard, its card (none for a title), its copies, the
/// Chosen Champion's.
type Listed = (bool, Option<CardId>, usize, bool);

/// A column narrower than this is not opened.
const COLUMN: f32 = 190.0;
const COLUMN_GAP: f32 = 14.0;
/// A row's height and the space under it; rows shrink down to `STEP_MIN` on a small screen.
const STEP: f32 = 30.0;
const STEP_MIN: f32 = 17.0;

impl App {
	/// The card pool, without copying it.
	fn side_pool(&self) -> std::borrow::Cow<'_, CardPool> {
		match &self.cards {
			Cards::Pack(catalog) => std::borrow::Cow::Borrowed(catalog.pool()),
			#[cfg(feature = "test-cards")]
			Cards::Test => std::borrow::Cow::Owned(CardPool::test_pool()),
		}
	}

	/// The sideboarding panel: your deck and its sideboard as rows, in as many columns as fit.
	pub fn siding_rects(&self) -> Option<SidingRects> {
		let kickoff = self.kickoff.as_ref().filter(|kickoff| kickoff.siding())?;
		let pool = self.side_pool();
		let deck = kickoff.deck_of(me());
		let width = 980.0f32.min(self.width - 24.0);
		let panel = Rect::from_ltrb(
			self.width / 2.0 - width / 2.0,
			self.safe.0 + 36.0,
			self.width / 2.0 + width / 2.0,
			self.height - self.safe.1 - 36.0,
		);
		let inner = panel.with_inset((24.0, 0.0));
		let button_top = panel.bottom - 22.0 - theme::BUTTON_PRIMARY_H;
		let gap = 12.0;
		let (champions, _) = kickoff.side_champions(&pool);
		let buttons = if champions.len() > 1 { 3.0 } else { 2.0 };
		let button_w = ((inner.width() - gap * (buttons - 1.0)) / buttons).min(280.0);
		let button = |x: f32| Rect::from_xywh(x, button_top, button_w, theme::BUTTON_PRIMARY_H);
		let reset = button(inner.left);
		let done = button(inner.right - button_w);
		let champion = (champions.len() > 1).then(|| button(inner.center_x() - button_w / 2.0));
		// The rows: the Main Deck (its Chosen Champion first), then the sideboard in a column
		// of its own.
		let mut parts: [Vec<Listed>; 2] = [Vec::new(), Vec::new()];
		parts[0].push((false, None, deck.main_deck.len() + 1, false));
		parts[0].push((false, Some(deck.champion.clone()), 1, true));
		for (count, card) in crate::riftbound::deckbuild::grouped(&pool, &deck.main_deck) {
			parts[0].push((false, Some(card.id.clone()), count, false));
		}
		parts[1].push((true, None, deck.sideboard.len(), false));
		for (count, card) in crate::riftbound::deckbuild::grouped(&pool, &deck.sideboard) {
			parts[1].push((true, Some(card.id.clone()), count, false));
		}
		let area = Rect::from_ltrb(
			inner.left,
			panel.top + 112.0,
			inner.right,
			button_top - 40.0,
		);
		let most = (((area.width() + COLUMN_GAP) / (COLUMN + COLUMN_GAP)).floor() as usize).max(2);
		let columns = |per: usize| {
			parts
				.iter()
				.map(|part| part.len().div_ceil(per))
				.sum::<usize>()
		};
		let mut per = ((area.height() / STEP).floor() as usize).max(1);
		while columns(per) > most && area.height() / (per + 1) as f32 >= STEP_MIN {
			per += 1;
		}
		let step = (area.height() / per as f32).min(STEP);
		let count = columns(per).max(2);
		let column_w =
			((area.width() - COLUMN_GAP * (count as f32 - 1.0)) / count as f32).min(300.0);
		let left =
			area.center_x() - (column_w * count as f32 + COLUMN_GAP * (count as f32 - 1.0)) / 2.0;
		let mut rows = Vec::new();
		let mut column = 0;
		for part in parts {
			let used = part.len().div_ceil(per);
			for (at, (side, card, count, champion)) in part.into_iter().enumerate() {
				let rect = Rect::from_xywh(
					left + (column + at / per) as f32 * (column_w + COLUMN_GAP),
					area.top + (at % per) as f32 * step,
					column_w,
					step - 3.0,
				);
				let eye = Rect::from_ltrb(
					rect.right - rect.height() - 6.0,
					rect.top,
					rect.right,
					rect.bottom,
				);
				rows.push(SideRow {
					rect,
					side,
					card,
					count,
					champion,
					eye,
				});
			}
			column += used;
		}
		Some(SidingRects {
			panel,
			rows,
			champion,
			reset,
			done,
		})
	}

	/// A row of the sideboarding panel is tapped (`eye`: on its eye, which opens the card).
	fn siding_row(&mut self, index: u16, eye: bool) {
		let Some(row) = self
			.siding_rects()
			.and_then(|rects| rects.rows.into_iter().nth(usize::from(index)))
		else {
			return;
		};
		let Some(card) = row.card else {
			return;
		};
		if eye {
			self.inspect = Some(crate::riftbound::inspect::Inspect { card, live: None });
			self.sheet.reset();
			return;
		}
		let pool = self.side_pool().into_owned();
		let Some(kickoff) = &mut self.kickoff else {
			return;
		};
		if row.champion {
			// The Chosen Champion is no row to swap: say how it changes.
			kickoff
				.side_note("The Chosen Champion stays in the deck: take another champion first.");
		} else {
			kickoff.side_pick(&pool, row.side, &card);
		}
	}

	/// What a row, its eye, Done, Reset and the champion's button do (the others are not the
	/// sideboard's).
	pub(super) fn siding_press(&mut self, button: KickoffButton) {
		match button {
			KickoffButton::SideRow(index) => return self.siding_row(index, false),
			KickoffButton::SideEye(index) => return self.siding_row(index, true),
			_ => {}
		}
		let pool = self.side_pool().into_owned();
		let Some(kickoff) = self
			.kickoff
			.as_mut()
			.filter(|kickoff| kickoff.siding() && !kickoff.sided(me()))
		else {
			return;
		};
		match button {
			KickoffButton::SideDone => {
				kickoff.side_done(me());
				kickoff.side_send();
			}
			KickoffButton::SideReset => kickoff.side_reset(),
			KickoffButton::SideChampion => kickoff.side_champion(&pool),
			KickoffButton::First
			| KickoffButton::Second
			| KickoffButton::Start
			| KickoffButton::Field(_)
			| KickoffButton::SideRow(_)
			| KickoffButton::SideEye(_) => {}
		}
	}

	pub(super) fn draw_siding(&self, canvas: &Canvas, kickoff: &Kickoff) {
		let Some(rects) = self.siding_rects() else {
			return;
		};
		let painter = &self.painter;
		let pool = self.side_pool();
		let panel = rects.panel;
		ui::panel(canvas, panel, true);
		painter.draw(
			canvas,
			"Sideboard",
			Rect::from_xywh(panel.left, panel.top + 22.0, panel.width(), 40.0),
			Look::new(theme::TYPE_DISPLAY * 0.8, theme::ink())
				.display()
				.center(),
		);
		let waiting = kickoff.sided(me());
		let has_side = !waiting || rects.rows.iter().any(|row| row.side && row.card.is_some());
		let help = if !waiting && panel.width() < 640.0 {
			"Tap a card on each side to swap them.".to_string()
		} else if !waiting {
			"Tap a card of the deck and a card of the sideboard to swap them. Your saved deck does not change."
				.to_string()
		} else if has_side {
			format!(
				"Your deck is ready. Waiting for {}…",
				crate::riftbound::session::opponent()
			)
		} else {
			format!(
				"Your deck has no sideboard. Waiting for {}…",
				crate::riftbound::session::opponent()
			)
		};
		painter.draw(
			canvas,
			&help,
			Rect::from_xywh(
				panel.left + 16.0,
				panel.top + 68.0,
				panel.width() - 32.0,
				22.0,
			),
			Look::new(theme::TEXT_BODY, theme::ink_muted()).center(),
		);
		let picked = kickoff.side_picked();
		let kit = arbiter_x_kit::widgets::Ui::new(canvas, painter, &self.panels, self.frame);
		let hit = |button: KickoffButton| super::pause::Panel::Kickoff(button);
		for (index, row) in rects.rows.iter().enumerate() {
			let rect = row.rect;
			let size = (rect.height() * 0.56).clamp(theme::TEXT_XS, theme::TEXT_BODY);
			let Some(card) = &row.card else {
				let title = if row.side { "Sideboard" } else { "Main Deck" };
				painter.draw(
					canvas,
					title,
					rect.with_inset((4.0, 0.0)),
					Look::new(size + 1.0, theme::ink()).bold(),
				);
				painter.draw(
					canvas,
					&row.count.to_string(),
					rect.with_inset((4.0, 0.0)),
					Look::new(size, theme::ink_muted()).bold().right(),
				);
				continue;
			};
			let shape = paint::rounded(rect, theme::RADIUS_BUTTON_SMALL.min(rect.height() / 3.0));
			let chosen = picked == Some(&(row.side, card.clone())) && !row.champion;
			// A row is a button until you are done; its eye stays one, over it.
			let hovered = !waiting
				&& kit
					.spot(rect, hit(KickoffButton::SideRow(index as u16)))
					.hover;
			let eyed = kit
				.spot(row.eye, hit(KickoffButton::SideEye(index as u16)))
				.hover;
			canvas.draw_rrect(
				shape,
				&paint::fill(if hovered || (eyed && !waiting) {
					theme::press_fill()
				} else {
					theme::control_fill()
				}),
			);
			if chosen {
				canvas.draw_rrect(shape, &paint::stroke(theme::accent(), 2.0));
			}
			// A card that came in from the other part since the match started.
			let gain = if row.champion {
				0
			} else {
				kickoff.side_gain(row.side, card)
			};
			let ink = if waiting {
				theme::ink_muted()
			} else if gain > 0 {
				theme::good()
			} else {
				theme::ink()
			};
			let name = pool.get(card).map_or("?", |def| def.name.as_str());
			let label = if row.champion && rect.width() < 240.0 {
				format!("{name}  ·  Champion")
			} else if row.champion {
				format!("{name}  ·  Chosen Champion")
			} else {
				format!("{}  {name}", row.count)
			};
			painter.draw(
				canvas,
				&label,
				Rect::from_ltrb(rect.left + 8.0, rect.top, row.eye.left - 2.0, rect.bottom),
				Look::new(size, ink).weight(row.champion || gain > 0),
			);
			ui::eye_icon(
				canvas,
				Point::new(row.eye.center_x(), row.eye.center_y()),
				(rect.height() * 0.55).min(15.0),
				theme::ink_muted(),
				false,
			);
		}
		if let Some(note) = kickoff.side_refused() {
			painter.draw(
				canvas,
				note,
				Rect::from_xywh(
					panel.left + 16.0,
					rects.done.top - 32.0,
					panel.width() - 32.0,
					22.0,
				),
				Look::new(theme::TEXT_BODY, theme::warning()).center(),
			);
		}
		if waiting {
			return;
		}
		kit.button(
			rects.reset,
			"Reset",
			Style::Normal,
			hit(KickoffButton::SideReset),
		);
		if let Some(rect) = rects.champion {
			let name = pool
				.get(&kickoff.deck_of(me()).champion)
				.map_or("", |def| def.name.as_str());
			let label = if rect.width() < 230.0 {
				"Champion ›".to_string()
			} else {
				format!("Champion: {name} ›")
			};
			kit.button(
				rect,
				&label,
				Style::Normal,
				hit(KickoffButton::SideChampion),
			);
		}
		kit.button(
			rects.done,
			"Done",
			Style::Primary,
			hit(KickoffButton::SideDone),
		);
	}
}
