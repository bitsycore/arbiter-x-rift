//! Frame times, measured (ignored by default).

use super::*;

/// Frame times of the busy screens at a large window (run with --nocapture to read them):
/// the hub while its cards are dealt in, a board with a hovered hand card, the collection.
#[test]
#[ignore = "prints frame times"]
fn frame_times() {
	if !packs().exists() {
		return;
	}
	let (w, h) = (2560, 1440);
	let mut surface = surfaces::raster_n32_premul((w, h)).unwrap();
	let mut time = |app: &mut App, name: &str, frames: u32, each: &mut dyn FnMut(&mut App)| {
		let (design, scale, x, y) = fit(w as f32, h as f32);
		app.set_size(design, crate::design::HEIGHT);
		let mut draw = |app: &mut App| {
			let canvas = surface.canvas();
			canvas.clear(theme::table());
			canvas.save();
			canvas.translate((x, y));
			canvas.scale((scale, scale));
			app.draw(canvas);
			canvas.restore();
		};
		let started = std::time::Instant::now();
		each(app);
		draw(app);
		let first = started.elapsed();
		let started = std::time::Instant::now();
		for _ in 0..frames {
			each(app);
			draw(app);
		}
		let per = started.elapsed() / frames;
		eprintln!("{name}: first frame {first:?}, then {per:?} a frame");
	};
	{
		let (design, scale, x, y) = fit(w as f32, h as f32);
		let screen = skia_safe::Rect::from_xywh(0.0, 0.0, design, board::HEIGHT);
		let mut scratch = surfaces::raster_n32_premul((w, h)).unwrap();
		let canvas = scratch.canvas();
		let piece = |name: &str, f: &dyn Fn(&skia_safe::Canvas)| {
			let started = std::time::Instant::now();
			for _ in 0..20 {
				canvas.save();
				canvas.translate((x, y));
				canvas.scale((scale, scale));
				f(canvas);
				canvas.restore();
			}
			eprintln!("  {name}: {:?}", started.elapsed() / 20);
		};
		piece("clear", &|c| {
			c.clear(theme::table());
		});

		piece("vertical gradient", &|c| {
			c.draw_rect(
				screen,
				&ui::vertical(screen, theme::table(), theme::table_mid()),
			);
		});
		piece("shadow x5", &|c| {
			for i in 0..5 {
				ui::shadow(
					c,
					paint::rounded(
						skia_safe::Rect::from_xywh(900.0 + i as f32 * 100.0, 300.0, 240.0, 335.0),
						12.0,
					),
					18.0,
					14.0,
					0.5,
				)
			}
		});
	}
	let mut app = App::new(real_cards(), 5);
	let art =
		Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../target/art/riftbound-arts.axpak");
	if let Ok(pack) = art::ArtPack::load(&art) {
		app.set_art(pack);
	}
	app.front.settings.animations = true;
	app.front.go(Page::Hub);
	let deal_frames = std::env::var("FRAMES")
		.ok()
		.and_then(|n| n.parse().ok())
		.unwrap_or(30);
	time(&mut app, "hub, cards dealt in", deal_frames, &mut |app| {
		app.front.rewind(10.0, 0.25)
	});
	time(&mut app, "hub, at rest", 30, &mut |app| {
		app.front.rewind(10.0, 5.0)
	});
	app.front.still = true;
	time(&mut app, "hub, wall at rest", 30, &mut |_| {});
	app.front.still = false;
	app.front.go(Page::Collection);
	let collection_frames = std::env::var("CFRAMES")
		.ok()
		.and_then(|n| n.parse().ok())
		.unwrap_or(30);
	time(&mut app, "collection", collection_frames, &mut |_| {});
	let decks = playable_decks(&app);
	app.start(Some((decks[0], decks[1])), BotKind::Tactical)
		.unwrap();
	app.animate = false;
	play_for_human(&mut app, 30);
	app.refresh();
	time(&mut app, "board", 30, &mut |_| {});
	let board = app.board.as_ref().unwrap();
	if let Some(card) = board.view.players["P1"].hand.cards.first() {
		let center = board.element(Key::Object(card.id)).unwrap().rect.center();
		app.pointer_moved(center.x, center.y);
		time(&mut app, "board, hand card hovered", 30, &mut |_| {});
		app.rest_pointer();
		time(&mut app, "board, hand card zoomed", 30, &mut |_| {});
	}
}

