//! What a card on the table shows of its state: the marks on it, the words beside it, the
//! pills under it.

use super::*;
use crate::text::Look;

/// What a card on the table shows besides its view: read from the game (`marks_of`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Marks {
	/// How many buffs it has, and the Might they give in all.
	pub buffs: u32,
	pub buff_might: u32,
	/// How many times it is Empowered.
	pub empowered: u32,
	/// The keywords others give it, the effects that wait on it or for its player.
	pub words: Vec<String>,
}

/// What the card's view does not say of it: how many buffs, what it gained, the effects
/// that wait on it.
pub fn marks_of(
	session: &crate::riftbound::session::Session,
	view: &arbiter_x_kernel_rift::view::CardView,
) -> Marks {
	let state = session.game.state();
	if state.objects.get(view.id.0 as usize).is_none() {
		return Marks::default();
	}
	let marks = arbiter_x_kernel_rift::table_marks(&session.pool, state, view.id);
	Marks::new(&session.pool, &marks)
}

impl Marks {
	pub fn new(pool: &CardPool, marks: &arbiter_x_kernel_rift::TableMarks) -> Self {
		let mut words: Vec<String> = marks
			.gained
			.iter()
			// How it enters says nothing of one that is there.
			.filter(|key| !key.starts_with("enters-"))
			.filter_map(|key| crate::riftbound::keywords::display(key))
			.collect();
		for (card, times) in &marks.waiting {
			let Some(def) = pool.get(card) else {
				continue;
			};
			words.push(match times {
				1 => def.name.clone(),
				times => format!("{} ×{times}", def.name),
			});
		}
		words.extend(marks.next.iter().filter_map(next_words));
		Marks {
			buffs: marks.buffs,
			buff_might: marks.buffs * marks.buff_might,
			empowered: marks.empowered,
			words,
		}
	}
}

/// What a player's next card gets, short: "Next spell: Repeat".
fn next_words(next: &arbiter_x_kernel_rift::state::NextCost) -> Option<String> {
	let mut gains: Vec<String> = Vec::new();
	let less = next.energy + next.power.len() as u32;
	if less > 0 {
		gains.push(format!("-{less} cost"));
	}
	for key in &next.keywords {
		gains.push(match key.split_once(':') {
			Some(("bonus-damage", more)) => format!("+{more} damage"),
			_ if key == arbiter_x_kernel_rift::REPEAT_OWN_COST => "Repeat".to_string(),
			_ => match crate::riftbound::keywords::display(key) {
				Some(name) => name,
				None => continue,
			},
		});
	}
	let what = match next.play.and_then(|play| play.card_type) {
		Some(CardType::Spell) => "spell",
		Some(CardType::Unit) => "unit",
		Some(CardType::Gear) => "gear",
		_ => "card",
	};
	(!gains.is_empty()).then(|| format!("Next {what}: {}", gains.join(", ")))
}

/// The rules text of a small card face: what it does, without the reminder text in
/// parentheses ("[Reaction] (Play any time, …)" keeps only the Reaction tag), one line per
/// ability.
pub fn brief(text: &str) -> String {
	let mut kept = String::with_capacity(text.len());
	let mut depth = 0usize;
	for c in text.chars() {
		match c {
			'(' => depth += 1,
			')' if depth > 0 => depth -= 1,
			_ if depth == 0 => kept.push(c),
			_ => {}
		}
	}
	kept.lines()
		.map(|line| {
			let mut line = line.split_whitespace().collect::<Vec<_>>().join(" ");
			for mark in [".", ",", ":", ";"] {
				line = line.replace(&format!(" {mark}"), mark);
			}
			line
		})
		.filter(|line| !line.is_empty() && line != ".")
		.collect::<Vec<_>>()
		.join("\n")
}

/// Damage, stun and buffs on a board card: pills in a row ending left of the Might disc (along
/// the bottom edge without one). An exhausted card is drawn on its side and faded instead.
pub(super) fn status_marks(
	painter: &Painter,
	canvas: &Canvas,
	rect: Rect,
	view: &CardView,
	disc: Option<Rect>,
	s: f32,
) {
	let size = (7.5 * s).max(7.0);
	// Only damage sits on the face; the other states are pills under the card (`status_pills`).
	let mut tags: Vec<(String, Color, Color)> = Vec::new();
	if view.damage > 0 {
		tags.push((
			format!("-{}", view.damage),
			theme::damage(),
			theme::on_damage(),
		));
	}
	if tags.is_empty() {
		return;
	}
	let height = size * 1.6;
	let widths: Vec<f32> = tags
		.iter()
		.map(|(text, _, _)| painter.width(text, size, crate::text::Face::Bold) + size * 0.9)
		.collect();
	let gap = 2.0 * s;
	let total: f32 = widths.iter().sum::<f32>() + gap * widths.len().saturating_sub(1) as f32;
	let (mut x, y) = match disc {
		Some(disc) => (disc.left - gap - total, disc.center_y() - height / 2.0),
		None => (
			rect.center_x() - total / 2.0,
			rect.bottom - height - 4.0 * s,
		),
	};
	for ((text, back, ink), width) in tags.iter().zip(&widths) {
		let at = Rect::from_xywh(x, y, *width, height);
		canvas.draw_rrect(rounded(at, height / 2.0), &fill(*back));
		painter.draw(canvas, text, at, Look::new(size, *ink).bold().center());
		x += width + gap;
	}
}

