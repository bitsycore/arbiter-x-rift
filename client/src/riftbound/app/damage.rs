//! Damage split in one go. The engine asks for damage one answer at a time: a combat's
//! (`Decision::AssignDamage`, one `AssignTo` per unit, which takes all it needs to die, the
//! rules allowing only some units each time: Tank first) and a spell's or an ability's
//! (`Effect::Split`: `Decision::ChooseTarget`, one `Target` per point, any of its units).
//! This popup, over the hand, plans the whole split instead: a row per enemy unit in the fight with its Might and damage, − and + to move
//! points, "Lethal" to give it just enough to die, "All" to put every point on it, and
//! "lethal" once it dies. Confirm sends the
//! answers that deal it (`damage_answers`; an effect's are tried on a copy of the game); a split no order fits
//! says why. Clicking a unit on the table deals to it at once: its row counts it with what is
//! planned, and the plan keeps what is left.

use crate::text::Look;
use arbiter_x_kernel::Pending;
use arbiter_x_kernel_rift::view::CardView;

use super::*;
use crate::theme;

/// A row's height and the panel's head and foot.
const ROW: f32 = 56.0;
/// Where a row's words start, after the card's picture.
const TEXT_X: f32 = 46.0;
const HEAD: f32 = 58.0;
const FOOT: f32 = 60.0;

/// The panel, its rows (unit, rect) and its buttons, where they stand before any scroll.
type DamageRects = (Rect, Vec<(CardView, Rect)>, Vec<(Hit, Rect)>);

/// Points per unit.
#[cfg(test)]
type Points = Vec<(ObjectId, u32)>;

/// What a click on the damage panel hits.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hit {
	Less(usize),
	More(usize),
	All(usize),
	/// Just enough points to kill the unit (its Might less the damage on it).
	Lethal(usize),
	Confirm,
	Reset,
}

/// The split being planned: the points per unit, while the same assignment is asked.
#[derive(Debug, Clone, Default)]
pub struct DamagePlan {
	/// The journal length when the split was first asked (`App::damage_since`).
	pub at: usize,
	pub points: Vec<(ObjectId, u32)>,
}

/// The damage the human is asked to split: a combat's, or a spell's or an ability's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Asked {
	Combat { battlefield: u8 },
	Effect,
}

impl Asked {
	/// The answer that gives `unit` one point.
	fn point(self, unit: ObjectId) -> Choice {
		match self {
			Asked::Combat { .. } => Choice::AssignTo { unit },
			Asked::Effect => Choice::Target { unit },
		}
	}

	/// The unit an answer gives a point to.
	fn unit(self, choice: &Choice) -> Option<ObjectId> {
		match (self, choice) {
			(Asked::Combat { .. }, Choice::AssignTo { unit })
			| (Asked::Effect, Choice::Target { unit }) => Some(*unit),
			_ => None,
		}
	}

	/// `decision` still asks for a point of this split.
	fn asks(self, decision: &Decision) -> bool {
		match (self, decision) {
			(Asked::Combat { .. }, Decision::AssignDamage { .. }) => true,
			(Asked::Effect, Decision::ChooseTarget { effect, .. }) => {
				matches!(effect, arbiter_x_kernel_rift::cards::Effect::Split { .. })
			}
			_ => false,
		}
	}
}

impl App {
	/// The damage to split now, if the human is asked: whose it is and the points left.
	fn damage_asked(&self) -> Option<(Asked, u32)> {
		let session = self.session.as_ref()?;
		if !session.human_turn() {
			return None;
		}
		match session.decision()? {
			Decision::AssignDamage {
				battlefield,
				remaining,
			} => Some((
				Asked::Combat {
					battlefield: *battlefield,
				},
				*remaining,
			)),
			Decision::ChooseTarget {
				effect: arbiter_x_kernel_rift::cards::Effect::Split { .. },
				..
			} => match &session.game.state().prompt {
				Some(arbiter_x_kernel_rift::state::Prompt::Resolve(resolving))
					if resolving.left > 0 =>
				{
					Some((Asked::Effect, resolving.left))
				}
				_ => None,
			},
			_ => None,
		}
	}