/// Frame times at a phone's size (run with --nocapture): the window of a 1264 by 2780
/// phone with its system bars, drawn as the desktop host does (at most
/// `MAX_RENDER_SCALE` pixels per unit): the hub dealing, the collection scrolling, a
/// board at rest and while it animates.
#[test]
#[ignore = "prints frame times"]
fn phone_frame_times() {
	if !packs().exists() {
		return;
	}
	let (pixel_w, pixel_h) = (1264.0, 2780.0);
	let placed = place(pixel_w, pixel_h, (0.0, 176.0, 0.0, 95.0));
	let render = (2.0 / placed.scale).min(1.0);
	let (w, h) = (
		(pixel_w * render).round() as i32,
		(pixel_h * render).round() as i32,
	);
	eprintln!("drawn at {w}x{h} (design {:.0} wide)", placed.design);
	let mut surface = surfaces::raster_n32_premul((w, h)).unwrap();
	let mut time = |app: &mut App, name: &str, frames: u32, each: &mut dyn FnMut(&mut App)| {
		app.set_size(placed.design, crate::design::HEIGHT);
		app.set_frame(placed.frame, placed.safe);
		let mut draw = |app: &mut App| {
			let canvas = surface.canvas();
			canvas.clear(theme::table());
			canvas.save();
			canvas.translate((placed.x * render, placed.y * render));
			canvas.scale((placed.scale * render, placed.scale * render));
			app.draw(canvas);
			canvas.restore();
		};
		each(app);
		draw(app);
		let started = std::time::Instant::now();
		for _ in 0..frames {
			each(app);
			draw(app);
		}
		let per = started.elapsed() / frames;
		eprintln!("{name}: {per:?} a frame");
	};
	let mut app = App::new(real_cards(), 5);
	let art =
		Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../target/art/riftbound-arts.axpak");
	if let Ok(pack) = art::ArtPack::load(&art) {
		app.set_art(pack);
	}
	app.front.settings.animations = true;
	app.front.go(Page::Hub);
	let mut dealt = 0.0;
	let deal_frames = std::env::var("FRAMES")
		.ok()
		.and_then(|n| n.parse().ok())
		.unwrap_or(30);
	time(&mut app, "hub, cards dealt in", deal_frames, &mut |app| {
		dealt = (dealt + 0.03) % 1.2;
		app.front.rewind(10.0, dealt)
	});
	time(&mut app, "hub, at rest", 30, &mut |app| {
		app.front.rewind(10.0, 5.0)
	});
	app.front.go(Page::Collection);
	let collection_frames = std::env::var("CFRAMES")
		.ok()
		.and_then(|n| n.parse().ok())
		.unwrap_or(30);
	time(&mut app, "collection", collection_frames, &mut |_| {});
	time(&mut app, "collection, scrolling", 30, &mut |app| {
		let center = app.front.grid().viewport().center();
		app.front.wheel(center, -1.0);
	});
	let decks = playable_decks(&app);
	app.start(Some((decks[0], decks[1])), BotKind::Tactical)
		.unwrap();
	app.animate = false;
	play_for_human(&mut app, 30);
	app.refresh();
	time(&mut app, "board", 30, &mut |_| {});
	app.animate = true;
	time(&mut app, "board, animating", 30, &mut |app| {
		if !app.animating() {
			play_for_human(app, 1);
			app.refresh();
		}
		app.tick();
	});
}

/// Frame times of the dense grids (collection, decks) at the smallest zoom, drawn on the CPU
/// as the desktop does: `cargo test --release grid_frame_times -- --ignored --nocapture`.
#[test]
#[ignore = "prints timings"]
fn grid_frame_times() {
	if !packs().exists() {
		return;
	}
	let mut app = App::new(real_cards(), 1);
	let art =
		Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../target/art/riftbound-arts.axpak");
	if art.exists()
		&& let Ok(pack) = art::ArtPack::load(&art)
	{
		app.set_art(pack);
	}
	for (name, page) in [
		("collection", Page::Collection),
		("decks", Page::Decks),
		("settings", Page::Settings),
		("hub", Page::Hub),
	] {
		for zoom in [1.0, 0.6] {
			app.front.settings.card_zoom = zoom;
			app.front.settings.deck_zoom = zoom;
			app.front.go(page);
			let (w, h) = (2560, 1440);
			let mut surface = surfaces::raster_n32_premul((w, h)).unwrap();
			let (design, scale, x, y) = fit(w as f32, h as f32);
			app.set_size(design, crate::design::HEIGHT);
			let mut times = Vec::new();
			for frame in 0..12 {
				let start = std::time::Instant::now();
				let canvas = surface.canvas();
				canvas.clear(theme::table());
				canvas.save();
				canvas.translate((x, y));
				canvas.scale((scale, scale));
				app.draw(canvas);
				canvas.restore();
				if frame >= 2 {
					times.push(start.elapsed().as_secs_f64() * 1000.0);
				}
			}
			times.sort_by(f64::total_cmp);
			eprintln!(
				"{name} zoom {zoom}: median {:.1} ms, worst {:.1} ms",
				times[times.len() / 2],
				times[times.len() - 1]
			);
		}
	}
}

/// Frame times while the collection scrolls a notch a frame, with the art pack (when built),
/// drawn on the CPU at 1600 by 900: the worst frames are those that decode art inline (`cargo
/// test --release collection_scroll_frame_times -- --ignored --nocapture`).
#[test]
#[ignore = "prints timings"]
fn collection_scroll_frame_times() {
	let art =
		Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../target/art/riftbound-arts.axpak");
	if !packs().exists() || !art.exists() {
		return;
	}
	let mut app = App::new(real_cards(), 1);
	app.set_art(art::ArtPack::load(&art).unwrap());
	app.front.go(Page::Collection);
	let (w, h) = (1600, 900);
	let mut surface = surfaces::raster_n32_premul((w, h)).unwrap();
	let (design, scale, x, y) = fit(w as f32, h as f32);
	app.set_size(design, crate::design::HEIGHT);
	let mut times = Vec::new();
	for frame in 0..90 {
		app.tick();
		let start = std::time::Instant::now();
		let canvas = surface.canvas();
		canvas.clear(theme::table());
		canvas.save();
		canvas.translate((x, y));
		canvas.scale((scale, scale));
		app.draw(canvas);
		canvas.restore();
		times.push(start.elapsed().as_secs_f64() * 1000.0);
		if frame >= 2 {
			app.wheel(design / 2.0, 450.0, -1.0);
		}
		std::thread::sleep(Duration::from_millis(16));
	}
	let over = times.iter().filter(|time| **time > 16.0).count();
	times.sort_by(f64::total_cmp);
	eprintln!(
		"collection scroll: median {:.1} ms, 90th {:.1} ms, worst {:.1} ms, {over} frames over 16 ms",
		times[times.len() / 2],
		times[times.len() * 9 / 10],
		times[times.len() - 1]
	);
}