/// Beside a large card drawn as printed: its live Might on the ivory disc (with the printed
/// value under it) and its states as pills, in a column on glass. Nothing when the card is as
/// printed. `card_rect` is the large card; the column goes on its right, or its left when
/// `bounds` has no room. `live`: its view and its marks.
pub fn live_aside(
	painter: &Painter,
	canvas: &Canvas,
	card_rect: Rect,
	card: &CardDef,
	(view, marks): (&CardView, &Marks),
	bounds: Rect,
) {
	let changed =
		matches!((view.might, card.might), (Some(live), Some(printed)) if live != printed);
	let words = status_words(view, card.has_keyword(Keyword::Temporary), marks);
	if !changed && words.is_empty() && view.damage == 0 {
		return;
	}
	let size = theme::TEXT_S;
	let width = words
		.iter()
		.map(|word| {
			painter.width(&word.to_uppercase(), size * 0.92, crate::text::Face::Bold) + size * 1.4
		})
		.fold(86.0f32, f32::max)
		+ 20.0;
	let mut height = 16.0;
	if changed {
		height += 86.0;
	}
	if view.damage > 0 {
		height += 26.0;
	}
	height += words.len() as f32 * 26.0;
	let left = if card_rect.right + 12.0 + width <= bounds.right {
		card_rect.right + 12.0
	} else {
		card_rect.left - 12.0 - width
	};
	let panel = Rect::from_xywh(left, card_rect.top + 12.0, width, height);
	let shape = rounded(panel, theme::RADIUS_PANEL);
	crate::ui::shadow(canvas, shape, 12.0, 6.0, 0.6);
	canvas.draw_rrect(shape, &fill(theme::glass()));
	canvas.draw_rrect(shape, &stroke(theme::line_soft(), 1.0));
	let mut y = panel.top + 10.0;
	if let (Some(live), Some(printed)) = (view.might, card.might)
		&& live != printed
	{
		let disc = Rect::from_xywh(panel.center_x() - 26.0, y, 52.0, 52.0);
		might_disc(painter, canvas, disc, live, live.cmp(&printed));
		painter.draw(
			canvas,
			&format!("MIGHT · PRINTED {printed}"),
			Rect::from_xywh(panel.left, disc.bottom + 4.0, panel.width(), 16.0),
			Look::new(crate::riftbound::sizes::TEXT_MIGHT_NOTE, theme::ink_muted())
				.bold()
				.center(),
		);
		y += 86.0;
	}
	let mut pill = |text: &str, back: Color, edge: Option<Color>, ink: Color| {
		let at = Rect::from_xywh(panel.left + 10.0, y, panel.width() - 20.0, 20.0);
		canvas.draw_rrect(rounded(at, 6.0), &fill(back));
		if let Some(edge) = edge {
			canvas.draw_rrect(rounded(at, 6.0), &stroke(edge, 1.0));
		}
		painter.draw(
			canvas,
			&text.to_uppercase(),
			at,
			Look::new(size * 0.92, ink).bold().center(),
		);
		y += 26.0;
	};
	if view.damage > 0 {
		pill(
			&format!("{} damage", view.damage),
			theme::damage(),
			None,
			theme::on_damage(),
		);
	}
	for word in &words {
		let (back, edge, ink) = if word == "Stunned" {
			(theme::ink(), None, theme::ink_on_ivory())
		} else if word.starts_with('-') {
			(theme::damage(), None, theme::on_damage())
		} else if word.starts_with('+') {
			(
				crate::cardkit::theme::TAG_CONDITION,
				Some(crate::cardkit::theme::TAG_CONDITION_EDGE),
				theme::ink(),
			)
		} else {
			match crate::riftbound::keywords::tag_kind(word) {
				crate::riftbound::keywords::TagKind::Timing => (
					crate::cardkit::theme::TAG_TIMING,
					Some(crate::cardkit::theme::TAG_TIMING_EDGE),
					theme::ink(),
				),
				crate::riftbound::keywords::TagKind::Condition => (
					crate::cardkit::theme::TAG_CONDITION,
					Some(crate::cardkit::theme::TAG_CONDITION_EDGE),
					theme::ink(),
				),
				crate::riftbound::keywords::TagKind::Trigger => (
					crate::cardkit::theme::TAG_TRIGGER,
					Some(crate::cardkit::theme::TAG_TRIGGER_EDGE),
					theme::ink(),
				),
				crate::riftbound::keywords::TagKind::Plain => {
					(theme::panel(), Some(theme::line_soft()), theme::ink())
				}
			}
		};
		pill(word, back, edge, ink);
	}
}