	/// The units the damage is split between, as the human sees them: the enemy units in the
	/// fight, or the units the effect may give a point to.
	fn damage_units(&self, asked: Asked) -> Vec<CardView> {
		let Some(board) = self.board.as_ref() else {
			return Vec::new();
		};
		match asked {
			Asked::Combat { battlefield } => board
				.view
				.battlefields
				.get(battlefield as usize)
				.map(|field| {
					field
						.units
						.cards
						.iter()
						.filter(|card| card.controller != me() && card.might.is_some())
						.cloned()
						.collect()
				})
				.unwrap_or_default(),
			Asked::Effect => {
				let mut units: Vec<ObjectId> = board
					.legal
					.iter()
					.filter_map(|choice| asked.unit(choice))
					.collect();
				// One that has its points keeps its row while the others take theirs.
				let had: Vec<ObjectId> = self
					.damage_given()
					.into_iter()
					.map(|(unit, _)| unit)
					.filter(|unit| !units.contains(unit))
					.collect();
				if !had.is_empty() {
					units.extend(had);
					units.sort();
				}
				units
					.into_iter()
					.filter_map(|unit| board.view.find(unit))
					.cloned()
					.collect()
			}
		}
	}

	/// Each answer of the split given so far (a click on a unit): the unit and its points.
	fn damage_answers(&self) -> Vec<(ObjectId, u32)> {
		let Some(session) = self.session.as_ref() else {
			return Vec::new();
		};
		let state = session.game.state();
		match (self.damage_asked(), &state.prompt) {
			(Some((Asked::Combat { .. }, _)), _) => state
				.showdown
				.as_ref()
				.and_then(|showdown| showdown.combat.as_ref()?.damage.as_ref())
				.map(|step| step.assigned.clone())
				.unwrap_or_default(),
			(
				Some((Asked::Effect, _)),
				Some(arbiter_x_kernel_rift::state::Prompt::Resolve(resolving)),
			) => resolving.split.iter().map(|unit| (*unit, 1)).collect(),
			_ => Vec::new(),
		}
	}

	/// The points each unit of the split has already.
	fn damage_given(&self) -> Vec<(ObjectId, u32)> {
		let mut given: Vec<(ObjectId, u32)> = Vec::new();
		for (unit, count) in self.damage_answers() {
			match given.iter_mut().find(|(seen, _)| *seen == unit) {
				Some((_, all)) => *all += count,
				None => given.push((unit, count)),
			}
		}
		given
	}

	/// The journal length when the split asked now was first asked: the same after each of its
	/// answers.
	fn damage_since(&self) -> usize {
		self.session.as_ref().map_or(0, |session| {
			session
				.game
				.journal()
				.len()
				.saturating_sub(self.damage_answers().len())
		})
	}

	/// The points planned for the split asked now, no more than are left: one a click dealt
	/// comes off its unit's plan first.
	fn damage_points(&self) -> Vec<(ObjectId, u32)> {
		let mut points = match self.damage_plan.borrow().as_ref() {
			Some(plan) if plan.at == self.damage_since() => plan.points.clone(),
			_ => return Vec::new(),
		};
		let left = self.damage_asked().map_or(0, |(_, left)| left);
		let planned: u32 = points.iter().map(|(_, count)| count).sum();
		let mut over = planned.saturating_sub(left);
		let clicked = self.damage_answers().last().map(|(unit, _)| *unit);
		points.sort_by_key(|(unit, _)| Some(*unit) == clicked);
		for (_, count) in points.iter_mut().rev() {
			let off = over.min(*count);
			*count -= off;
			over -= off;
		}
		points.retain(|(_, count)| *count > 0);
		points
	}

	fn set_damage_points(&self, points: Vec<(ObjectId, u32)>) {
		let at = self.damage_since();
		*self.damage_plan.borrow_mut() = Some(DamagePlan { at, points });
	}

	/// The panel shows (damage to split, and more than one unit to split it between).
	pub fn damage_shown(&self) -> bool {
		self.damage_asked()
			.is_some_and(|(asked, _)| self.damage_units(asked).len() > 1)
			&& !self.pause
			&& !self.undo_shown()
	}

	/// Whether the panel covers `point` (a press there is the panel's, not the table's).
	pub(super) fn damage_covers(&self, point: Point) -> bool {
		self.damage_shown() && self.damage_rects().0.contains(point)
	}

