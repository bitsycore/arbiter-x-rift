//! A finished game in numbers: who was ahead turn by turn, the two sides beside each other,
//! the cards that did most, and the key moments once they are asked for (`review.rs`).

use super::*;
use crate::cardkit::stats::{self as kit, HEAD_H, LEAD_H, SideRow, Turn};
use crate::riftbound::history::GameRecord;
use crate::riftbound::review::{self, Kind as Moment, Review};
use crate::riftbound::stats::{CardCount, GameStats, Side};
use arbiter_x_kit::layout::{Area, Cut, FILL};
use arbiter_x_kit::para::{Run, Set};
use arbiter_x_kit::theme::look;
use arbiter_x_kit::{cols, rows};
use arbiter_x_play::tally;

/// The game a page shows.
pub struct GamePage {
	pub record: GameRecord,
	/// Its numbers, or why it no longer plays again.
	pub stats: Result<GameStats, String>,
	pub review: Option<Review>,
}

const MOMENT_H: f32 = 58.0;
/// On a phone: the turn over what is said of it, each on two lines at most.
const MOMENT_TALL: f32 = 116.0;
/// The least the curve's scale spans on each side, in points: a close game looks close.
const LEAST_LEAD: f32 = 3.0;

fn side_rows(sides: &[Side; 2], points: [u32; 2]) -> Vec<SideRow> {
	let count = |of: fn(&Side) -> u32, label| {
		let [mine, theirs] = [&sides[0], &sides[1]].map(|side| of(side).to_string());
		(mine, label, theirs)
	};
	let mut rows = vec![
		(points[0].to_string(), "Points", points[1].to_string()),
		count(|side| side.conquer, "by conquering"),
		count(|side| side.hold, "by holding"),
	];
	if sides.iter().any(|side| side.other > 0) {
		rows.push(count(|side| side.other, "by card effects"));
	}
	let kinds = |side: &Side| format!("{} · {} · {}", side.units, side.spells, side.gear);
	let cost = |side: &Side| {
		if side.played() == 0 {
			"–".to_string()
		} else {
			format!("{:.1}", side.average_cost())
		}
	};
	rows.extend([
		count(|side| side.energy, "Energy spent"),
		count(|side| side.unused, "Energy left unused"),
		count(|side| side.power, "Power spent"),
		count(|side| side.recycled, "Runes recycled"),
		count(|side| side.drawn, "Cards drawn"),
		count(Side::played, "Cards played"),
		(kinds(&sides[0]), "Units · spells · gear", kinds(&sides[1])),
		(cost(&sides[0]), "Average cost", cost(&sides[1])),
		count(|side| side.left, "Cards left in hand"),
		count(|side| side.lost, "Units lost"),
		count(|side| side.damage, "Damage dealt"),
		count(|side| side.conquered, "Battlefields conquered"),
	]);
	rows
}

/// The cards of a side that did most, the best first.
fn standouts(side: &Side, most: usize) -> Vec<&CardCount> {
	let worth = |card: &CardCount| card.points * 4 + card.kills * 3 + card.damage;
	tally::standouts(&side.cards, most, worth)
}

/// "Helped score 5 · 2 kills · 3 damage".
fn deeds(card: &CardCount) -> String {
	let mut parts = Vec::new();
	if card.points > 0 {
		parts.push(format!("Helped score {}", card.points));
	}
	if card.kills > 0 {
		parts.push(plural(card.kills, "kill"));
	}
	if card.damage > 0 {
		parts.push(format!("{} damage", card.damage));
	}
	parts.join(" · ")
}

fn moment_height(moment: &review::Moment, tall: bool) -> f32 {
	if tall && !moment.text.is_empty() {
		MOMENT_TALL
	} else {
		MOMENT_H
	}
}

/// What happened in a turn, under the curve.
pub(super) fn turn_line(stats: &GameStats, index: usize) -> String {
	let turn = &stats.turns[index];
	let mut parts = vec![format!(
		"Turn {}, {}",
		turn.number,
		if turn.mine { "yours" } else { "theirs" }
	)];
	let sides = ["You", "They"];
	for (side, name) in sides.iter().enumerate() {
		if turn.points[side] > 0 {
			parts.push(format!("{name} scored {}", turn.points[side]));
		}
	}
	for (side, name) in sides.iter().enumerate() {
		if turn.lost[side] > 0 {
			parts.push(format!("{name} lost {}", plural(turn.lost[side], "unit")));
		}
	}
	if parts.len() == 1 {
		parts.push(plural(turn.played, "card") + " played");
	}
	parts.join(" · ")
}

