use super::*;
use skia_safe::surfaces;

fn write_art_pack(dir: &Path, id: &str, cards: &[(&str, &str)]) {
	std::fs::create_dir_all(dir).unwrap();
	std::fs::write(
		dir.join(MANIFEST),
		built(&format!(
			"format: 3\nkind: arts\nid: {id}\nname: {id}\nversion: 1.0.0\nruleset: riftbound\n"
		)),
	)
	.unwrap();
	std::fs::write(dir.join(INDEX), built(&index_yaml(cards))).unwrap();
}

fn index_yaml(cards: &[(&str, &str)]) -> String {
	let mut index = String::from("cards:\n");
	for (card, artist) in cards {
		index.push_str(&format!(
			"  {card}: {{file: art/{card}.jpg, artist: \"{artist}\"}}\n"
		));
	}
	if cards.is_empty() {
		index.push_str("  {}\n");
	}
	index
}

/// A pack may hold only the address of a card's image, on Riot's host and nowhere else.
/// Nothing is asked until the player allows it; what comes is kept, what fails is not
/// asked again, and a pack that has the file keeps it.
#[test]
fn images_with_only_an_address_are_fetched_when_allowed() {
	let dir = std::env::temp_dir().join(format!("axtable-art-links-{}", std::process::id()));
	let _ = std::fs::remove_dir_all(&dir);
	write_art_pack(&dir.join("a.arts"), "a", &[("ogn-003", "Packed")]);
	let links = dir.join("b.arts");
	write_art_pack(&links, "b", &[]);
	let host = "https://cmsassets.rgpub.io/sanity/images/x/live";
	std::fs::write(
		links.join(INDEX),
		built(&format!(
			"cards:\n  ogn-001: {{url: \"{host}/a-744x1039.png?w=516&fm=webp\", artist: \"Linked\"}}\n  \
			 ogn-002: {{url: \"{host}/b-744x1039.png\"}}\n  \
			 ogn-003: {{url: \"{host}/c-744x1039.png\"}}\n  \
			 ogn-004: {{url: \"https://example.org/d.png\"}}\n  \
			 ogn-005: {{url: \"https://cmsassets.rgpub.io.example.org/e.png\"}}\n"
		)),
	)
	.unwrap();
	let art = ArtPack::load(&dir).unwrap();
	assert!(art.arts.has_links());
	// Other hosts are not cards of the pack at all; the packed file wins over a link.
	assert_eq!(art.len(), 3);
	assert!(matches!(art.find("ogn-004"), Found::None));
	let Found::Load(load) = art.find("ogn-003") else {
		panic!("a file of its pack, not fetched");
	};
	assert!(load().is_none(), "its file is missing");
	assert_eq!(art.artist(&CardId::new("rb:ogn-001")), Some("Linked"));
	// Off: nothing is asked.
	assert!(!art.fetching());
	assert!(matches!(art.find("ogn-001"), Found::None));
	assert!(art.wanted(8).is_empty());
	// On: asked once, a few at a time.
	art.set_fetching(true);
	assert!(matches!(art.find("ogn-001"), Found::Awaited));
	assert!(matches!(art.find("ogn-001"), Found::Awaited));
	assert!(matches!(art.find("ogn-002"), Found::Awaited));
	let first = art.wanted(1);
	assert_eq!(first.len(), 1);
	assert_eq!(first[0].0, "ogn-001");
	assert!(first[0].1.starts_with(host));
	assert_eq!(art.wanted(8).len(), 1);
	assert!(art.wanted(8).is_empty());
	// What comes is kept; what was never asked is refused; too large is a failure.
	assert!(!art.deliver("ogn-009", Some(vec![1])));
	assert!(art.deliver("ogn-001", Some(vec![1, 2, 3])));
	assert!(matches!(art.find("ogn-001"), Found::Bytes(bytes) if *bytes == vec![1, 2, 3]));
	assert!(!art.deliver("ogn-002", Some(vec![0; FETCHED_MAX + 1])));
	assert!(matches!(art.find("ogn-002"), Found::None));
	assert!(art.wanted(8).is_empty());
	// Off again: what is held stays, nothing new is asked.
	art.set_fetching(false);
	assert!(matches!(art.find("ogn-001"), Found::Bytes(_)));
	assert!(matches!(art.find("ogn-002"), Found::None));
	let _ = std::fs::remove_dir_all(&dir);
}

