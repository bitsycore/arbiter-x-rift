//! The sizes that are Riftbound's table and menus only; a card's own sizes are the card
//! layer's (`cardkit::sizes`).

/// The hub's fan, floating: how far a card rises and falls, and how far it sways (degrees).
pub const FAN_FLOAT_RISE: f32 = 5.0;
pub const FAN_FLOAT_SWAY: f32 = 0.9;
/// A hub tile's shadow: its blur, how far down it falls, and how far around the tile it
/// reaches (what its kept picture holds beyond the tile).
pub const TILE_SHADOW_BLUR: f32 = 18.0;
pub const TILE_SHADOW_DROP: f32 = 10.0;
pub const TILE_SHADOW_REACH: f32 = 3.0 * TILE_SHADOW_BLUR + TILE_SHADOW_DROP;
pub const BATTLEFIELD_ROW_H: f32 = 366.5;
pub const BATTLEFIELD_GAP: f32 = 10.0;
pub const MAT_HEADER_H: f32 = 36.5;
/// Card back in the opponent's hand.
pub const CARD_BACK_H: f32 = 66.5;
/// Large cards (inspector, collection, builder).
pub const CARD_LARGE_W: f32 = 200.0;
pub const CARD_LARGE_H: f32 = 280.0;

// ==================
// MARK: Desktop board
// ==================

pub const RAIL_W: f32 = 250.0;
pub const RAIL_PADDING: f32 = 15.0;
pub const OPPONENT_HAND_H: f32 = 70.0;
pub const BASE_ROW_H: f32 = 123.5;
pub const BASE_LABEL_W: f32 = 66.5;
pub const BOARD_GUTTER: f32 = 20.0;
/// A wide window's side column, at the right end of a player's base and hand: the legend and
/// the champion over the deck and the trash, each a board card's size. Its width, the room
/// between its two cards, and a player plate's height on the left rail.
pub const SIDE_W: f32 = 192.0;
pub const SIDE_GAP: f32 = 16.0;
pub const PLATE_H: f32 = 142.0;
/// Cost ring and Might disc diameters: board, hand, large.
pub const COST_D: [f32; 3] = [18.5, 23.5, 31.5];
pub const MIGHT_D: [f32; 3] = [20.0, 21.5, 33.5];
/// Text sizes used once: a battlefield's name, "YOU" / "THEM" under its Might, the printed
/// Might's note, the replay timeline's times.
pub const TYPE_PLACE: f32 = 14.0;
pub const TEXT_SIDE_MARK: f32 = 8.5;
pub const TEXT_MIGHT_NOTE: f32 = 9.5;