impl Front {
	pub(super) fn draw_game(&self, canvas: &Canvas, painter: &Painter, catalog: &Catalog) {
		let ui = self.ui(canvas, painter);
		let bar = ui.top_bar(self.screen(), "Statistics", Hit::Back);
		let Some(game) = &self.game else {
			return;
		};
		let compact = self.upright();
		let watch = if compact {
			bar.trim(0.0, 2.0, -12.0, 4.0).right_strip(86.0)
		} else {
			bar.right_strip(130.0)
		};
		if game.stats.is_ok() {
			ui.button(watch, "Watch", Style::Normal, Hit::WatchAt(0));
		}
		let width = 1240.0_f32.min(self.width - if compact { 20.0 } else { 80.0 });
		let panel = self.screen().trim(0.0, 96.0, 0.0, 34.0).middle_strip(width);
		ui::panel(canvas, panel, false);
		let mut view = panel.pad_xy(if compact { 14.0 } else { 24.0 }, 16.0);
		view.right += theme::BAR_STRIP;
		let Ok(stats) = &game.stats else {
			ui.empty(
				panel,
				"No statistics for this game",
				"It was played with other rules or cards, and no longer plays again.",
				None,
			);
			return;
		};
		let record = &game.record;
		let title_h = 74.0;
		let sides = side_rows(&stats.sides, record.points);
		let sides_h = kit::sides_height(sides.len());
		let best = [standouts(&stats.sides[0], 5), standouts(&stats.sides[1], 3)];
		let cards_h = kit::standouts_height(&best);
		let moments_h = self.moments_height(game);
		let gap = 40.0;
		let content_h = title_h
			+ if compact {
				LEAD_H + moments_h + sides_h + cards_h
			} else {
				(LEAD_H + moments_h).max(sides_h + cards_h)
			};
		ui.scroll(Hit::List, view, content_h, |content| {
			let area = Rect::from_xywh(
				content.left,
				content.top,
				content.width() - theme::BAR_STRIP,
				content_h,
			);
			self.game_title(&ui, area.top_strip(title_h), record);
			let area = area.trim(0.0, title_h, 0.0, 0.0);
			let (left, right) = if compact {
				(area, area.trim(0.0, LEAD_H + moments_h, 0.0, 0.0))
			} else {
				let [left, right] = cols!(area, gap; FILL, 420.0);
				(left, right)
			};
			let mut column = Cut::column(left, 0.0);
			self.lead_chart(&ui, column.take(LEAD_H), stats);
			self.draw_moments(&ui, column.take(moments_h), game);
			let mut column = Cut::column(right, 0.0);
			kit::sides(&ui, column.take(sides_h), &sides);
			self.draw_standouts(&ui, painter, column.take(cards_h), catalog, &best);
		});
	}

	fn game_title(&self, ui: &Ui<Hit>, area: Rect, record: &GameRecord) {
		let [head, line] = rows!(area.top_strip(62.0), 2.0; 36.0, 20.0);
		ui.text(
			head,
			&format!("{} · {}", record.result(), Self::decks_line(record)),
			look::title(),
		);
		ui.text(
			line,
			&format!(
				"{} to {} · {} · {} · {}",
				record.points[0],
				record.points[1],
				plural(record.turns, "turn"),
				record.bot,
				record.when(crate::platform::utc_offset(record.finished))
			),
			look::note(),
		);
	}

	/// The lead as each turn ended: over the middle line you were ahead, under it they were.
	/// A turn is pressed to watch the game from it; the turns that moved the lead most have
	/// a ring.
	fn lead_chart(&self, ui: &Ui<Hit>, area: Rect, stats: &GameStats) {
		let marked = stats.turning_points(3);
		let turns: Vec<Turn<Hit>> = (stats.turns.iter())
			.map(|turn| Turn {
				number: turn.number,
				lead: turn.lead,
				hit: Hit::WatchAt(turn.at),
			})
			.collect();
		kit::lead(ui, area, &turns, LEAST_LEAD, &marked, |place| {
			turn_line(stats, place)
		});
	}

