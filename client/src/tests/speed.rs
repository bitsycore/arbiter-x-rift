//! How long a frame takes to draw, screen by screen: run by hand before and after a change
//! to drawing (`cargo test --release -p arbiter-x-table frame_speed -- --ignored --nocapture`).

use super::*;

/// Draws each screen many times on a raster surface and prints the time of a frame. The
/// first frames fill the caches and are not counted. The second number is the same frame on
/// a surface that draws nothing: the client's own work, without Skia's pixels.
#[test]
#[ignore = "a measurement, run by hand"]
fn frame_speed() {
	if !packs().exists() {
		return;
	}
	const FRAMES: u32 = 300;
	let mut surface = skia_safe::surfaces::raster_n32_premul((1600, 900)).unwrap();
	let mut time = |name: &str, app: &mut App| {
		for _ in 0..5 {
			crate::shot_draw(app, &mut surface, (0.0, 0.0));
		}
		let started = std::time::Instant::now();
		for _ in 0..FRAMES {
			crate::shot_draw(app, &mut surface, (0.0, 0.0));
		}
		let each = started.elapsed().as_secs_f64() * 1000.0 / f64::from(FRAMES);
		// The same on a surface that draws nothing: what the client's own code takes.
		let mut none = skia_safe::surfaces::null((1600, 900)).unwrap();
		let started = std::time::Instant::now();
		for _ in 0..FRAMES {
			crate::shot_draw(app, &mut none, (0.0, 0.0));
		}
		let ours = started.elapsed().as_secs_f64() * 1000.0 / f64::from(FRAMES);
		println!("{name:<12} {each:>7.3} ms a frame, {ours:.3} ms without its pixels");
	};
	let mut app = App::new(real_cards(), 3);
	app.front.still = true;
	for (name, page) in [
		("hub", Page::Hub),
		("play", Page::Play),
		("collection", Page::Collection),
		("decks", Page::Decks),
		("deck", Page::Deck(0)),
		("settings", Page::Settings),
		("history", Page::History),
	] {
		app.front.go(page);
		time(name, &mut app);
	}
	let mut app = test_app(10);
	app.animate = false;
	play_for_human(&mut app, 40);
	// What the last plays left moving (numbers, flights, a reveal), then the table at rest.
	time("table, busy", &mut app);
	std::thread::sleep(Duration::from_secs(8));
	time("table", &mut app);
}
