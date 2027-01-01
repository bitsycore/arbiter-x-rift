//! `Tuning`: the tactical bot's habits, each one a flag a tournament can measure.

/// Habits of the tactical bot that can be turned off, to measure each one in a tournament
/// (`arbiter-x-kernel-rift-cli tournament`). `Tuning::default()` has those a tournament kept; `Tuning::BASE` has none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tuning {
	/// Before ending its turn, play the spells it would otherwise keep that have no use in a
	/// fight (tokens, draw, bounce, …), on a target of the right side.
	pub spend_spells: bool,
	/// Before ending its turn, use its permanents' and legend's abilities on a target of the
	/// right side (or none), unless they cost cards or the source.
	pub spend_abilities: bool,
	/// Kill spells whose kill is the first step of a sequence ("Deal 3 … If this kills it,
	/// draw 1", "Kill a unit … Its controller draws 2"; a plain kill only on a unit of 4 Might
	/// or more).
	pub sequence_kills: bool,
	/// A required "kill / exhaust a friendly unit" cost takes its weakest unit.
	pub cheap_costs: bool,
	/// Before ending its turn, return its best unit from the trash to its hand ("Return a
	/// unit from your trash to your hand").
	pub recursion: bool,
	/// Before ending its turn, "Each player kills one of their units" when its weakest unit is
	/// weaker than every enemy unit.
	pub cull: bool,
	/// A unit token with no place named goes to a battlefield it controls, not to its base.
	pub token_places: bool,
	/// With no battlefield to take, its ready units in base go to the battlefield it holds
	/// with the least Might, in place of ending the turn with a move open.
	pub reinforce: bool,
	/// Fights are counted with the Might units have now (buffs, Equipment, what the turn
	/// gave), and a stunned unit deals nothing. Off: with the Might printed on their cards.
	pub real_might: bool,
	/// An attack it wins on a battlefield another player holds comes before an empty
	/// battlefield: it takes the point that player would score there.
	pub deny: bool,
	/// An attack it would lose is made when an Action or Reaction in hand wins it: Might
	/// given to its units, or the mightiest defender stunned.
	pub tricks: bool,
	/// Its facedown cards are read as the cards in its hand are, and played in a fight.
	pub facedown: bool,
	/// A move it did not start (a search asks a new bot at each step) is gone on with: the
	/// units it would have planned are selected, where it answered Cancel.
	pub resume_moves: bool,
	/// Mulligan: an opening hand with no unit that costs this much Energy or less loses its
	/// most expensive cards (0: it keeps every hand).
	pub mulligan: u32,
}

impl Tuning {
	pub const BASE: Tuning = Tuning {
		spend_spells: false,
		spend_abilities: false,
		sequence_kills: false,
		cheap_costs: false,
		recursion: false,
		cull: false,
		token_places: false,
		reinforce: false,
		real_might: false,
		deny: false,
		tricks: false,
		facedown: false,
		resume_moves: false,
		mulligan: 0,
	};
}

impl Default for Tuning {
	fn default() -> Self {
		Tuning {
			spend_spells: true,
			spend_abilities: true,
			sequence_kills: true,
			cheap_costs: true,
			recursion: true,
			cull: true,
			token_places: false,
			reinforce: true,
			real_might: true,
			deny: true,
			tricks: true,
			facedown: true,
			resume_moves: true,
			mulligan: 3,
		}
	}
}