/// A card's states as words, in the order the pills show them: Stunned, Copy (it became one), Temporary (it dies at
/// its controller's next turn: printed, as on tokens, or `temporary`; not on Equipment while
/// it is attached), Empowered (how many times), Buffed (with how many buffs when several, and
/// their Might when each gives more than 1), Might changed this turn, the name chosen for it,
/// keywords given (and the "can't"s given this turn that read as keywords,
/// `keywords::act_name`), then what else `marks` says.
pub fn status_words(view: &CardView, temporary: bool, marks: &Marks) -> Vec<String> {
	let mut words = Vec::new();
	if view.stunned {
		words.push("Stunned".to_string());
	}
	// A copy has the face of what it copies: only this tells them apart.
	if view.copy_of.is_some() {
		words.push("Copy".to_string());
	}
	let given = || view.keywords.iter().chain(&view.turn_keywords);
	let granted = given().any(|key| key == "temporary" || key.starts_with("temporary:"));
	// Attached Equipment is not killed by it: the word shows only while it would be.
	if temporary && !granted && view.attached_to.is_none() {
		words.push("Temporary".to_string());
	}
	if view.empowered {
		words.push(match marks.empowered {
			0 | 1 => "Empowered".to_string(),
			times => format!("Empowered ×{times}"),
		});
	}
	if view.buffed {
		let mut buffed = match marks.buffs {
			0 | 1 => "Buffed".to_string(),
			buffs => format!("Buffed ×{buffs}"),
		};
		if marks.buff_might > marks.buffs {
			buffed.push_str(&format!(" +{}", marks.buff_might));
		}
		words.push(buffed);
	}
	if view.might_bonus != 0 {
		words.push(format!("{:+} Might", view.might_bonus));
	}
	// What it names, with what its text says of it ("spells with that name").
	if let Some(name) = &view.named {
		words.push(name.clone());
	}
	for key in given() {
		if let Some(name) = crate::riftbound::keywords::display(key) {
			words.push(name);
		}
	}
	for name in view
		.turn_prohibitions
		.iter()
		.filter_map(|act| crate::riftbound::keywords::act_name(*act))
	{
		if !words.iter().any(|word| word == name) {
			words.push(name.to_string());
		}
	}
	for word in &marks.words {
		if !words.contains(word) {
			words.push(word.clone());
		}
	}
	words
}

