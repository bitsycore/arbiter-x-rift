//! Stable semantic rule keys for Riftbound. `games/riftbound/data/rules/index.yaml` maps each key to the
//! official Core Rules numbers of every rules version.

pub use arbiter_x_kernel::RuleKey;

pub const SETUP_MULLIGAN: RuleKey = RuleKey("setup.mulligan");
pub const TURN_MAIN: RuleKey = RuleKey("turn.main");
pub const CONCESSION: RuleKey = RuleKey("concession");
pub const ZONES_CONSISTENCY: RuleKey = RuleKey("zones.consistency");
pub const ZONES_CARD_TYPES: RuleKey = RuleKey("zones.card-types");
pub const ZONES_CHAMPION: RuleKey = RuleKey("zones.champion-zone");
pub const CONTROL_BATTLEFIELD: RuleKey = RuleKey("control.battlefield");
pub const TURN_ORDER: RuleKey = RuleKey("turn.order");
pub const PLAY_STEPS: RuleKey = RuleKey("play.steps");
pub const CHAIN_PRIORITY: RuleKey = RuleKey("chain.priority");
pub const SHOWDOWN_FOCUS: RuleKey = RuleKey("showdown.focus");
pub const MOVE_STANDARD: RuleKey = RuleKey("move.standard");
pub const SHOWDOWN_STAGING: RuleKey = RuleKey("cleanup.staging");
pub const COMBAT_DAMAGE: RuleKey = RuleKey("combat.damage.assignment");
pub const CLEANUP_LETHAL: RuleKey = RuleKey("cleanup.lethal");
pub const TRIGGER_ORDER: RuleKey = RuleKey("trigger.order");
pub const TRIGGER_TARGET: RuleKey = RuleKey("trigger.target");
pub const MOVE_DESTINATION: RuleKey = RuleKey("effect.move.destination");
pub const TRIGGER_OPTIONAL: RuleKey = RuleKey("trigger.optional");
pub const EFFECT_MODES: RuleKey = RuleKey("effect.modes");
pub const EFFECT_CHOSEN_PLAYER: RuleKey = RuleKey("effect.chosen-player");
pub const EFFECT_DIG: RuleKey = RuleKey("effect.dig");
pub const COUNTER_UNLESS: RuleKey = RuleKey("counter.unless");
pub const VISION: RuleKey = RuleKey("keyword.vision");
pub const COST_PAY: RuleKey = RuleKey("cost.pay");
pub const DISCARD: RuleKey = RuleKey("discard");
pub const REPLACEMENT_OPTIONAL: RuleKey = RuleKey("replacement.optional");
pub const REPLACEMENT_ORDER: RuleKey = RuleKey("replacement.order");