/// A page that was touched keeps as little as a phone's app.
#[test]
fn a_touched_page_keeps_less() {
	let art = ArtPack::default();
	assert_eq!(art.pictures.budget(), DECODED_BYTES);
	art.tighten();
	assert_eq!(art.pictures.budget(), DECODED_TIGHT);
}

/// Art packs in a folder add up; a later one wins for a card both have, and turning it off
/// gives the earlier one back. Card packs there are passed over.
#[test]
fn art_packs_add_up() {
	let dir = std::env::temp_dir().join(format!("axtable-art-{}", std::process::id()));
	let _ = std::fs::remove_dir_all(&dir);
	write_art_pack(
		&dir.join("a.arts"),
		"a",
		&[("ogn-001", "First"), ("ogn-002", "First")],
	);
	write_art_pack(&dir.join("b.arts"), "b", &[("ogn-002", "Second")]);
	std::fs::create_dir_all(dir.join("x.cards")).unwrap();
	std::fs::write(
		dir.join("x.cards").join(MANIFEST),
		built("format: 3\nkind: cards\nid: x\n"),
	)
	.unwrap();
	let mut art = ArtPack::load(&dir).unwrap();
	assert_eq!(art.parts().len(), 2);
	assert_eq!(art.len(), 2);
	let card = |id: &str| CardId::new(format!("rb:{id}"));
	assert_eq!(art.artist(&card("ogn-001")), Some("First"));
	assert_eq!(art.artist(&card("ogn-002")), Some("Second"));
	art.set_enabled(1, false);
	assert_eq!(art.artist(&card("ogn-002")), Some("First"));
	let _ = std::fs::remove_dir_all(&dir);
}

/// A pack's tokens, icons and card back: a generated token finds its kind's image, and the
/// drawing code finds the back and the icons while the pack lives, and not after.
#[test]
fn tokens_icons_and_the_back_come_from_the_pack() {
	let dir = std::env::temp_dir().join(format!("axtable-skin-{}", std::process::id()));
	let _ = std::fs::remove_dir_all(&dir);
	let pack = dir.join("a.arts");
	let cards = [("ven-t04", "Painter"), (BACK, "")];
	write_art_pack(&pack, "a", &cards);
	let mut index = index_yaml(&cards);
	index.push_str(concat!(
		"tokens:\n  recruit: \"ven-t04\"\n",
		"icons:\n",
		"  rune_fury: {\"size\": 24.0, \"shapes\": [{\"d\": \"M0 0H24V24H0Z\", \"fill\": \"#DF1620\"}, {\"d\": \"oops\", \"fill\": \"#FFFFFF\"}]}\n",
		"  rune_rainbow: {\"size\": 24.0, \"shapes\": [{\"d\": \"M0 0H24V24H0Z\", \"gradient\": {\"from\": [0.0, 0.0], \"to\": [24.0, 0.0], \"stops\": [[0.0, \"#FF0000\"], [1.0, \"#0000FF\"]]}}]}\n",
	));
	std::fs::write(pack.join(INDEX), built(&index)).unwrap();
	let mut surface = surfaces::raster_n32_premul((20, 28)).unwrap();
	surface.canvas().clear(Color::RED);
	let picture = surface
		.image_snapshot()
		.encode(None, skia_safe::EncodedImageFormat::PNG, None)
		.unwrap();
	std::fs::create_dir_all(pack.join("art")).unwrap();
	std::fs::write(pack.join(format!("art/{BACK}.jpg")), picture.as_bytes()).unwrap();

	let art = ArtPack::load(&dir).unwrap();
	assert_eq!(art.artist(&CardId::new("token:recruit:1")), Some("Painter"));
	assert_eq!(art.artist(&CardId::new("token:mech:3")), None);
	let mut surface = surfaces::raster_n32_premul((40, 40)).unwrap();
	let canvas = surface.canvas();
	let all = Rect::from_wh(40.0, 40.0);
	assert!(back(canvas, BACK, all, 0.0));
	assert!(!back(canvas, BACK_RUNE, all, 0.0));
	assert!(glyph(canvas, "rune_fury", all));
	assert!(glyph(canvas, "rune_rainbow", all));
	assert!(!glyph(canvas, "energy_3", all));
	assert!(has_glyph("rune_fury") && !has_glyph("might"));
	assert!(glyph_inked(canvas, "rune_fury", all, Color::WHITE));
	drop(art);
	assert!(!back(canvas, BACK, all, 0.0));
	assert!(!glyph(canvas, "rune_fury", all));
	let _ = std::fs::remove_dir_all(&dir);
}