	/// The panel's row rects and button rects, for tests: four buttons per row (All, +, −,
	/// Lethal), then Confirm and Reset.
	#[cfg(test)]
	pub fn damage_rects_for_test(&self) -> (Rect, Vec<Rect>, Vec<Rect>) {
		let (panel, rows, hits) = self.damage_rects();
		(
			panel,
			rows.into_iter().map(|(_, rect)| rect).collect(),
			hits.into_iter().map(|(_, rect)| rect).collect(),
		)
	}

	/// The answers that deal `points`, or why the rules refuse that split, for tests.
	#[cfg(test)]
	pub fn damage_order_for_test(
		&self,
		points: &[(ObjectId, u32)],
	) -> Result<Vec<ObjectId>, String> {
		let (asked, _) = self.damage_asked().ok_or("nothing to split")?;
		self.damage_order(asked, points)
	}

	/// The plan, and each row's unit with the points that kill it, for tests.
	#[cfg(test)]
	pub fn damage_plan_for_test(&self) -> (Points, Points) {
		let (_, rows, _) = self.damage_rects();
		let given = self.damage_given();
		(
			self.damage_points(),
			rows.iter()
				.map(|(unit, _)| (unit.id, self.lethal_left(unit, &given)))
				.collect(),
		)
	}

	/// The points that still kill a unit, less those `given` to it already.
	fn lethal_left(&self, unit: &CardView, given: &[(ObjectId, u32)]) -> u32 {
		self.lethal_points(unit.id)
			.saturating_sub(count_in(given, unit.id))
	}

	/// The points that kill a unit, as the rules count them (what is prevented, doubled …);
	/// 0: no damage reaches it.
	pub(crate) fn lethal_points(&self, unit: ObjectId) -> u32 {
		self.session.as_ref().map_or(0, |session| {
			arbiter_x_kernel_rift::lethal_needed(&session.pool, session.game.state(), unit)
		})
	}

	/// The panel, its rows (unit, rect) and what can be clicked.
	fn damage_rects(&self) -> DamageRects {
		let Some((asked, _)) = self.damage_asked() else {
			return (Rect::default(), Vec::new(), Vec::new());
		};
		let units = self.damage_units(asked);
		let play = self.layout().play;
		let width = 540.0f32.min(play.width() - 16.0);
		let room = self.height - self.safe.0 - self.safe.1;
		let height = super::payment::panel_height(HEAD, units.len() as f32 * ROW, FOOT, room);
		let panel = Rect::from_xywh(
			play.center_x() - width / 2.0,
			self.height - self.safe.1 - 12.0 - height,
			width,
			height,
		);
		let mut rows = Vec::new();
		let mut hits = Vec::new();
		for (index, unit) in units.into_iter().enumerate() {
			let row = Rect::from_xywh(
				panel.left + 16.0,
				panel.top + HEAD + index as f32 * ROW,
				width - 32.0,
				ROW - 6.0,
			);
			let y = row.center_y() - 15.0;
			hits.push((
				Hit::All(index),
				Rect::from_xywh(row.right - 46.0, y, 46.0, 30.0),
			));
			hits.push((
				Hit::More(index),
				Rect::from_xywh(row.right - 86.0, y, 34.0, 30.0),
			));
			hits.push((
				Hit::Less(index),
				Rect::from_xywh(row.right - 154.0, y, 34.0, 30.0),
			));
			hits.push((
				Hit::Lethal(index),
				Rect::from_xywh(row.right - 220.0, y, 60.0, 30.0),
			));
			rows.push((unit, row));
		}
		let foot = Rect::from_xywh(panel.left + 16.0, panel.bottom - 50.0, width - 32.0, 38.0);
		hits.push((
			Hit::Confirm,
			Rect::from_ltrb(foot.right - 150.0, foot.top, foot.right, foot.bottom),
		));
		hits.push((
			Hit::Reset,
			Rect::from_ltrb(
				foot.right - 250.0,
				foot.top,
				foot.right - 160.0,
				foot.bottom,
			),
		));
		(panel, rows, hits)
	}