	fn moments_height(&self, game: &GamePage) -> f32 {
		HEAD_H
			+ 24.0
			+ match &game.review {
				None => 74.0,
				Some(review) => {
					let tall = self.upright();
					let shown: f32 = review
						.moments()
						.iter()
						.map(|moment| moment_height(moment, tall))
						.sum();
					let waits = if review.progress().is_some() {
						34.0
					} else {
						0.0
					};
					(shown + waits).max(34.0)
				}
			}
	}

	/// The key moments: asked for with a button, then listed as they are found; one is
	/// pressed to watch the game from it.
	fn draw_moments(&self, ui: &Ui<Hit>, area: Rect, game: &GamePage) {
		ui.section(area.top_strip(HEAD_H), "Key moments");
		let mut column = Cut::column(area.trim(0.0, HEAD_H, 0.0, 0.0), 0.0);
		let Some(review) = &game.review else {
			ui.text(
				column.take(24.0),
				"What the bot would have played, and what was missed.",
				look::note(),
			);
			column.skip(8.0);
			ui.button(
				column.take(theme::BUTTON_H).left_strip(190.0),
				"Review this game",
				Style::Normal,
				Hit::Review,
			);
			return;
		};
		if let Some(progress) = review.progress() {
			let row = column.take(34.0);
			let [words, track] = cols!(row, 12.0; 130.0, FILL);
			ui.text(words, "Playing it again…", look::note());
			ui.progress(
				Rect::from_xywh(track.left, track.center_y() - 3.0, track.width(), 6.0),
				Some(progress),
			);
		}
		let moments = review.moments();
		if moments.is_empty() && review.progress().is_none() {
			ui.text(column.take(24.0), "Nothing stands out.", look::note());
		}
		for moment in &moments {
			let tall = self.upright();
			let row = column
				.take(moment_height(moment, tall))
				.trim(0.0, 0.0, 0.0, 8.0);
			let hit = Hit::WatchAt(moment.at);
			// One pressed from the curve too is lit there as well: the same place in the game.
			ui.row(row, false, hit);
			let [turn, words] = if tall {
				rows!(row.pad_xy(10.0, 6.0), 2.0; 18.0, FILL)
			} else {
				cols!(row.pad_xy(10.0, 0.0), 10.0; 58.0, FILL)
			};
			ui.text(
				turn,
				&format!("Turn {}", moment.turn),
				look::strong()
					.size(theme::TEXT_NOTE)
					.color(theme::ink_muted()),
			);
			let color = if moment.kind == Moment::Win {
				theme::good()
			} else {
				theme::ink()
			};
			let title = look::strong().color(color);
			if tall {
				let title = Run::bold(&moment.title).colored(color);
				let set = Set::body().lines(2);
				let used = ui.rich(words, &[title], &set);
				let set = Set::new(theme::TEXT_NOTE, theme::ink_muted()).lines(2);
				ui.wrap(words.trim(0.0, used + 2.0, 0.0, 0.0), &moment.text, &set);
			} else if moment.text.is_empty() {
				ui.text(words, &moment.title, title);
			} else {
				let [first, second] = rows!(words.pad_xy(0.0, 5.0), 0.0; 22.0, FILL);
				ui.text(first, &moment.title, title);
				ui.text(second, &moment.text, look::note());
			}
		}
	}

	fn draw_standouts(
		&self,
		ui: &Ui<Hit>,
		painter: &Painter,
		area: Rect,
		catalog: &Catalog,
		best: &[Vec<&CardCount>; 2],
	) {
		kit::standouts(
			ui,
			area,
			best,
			["You", "Them"],
			(48.0, 48.0),
			|row, art, count| {
				let card = catalog.pool().get(&count.card);
				if let Some(card) = card {
					card_thumb(ui, painter, art, card);
					ui.spot(row, Hit::Look(card.id.clone()));
				}
				let name = card.map_or(&*count.card.0, |card| card.name.as_str());
				(name.into(), deeds(count))
			},
		);
	}
}

/// A card's picture cut to `rect`, or its color.
pub(super) fn card_thumb(ui: &Ui<Hit>, painter: &Painter, rect: Rect, card: &CardDef) {
	let canvas = ui.canvas;
	canvas.save();
	canvas.clip_rrect(paint::rounded(rect, 4.0), None, true);
	canvas.draw_rect(rect, &paint::fill(paint::card_ground(card)));
	let window = paint::art_window(card.card_type == CardType::Battlefield);
	if let Some(image) = painter.image(&card.id, canvas, rect, window) {
		paint::draw_cover(canvas, &image, window, rect, 1.0);
	}
	canvas.restore();
}
