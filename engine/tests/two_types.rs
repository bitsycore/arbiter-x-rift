//! The real card pack's cards printed with two types ("Unit Gear"), when the pack is there:
//! what the card list says reaches the pack (rules: card.unit-gear). How such a card plays is
//! the scenarios' part (`unit-gear`).

use std::path::Path;

use arbiter_x_kernel::CardId;
use arbiter_x_kernel_rift::CardType;
use arbiter_x_kernel_rift::pack::CardPack;

#[test]
fn patched_both_is_a_unit_and_a_gear() {
	let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../games/riftbound/data/packs");
	if !dir.exists() {
		println!("no card pack at {}: skipped", dir.display());
		return;
	}
	let pack = CardPack::load(&dir).expect("card pack");
	let both = pack
		.pool
		.get(&CardId::new("rb:ven-058-166"))
		.expect("a card of two types");
	assert_eq!(both.card_type, CardType::Unit);
	assert!(both.is(CardType::Unit) && both.is(CardType::Gear));
	assert!(both.is_gear(), "what reads gear sees it");
	assert!(!both.is_equipment(), "a gear, not an Equipment");
	// A plain unit of the same set stays a unit only.
	let plain = pack
		.pool
		.get(&CardId::new("rb:ven-057-166"))
		.expect("a plain unit");
	assert_eq!(plain.card_type, CardType::Unit);
	assert!(!plain.is_gear(), "{} is no gear", plain.name);
}