	/// The answers that deal `points`, or why the rules refuse that split.
	fn damage_order(
		&self,
		asked: Asked,
		points: &[(ObjectId, u32)],
	) -> Result<Vec<ObjectId>, String> {
		let session = self.session.as_ref().ok_or("no game")?;
		let name = |unit: Option<&ObjectId>| {
			let view = session.view();
			unit.and_then(|unit| view.find(*unit))
				.and_then(|view| session.pool.get(&view.card))
				.map_or("another unit".to_string(), |def| def.name.clone())
		};
		if matches!(asked, Asked::Combat { .. }) {
			let state = session.game.state();
			return arbiter_x_kernel_rift::damage_answers(&session.pool, state, points).map_err(
				|wanted| match wanted.as_slice() {
					[only] => format!(
						"The rules want lethal damage on {} first.",
						name(Some(only))
					),
					_ => "Lethal damage first: a unit takes all it needs before the next."
						.to_string(),
				},
			);
		}
		// An effect's units are its targets: each takes a point while there are enough.
		let units = self.damage_units(asked);
		let given = self.damage_given();
		let total: u32 = points.iter().chain(&given).map(|(_, count)| count).sum();
		let served = |unit: &CardView| {
			points
				.iter()
				.chain(&given)
				.any(|(planned, count)| *planned == unit.id && *count > 0)
		};
		if total as usize >= units.len() && !units.iter().all(served) {
			return Err("Each of them takes 1 at least.".to_string());
		}
		// One answer a point, tried on the game as it is now, without its history.
		let mut game = session.game.sim();
		let mut left: Vec<(ObjectId, u32)> = points.to_vec();
		let mut order = Vec::new();
		while left.iter().any(|(_, count)| *count > 0) {
			let still = matches!(
				game.pending(),
				Pending::Awaiting { player, decision } if *player == me() && asked.asks(decision)
			);
			if !still {
				// The engine dealt the rest itself (a single unit left to take it).
				break;
			}
			let legal: Vec<ObjectId> = game
				.legal()
				.into_iter()
				.filter_map(|choice| asked.unit(&choice))
				.collect();
			let next = left
				.iter_mut()
				.find(|(unit, count)| *count > 0 && legal.contains(unit));
			let Some((unit, count)) = next else {
				return Err(format!(
					"The next point can only go on {}.",
					name(legal.first())
				));
			};
			*count -= 1;
			order.push(*unit);
			game.apply(asked.point(*unit));
		}
		Ok(order)
	}

	/// What a button of the panel does.
	pub(super) fn damage_press(&mut self, hit: Hit) {
		let rows = self.damage_rects().1;
		let Some((asked, remaining)) = self.damage_asked() else {
			return;
		};
		let row = |index: usize| rows.get(index).map(|row| &row.0);
		let mut points = self.damage_points();
		let planned: u32 = points.iter().map(|(_, count)| count).sum();
		let count_of = |points: &mut Vec<(ObjectId, u32)>, unit: ObjectId| -> usize {
			match points.iter().position(|(seen, _)| *seen == unit) {
				Some(position) => position,
				None => {
					points.push((unit, 0));
					points.len() - 1
				}
			}
		};
		match hit {
			Hit::More(index) if planned < remaining => {
				let Some(unit) = row(index) else { return };
				let slot = count_of(&mut points, unit.id);
				points[slot].1 += 1;
			}
			Hit::Less(index) => {
				let Some(unit) = row(index) else { return };
				let slot = count_of(&mut points, unit.id);
				points[slot].1 = points[slot].1.saturating_sub(1);
			}
			Hit::All(index) => {
				let Some(unit) = row(index) else { return };
				points.clear();
				points.push((unit.id, remaining));
			}
			Hit::Lethal(index) => {
				let Some(unit) = row(index) else { return };
				let slot = count_of(&mut points, unit.id);
				let free = remaining - (planned - points[slot].1);
				let lethal = self.lethal_left(unit, &self.damage_given());
				if lethal <= free {
					points[slot].1 = lethal;
				} else {
					self.set_status(&format!("{lethal} needed to kill it, {free} left."));
				}
			}
			Hit::Reset => points.clear(),
			Hit::Confirm => {
				if planned != remaining {
					self.set_status(&format!("{} more to assign.", remaining - planned));
					return;
				}
				match self.damage_order(asked, &points) {
					Ok(order) => {
						*self.damage_plan.borrow_mut() = None;
						if let Some(session) = &mut self.session {
							for unit in order {
								if !session.human_turn() {
									break;
								}
								session.apply(asked.point(unit));
							}
						}
						self.refresh();
					}
					Err(why) => self.set_status(&why),
				}
				return;
			}
			Hit::More(_) => {}
		}
		points.retain(|(_, count)| *count > 0);
		self.set_damage_points(points);
	}