/// The pills of `status_words`, hung from the card's bottom edge like keyword tags (a second
/// row below when they don't fit across the card and its gaps). Stunned is ivory, so it reads
/// first; the others take their keyword color.
pub fn status_pills(
	painter: &Painter,
	canvas: &Canvas,
	rect: Rect,
	view: &CardView,
	card: Option<&CardDef>,
	marks: &Marks,
) {
	let temporary = card.is_some_and(|card| card.has_keyword(Keyword::Temporary));
	let words = status_words(view, temporary, marks);
	if words.is_empty() {
		return;
	}
	// The card's short side is its width, upright or turned.
	let s = (rect.width().min(rect.height()) / crate::cardkit::sizes::CARD_SMALL_W).clamp(0.9, 1.6);
	let size = 8.5 * s;
	let gap = 2.5 * s;
	let room = rect.width() + 2.0 * crate::cardkit::sizes::CARD_GAP - 4.0;
	let boxes: Vec<(f32, f32)> = words
		.iter()
		.map(|word| tag_box(painter, word, size, false))
		.collect();
	let widths: Vec<f32> = boxes.iter().map(|(width, _)| *width).collect();
	let height = boxes[0].1;
	// Rows: as many pills as fit across.
	let mut rows: Vec<Vec<usize>> = Vec::new();
	let mut used = 0.0;
	for (index, width) in widths.iter().enumerate() {
		match rows.last_mut() {
			Some(row) if used + gap + width <= room => {
				used += gap + width;
				row.push(index);
			}
			_ => {
				rows.push(vec![index]);
				used = *width;
			}
		}
	}
	// Just over the edge: the last line of the card's text stays read.
	let mut y = rect.bottom - height * 0.2;
	for row in rows {
		let total: f32 = row.iter().map(|index| widths[*index]).sum::<f32>()
			+ gap * row.len().saturating_sub(1) as f32;
		let mut x = rect.center_x() - total / 2.0;
		for index in row {
			let at = Rect::from_xywh(x, y, widths[index], height);
			canvas.draw_path(
				&tag_shape(at.with_offset((0.0, 1.5 * s)), false),
				&fill(crate::cardkit::theme::SHADOW_REST),
			);
			if words[index] == "Stunned" {
				canvas.draw_path(&tag_shape(at, false), &fill(theme::ink()));
				painter.draw(
					canvas,
					"STUNNED",
					at,
					Look::new(size * TAG_WORD, theme::ink_on_ivory())
						.bold()
						.center(),
				);
			} else if words[index].starts_with('-') {
				canvas.draw_path(&tag_shape(at, false), &fill(theme::damage()));
				painter.draw(
					canvas,
					&words[index].to_uppercase(),
					at,
					Look::new(size * TAG_WORD, theme::on_damage())
						.bold()
						.center(),
				);
			} else if words[index].starts_with('+') {
				canvas.draw_path(
					&tag_shape(at, false),
					&fill(crate::cardkit::theme::TAG_CONDITION),
				);
				canvas.draw_path(
					&tag_shape(at, false),
					&stroke(crate::cardkit::theme::TAG_CONDITION_EDGE, 1.0),
				);
				painter.draw(
					canvas,
					&words[index].to_uppercase(),
					at,
					Look::new(size * TAG_WORD, theme::ink()).bold().center(),
				);
			} else {
				// An opaque base, so the pill reads over art.
				canvas.draw_path(&tag_shape(at, false), &fill(theme::panel()));
				keyword_tag(painter, canvas, at, &words[index], size, false);
			}
			x += widths[index] + gap;
		}
		y += height + gap;
	}
}

#[cfg(all(test, feature = "test-cards"))]
mod tests {
	use super::*;

	/// [Temporary] is shown on a card it would kill: Equipment that is attached is kept, and
	/// says nothing.
	#[test]
	fn temporary_shows_only_on_what_it_would_kill() {
		let deck = arbiter_x_kernel_rift::mixed_test_deck();
		let setup = arbiter_x_kernel_rift::GameSetup {
			mode: arbiter_x_kernel_rift::Mode::Duel,
			decks: vec![deck.clone(), deck],
			overrides: arbiter_x_kernel_rift::TestOverrides::default(),
			ask_single: Vec::new(),
		};
		let session = crate::riftbound::session::Session::new(
			std::sync::Arc::new(arbiter_x_kernel_rift::CardPool::test_pool()),
			setup,
			17,
			crate::riftbound::session::BotKind::Tactical,
			["Mine".into(), "Theirs".into()],
		)
		.unwrap();
		let view = session.view();
		let mut card = view
			.players
			.values()
			.flat_map(|player| &player.legend.cards)
			.next()
			.expect("a legend")
			.clone();
		card.attached_to = None;
		let none = Marks::default();
		let buffs = |buffs: u32, buff_might: u32| Marks {
			buffs,
			buff_might,
			..Marks::default()
		};
		assert!(status_words(&card, true, &none).contains(&"Temporary".to_string()));
		assert!(!status_words(&card, false, &none).contains(&"Temporary".to_string()));
		// Given with no end ("Give it [Temporary].") it says so as well, once.
		card.keywords = vec!["temporary".to_string()];
		for printed in [false, true] {
			let words = status_words(&card, printed, &none);
			assert_eq!(words.iter().filter(|word| *word == "Temporary").count(), 1);
		}
		card.keywords.clear();
		card.copy_of = Some(card.card.clone());
		assert!(status_words(&card, false, &none).contains(&"Copy".to_string()));
		card.copy_of = None;
		card.buffed = true;
		assert!(status_words(&card, false, &buffs(1, 1)).contains(&"Buffed".to_string()));
		// "Buffs give an additional +1 Might": it says what they give.
		assert!(status_words(&card, false, &buffs(1, 2)).contains(&"Buffed +2".to_string()));
		assert!(status_words(&card, false, &buffs(3, 3)).contains(&"Buffed ×3".to_string()));
		card.empowered = true;
		let twice = Marks {
			empowered: 2,
			words: vec!["Deflect".to_string(), "Cheer ×3".to_string()],
			..Marks::default()
		};
		let words = status_words(&card, false, &twice);
		for word in ["Empowered ×2", "Deflect", "Cheer ×3"] {
			assert!(words.contains(&word.to_string()), "{word}: {words:?}");
		}
		card.attached_to = Some(card.id);
		assert!(!status_words(&card, true, &none).contains(&"Temporary".to_string()));
	}
}