	pub(super) fn draw_damage(&self, canvas: &Canvas) {
		if !self.damage_shown() {
			return;
		}
		let Some((asked, remaining)) = self.damage_asked() else {
			return;
		};
		let painter = &self.painter;
		let (panel, rows, hits) = self.damage_rects();
		let points = self.damage_points();
		let given = self.damage_given();
		// The other side's damage, assigned before, is not part of this split.
		let total = remaining
			+ rows
				.iter()
				.map(|(unit, _)| count_in(&given, unit.id))
				.sum::<u32>();
		let planned: u32 = points.iter().map(|(_, count)| count).sum();
		ui::panel(canvas, panel, true);
		painter.draw(
			canvas,
			&format!("Split {total} damage"),
			Rect::from_xywh(
				panel.left + 16.0,
				panel.top + 10.0,
				panel.width() - 32.0,
				26.0,
			),
			Look::new(theme::TEXT_HEADING, theme::ink()).display(),
		);
		let left = remaining - planned.min(remaining);
		// A full split is checked as it is planned: the rules' reason shows at once.
		let problem = (left == 0)
			.then(|| self.damage_order(asked, &points).err())
			.flatten();
		let (note, ink) = match (&problem, left) {
			(Some(why), _) => (why.clone(), theme::damage()),
			(None, 0) => ("All assigned: confirm.".to_string(), theme::accent()),
			(None, left) => (
				match asked {
					Asked::Combat { .. } => format!(
						"{left} left to assign. Every unit takes lethal before one takes more."
					),
					Asked::Effect => format!("{left} left to assign."),
				},
				theme::ink_muted(),
			),
		};
		painter.draw(
			canvas,
			&note,
			Rect::from_xywh(
				panel.left + 16.0,
				panel.top + 34.0,
				panel.width() - 32.0,
				18.0,
			),
			Look::new(theme::TEXT_NOTE, ink),
		);
		let session = self.session.as_ref();
		let kit = arbiter_x_kit::widgets::Ui::new(canvas, painter, &self.panels, self.frame);
		kit.block(panel);
		let button = |hit: Hit, rect: Rect| {
			// What a row's Lethal would leave: enough points for it, and not lethal already.
			let lethal_off = |index: usize| {
				rows.get(index).is_none_or(|(unit, _)| {
					let count = count_in(&points, unit.id);
					let lethal = self.lethal_left(unit, &given);
					lethal == 0
						|| count == lethal
						|| lethal > remaining - (planned - count.min(planned))
				})
			};
			// What a click on the table dealt stays dealt.
			let none_planned = |index: usize| {
				rows.get(index)
					.is_none_or(|(unit, _)| count_in(&points, unit.id) == 0)
			};
			let (label, style, disabled) = match hit {
				Hit::Less(index) => ("−", Style::Normal, none_planned(index)),
				Hit::More(_) => ("+", Style::Normal, planned >= remaining),
				Hit::All(_) => ("All", Style::Ghost, false),
				Hit::Lethal(index) => ("Lethal", Style::Ghost, lethal_off(index)),
				Hit::Reset => ("Reset", Style::Ghost, points.is_empty()),
				Hit::Confirm => (
					"Confirm",
					Style::Primary,
					planned != remaining || problem.is_some(),
				),
			};
			kit.disable(disabled);
			kit.button(rect, label, style, super::pause::Panel::Damage(hit));
			kit.disable(false);
		};
		// The rows' own buttons scroll with them.
		let (foot, of_rows): (Vec<_>, Vec<_>) = hits
			.iter()
			.copied()
			.partition(|(hit, _)| matches!(hit, Hit::Confirm | Hit::Reset));
		let view = Rect::from_ltrb(
			panel.left,
			panel.top + HEAD,
			panel.right,
			panel.bottom - FOOT,
		);
		let list = super::pause::Panel::Rows(self.damage_since());
		let extent = (view, rows.len() as f32 * ROW);
		super::payment::scrolled_rows(canvas, &kit, list, extent, |seen| {
			for (unit, row) in &rows {
				let count = count_in(&points, unit.id) + count_in(&given, unit.id);
				let might = unit.might.unwrap_or(0);
				let lethal = self.lethal_points(unit.id);
				let dies = lethal > 0 && count >= lethal;
				let name = session
					.and_then(|session| session.pool.get(&unit.card))
					.map_or_else(|| unit.card.0.to_string(), |def| def.name.clone());
				if dies {
					canvas.draw_rrect(
						paint::rounded(*row, theme::RADIUS_BUTTON_SMALL),
						&paint::stroke(theme::damage(), 2.0),
					);
				}
				// The unit's picture: hovered it zooms, a right click or long press opens it.
				let thumb_h = row.height() - 4.0;
				let thumb = Rect::from_xywh(
					row.left + 4.0,
					row.top + 2.0,
					thumb_h * crate::riftbound::board::CARD_RATIO,
					thumb_h,
				);
				if let Some(def) = session.and_then(|session| session.pool.get(&unit.card)) {
					paint::card_face(
						painter,
						canvas,
						thumb,
						def,
						Some(unit),
						paint::CardSize::Small,
					);
					if let Some(seen) = seen(thumb) {
						self.shown_cards
							.borrow_mut()
							.push((seen, unit.card.clone()));
					}
				}
				painter.draw(
					canvas,
					&name,
					Rect::from_xywh(
						row.left + TEXT_X,
						row.top + 6.0,
						row.width() - 226.0 - TEXT_X,
						20.0,
					),
					Look::new(theme::TEXT_STRONG, theme::ink()).bold(),
				);
				let kills = match lethal {
					0 => "no damage reaches it".to_string(),
					lethal => format!("{lethal} kills"),
				};
				// [Tank] and [Backline]: when its turn comes.
				let turn = match asked {
					Asked::Combat { .. } => session.and_then(|session| {
						arbiter_x_kernel_rift::damage_turn(
							&session.pool,
							session.game.state(),
							unit.id,
						)
					}),
					Asked::Effect => None,
				};
				let turn = match turn {
					Some(true) => ", before the others",
					Some(false) => ", after the others",
					None => "",
				};
				let detail = if unit.damage > 0 {
					format!("{might} Might, {} damage: {kills}{turn}", unit.damage)
				} else {
					format!("{might} Might: {kills}{turn}")
				};
				if dies {
					painter.draw(
						canvas,
						"LETHAL",
						Rect::from_xywh(
							row.left + TEXT_X,
							row.top + 26.0,
							row.width() - 226.0 - TEXT_X,
							16.0,
						),
						Look::new(theme::TEXT_HELP, theme::damage()).bold(),
					);
				} else {
					// As rules text: "4 Might" is the number and the icon.
					let laid = painter.card_rules(
						&detail,
						row.width() - 226.0 - TEXT_X,
						theme::TEXT_HELP,
						theme::ink_muted(),
					);
					painter.paint_rules(
						canvas,
						&laid,
						Point::new(row.left + TEXT_X, row.top + 26.0),
					);
				}
				painter.draw(
					canvas,
					&count.to_string(),
					Rect::from_xywh(row.right - 120.0, row.center_y() - 12.0, 34.0, 24.0),
					Look::new(
						theme::TEXT_HEAD,
						if count > 0 {
							theme::ink()
						} else {
							theme::ink_disabled()
						},
					)
					.bold()
					.center(),
				);
			}
			for (hit, rect) in of_rows {
				button(hit, rect);
			}
		});
		for (hit, rect) in foot {
			button(hit, rect);
		}
	}
}

/// A unit's points in a list of them.
fn count_in(points: &[(ObjectId, u32)], unit: ObjectId) -> u32 {
	points
		.iter()
		.find(|(seen, _)| *seen == unit)
		.map_or(0, |(_, count)| *count)
}
