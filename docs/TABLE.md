# Riftbound's table: code

How Riftbound's client in AxTable is built (`games/riftbound/client`, crate
`arbiter-x-table-rift`): its files, how a game in progress becomes a table, what it draws, art
packs, games with another player, its tests. The shell it plugs into, the toolkit and the
card layer: `docs/table/CODE.md` at the root of the Arbiter X checkout; the look and the
decisions: [DESIGN.md](DESIGN.md). Paths are written from that root. A4, American
English.

Contents:

1. [Workspace and files](#1-workspace-and-files)
2. [A game in progress](#2-a-game-in-progress)
3. [Drawing](#3-drawing)
4. [Art packs](#4-art-packs)
5. [Games with another player](#5-games-with-another-player)
6. [Tests](#6-tests)
7. [What a build may hold](#7-what-a-build-may-hold)

## 1. Workspace and files

`games/riftbound/client` is a Cargo workspace of its own (its lock file; the shell's target
folder, `target/gui`, its profiles and lints). It holds no program: `ax.py table ...` writes
the program that links the shell with this crate's `ENTRY` (`ax_game.py`: `CLIENT`,
`CLIENT_CRATE`), without its default feature `test-cards` (`arbiter-x-kernel-rift/test-cards`: the
engine's synthetic cards, what the tests play with and `--test-cards`).

```bash
python3 ax.py table desktop                   # the program, into the play folder
AxTable                                     # the hub (packs beside the program)
AxTable 7 --deck ogn-251-298 --vs ogn-265-298 --bot novice
AxTable 21 --deck ogs-023-024 --vs ogs-017-024 --shot board.png --after 40
```

`--shot FILE --after N [--size WxH]` draws the board offscreen after N of your decisions (a
bot plays them) and writes a PNG, without a window; `--page NAME` draws a front page instead
(`hub`, `play`, `decks`, `collection`, `builder`, `builder-deck`, `play-yours`,
`play-opponent`, `play-decks`, `play-custom`, `play-online`, `settings`, `history`,
`statistics`, `about`, `report`); it changes none of the player's files;
`--decks DIR` (the shell's: another folder for the player's files) reads `DIR/settings.cfg` (zooms). With `AX_SHOTS=1`, the tests write
more screens to `target/gui-shots` (sheets: `cargo test keyword_sheets -- --ignored`).

Working on it: the checks are in [CLAUDE.md](../CLAUDE.md), "Verification"; for the browser,
`cargo clippy -p arbiter-x-table-rift --target wasm32-unknown-unknown -- -D warnings` with
`ax.py table web`'s WASI SDK settings.

```
games/riftbound/client/src/
	lib.rs         Riftbound's Entry, and the shell's parts under the names its code uses
	tests.rs, tests/   the table's tests, with the test cards (section 6)
	riftbound/     Riftbound's client; the only place that names its engine:
		launch.rs      its packs, art and files, the command line, a phone's and the browser's start
		client.rs      App as a Client: the calls passed on, the keys' Riftbound meaning
		app.rs, app/   the client's state and input: question popups, chain box, undo, replay,
		               saves, LAN games (network.rs), damage and effects, chat, the end screen
		board.rs, board/   GameView and legal choices -> board elements and drop targets
		front.rs, front/   hub, play, decks, deck builder, collection, played games, a game's
		               numbers, statistics, settings pages
		paint.rs, paint/   the painter and rules text; card faces, states on a card, icons (one
		               file each); domains.rs: the six domains' colors
		art.rs, art/   art packs and the art cache (memory budgets on phones): pack.rs the packs
		               in use, index.rs the tokens and icons a pack adds, images.rs which image a card needs,
		               how much is kept and WebP, glyphs.rs the card back and icons
		inspect.rs     the card sheet over the whole screen
		settings.rs    preferences (settings.cfg)
```

A game in progress, its records, its bots, its decks and the games online draw nothing: they
are in `games/riftbound/client/play` ([PLAY.md](PLAY.md)), named here under the client's own paths
(`crate::riftbound::session` and the others: the re-exports in `src/riftbound.rs`).

The crate names the kit's pieces as its own (`crate::theme`, `crate::text`, `crate::ui`,
`crate::cardkit`: the re-exports in `src/lib.rs`). Its `Painter` holds the kit's `Text` and
adds rules text with icons, card art and card faces (it derefs to `Text`, so `&painter` goes
where a `&Text` is asked). Its `Drag` is a `Hold<Drops>` of the card layer with the element
and card held, and it keeps which of its events show what and where (between which piles a
card flies, which event stamps a battlefield). Its own beside the table: the art pack reader,
the settings file, the transport of games with another player, the player's folder. A
screenshot without `--game` is this game's in a build that holds it.

## 2. A game in progress

The session holds everything a host needs except drawing:
who plays (a bot, `BotKind`; a second bot in your seat, `Session::watch`; a player on the
network, `Session::lan`), the bots behind `thinker.rs`, bot pacing
(`tick`), the viewer (`Session::viewer`), the narrated log (`Narrator`,
`events_for`), undo, saves and replays.

The loop:

```
viewer   = session.viewer()
view     = game.view(viewer)                         // redacted GameView
events   = game.events_for(&log[narrated..], viewer) // new events for this viewer
legal    = game.legal_choices(player)                // when a human must decide
...draw view, animate events, map legal choices to clicks...
game.apply(player, legal[i].clone())                 // the only way to act
```

Bots get only their own view: `bot.decide(&game.view(Viewer::Player(p)), &legal)`.

### 2.1 Legal choices become clicks

The rule: **every legal choice gets an anchor**, a board element or a button. A choice the
board cannot place is still a button or a row of the choice panel, so nothing is ever
unreachable (the tips list holds every legal choice). The test
`every_legal_choice_is_reachable` (`tests/questions.rs`) checks it over seeded games.

| Choice | Anchor | Gesture |
| --- | --- | --- |
| `Play { card }` | the card (hand, Champion Zone, facedown); a card with no element on the table (played from the trash) is a row of the "Also possible" window | drag onto the table; click the row |
| `Destination { to }` | the base or battlefield `to` (`Location`) | the drop, or a click on the lit place |
| `Target { unit }` | the object `unit` | the drop, or a click on the lit card |
| `NoTarget` | the Skip button | click |
| `OptionalCost { pay }`, `Use`, `Decline`, `TakeNone`, `Recycle`, `KeepOnTop` | rows of the question window | click |
| `Mode`, `NameTag { tag }`, `Player { player }` | rows of the question window, or the player's plate | click |
| `CancelPlay`, `CancelMove` | the Cancel button | click, right click, Esc, a phone's Back |
| `Hide { card, battlefield }` | the card | drag onto the battlefield |
| `Activate { source, index, target }` | the source; a menu when one drop has several answers | drag the source onto its target, or anywhere on the board when it chooses nothing there |
| `StartMove { to }`, `SelectMover { unit }`, `ConfirmMove` | each unit, the destination | drag units where they go (planned, `App::plan_move`), then "Confirm move" sends them (`send_plan`) |
| `ChooseFight { battlefield }` | the battlefield | click |
| `AssignTo { unit }` | the damage split's panel | plan, then Confirm |
| `PutTrigger { source }` | the trigger's source | click |
| `Take { card }`, `Discard { card }` | the card (its face in the question window when it is not on the table) | click |
| `PayPower { recycle, less_power }` | a row of the payment panel | Pay |
| `Mulligan { set_aside }` | the hand's cards, then Confirm | pick, confirm |
| `EndTurn`, `Pass` | the End turn and Pass buttons | click (a phone's End is held, `END_HOLD`), Space or Return |

The gestures are the decisions of [DESIGN.md](DESIGN.md), section 3.

The board computes, for the current legal list, a map from anchor (`board::Key`: an object,
a place, a player's plate, a button) to choice indexes (`anchor_of` in `board.rs`; the
elements are built in `board/build.rs` and `board/build/`). Playing, hiding and using an
ability are never a click (`board::by_drag`); moves are never a click either
(`board::drag_only`). One anchor with several
choices opens a small menu with the choices' labels from `Narrator::choice`.

### 2.2 Where a held card can go

Where a card can go comes from the engine, not from the client: on press, `PlayDraft::answers`
walks the play the engine would stage, answering single-answer steps as the engine does, and
the first step with several answers gives the drop targets (`PlayAnswer::To` -> places,
`PlayAnswer::Target` -> units). A play with no such step drops anywhere on the board (units to
the place the draft names). The drop sends `Play`, then the answer; the steps left (a second
target, Accelerate, a mode) are asked on the board or in the choice panel. Hiding comes from
the `Hide` choices. A move drop only plans the move; "Confirm move" sends `StartMove`,
`SelectMover`, `ConfirmMove`, one Standard Move per place (`send_plan`). The engine's mover
check is crate-private (`eligible_movers`), so a planned move the unit can't make is dropped
with a message.

Playing a card is staged in the engine (rules: play.steps): `Choice::Play { card }`, then
`Decision::Play { card, step, to, targets }` asks one `PlayStep` at a time. Steps with a
single answer are answered by the engine itself, so the client only sees real questions.

**What the kit draws on the table**: the pause menu, the game's end, the undo
panels, a payment, a damage split, the panels before a game, the chat and the close buttons
draw their buttons through the kit's `Ui` on one `Input` (`App.panels`, hits named by
`pause::Panel`), and that input is also how they are clicked: `released` asks it once which
button the press began and ended on (`panels.release`), checks that it is still of the panel
on top (`panel_live`) and does it (`panel_press`, which a key reaches too). A click away from
a panel that dims the table is a hit as well (`Panel::Away`, the `outside` of `Ui::sheet`).
Which panel owns a press is still the app's state (`modal()`, `damage_covers`, ...). A
button is clicked where the last frame drew it, so a test draws a frame before it clicks
one (`tests::frame`; `tests::click` does).

**Effects**: a press ripple on buttons, chips, the hub's rows and tiles (`theme::ripple()`); a
page comes in with a 180 ms fade and a short rise (`front::PAGE_IN`).

## 3. Drawing

How a frame reaches the GPU is the shell's (`docs/table/CODE.md`, section 4).

**Dense grids**: the collection, the builder's cards and the deck grids draw each
card face or deck box once into an image at its size on screen, with its shadow
(`Painter::cached`, keyed by what is drawn, its state, its pixel size, the card style and art;
up to 160 MB, 48 MB on a phone or tablet, then it starts over; art packs turned on or off empty it). Text layout is the
cost there, not images (`cargo test --release grid_frame_times -- --ignored --nocapture`
measures it). The browser build keeps them too.

**Card wall** (an art pack has the wall as the card `wall`, a small plain picture `art.py`
makes, which the client blurs and repeats; what follows on small card images is for a pack
without it): with the art pack, the front pages draw a wall of unit art behind everything
(`front/hub.rs` `card_wall`): staggered rows, blurred, at 22% opacity, under a gradient into the
table color, rendered once per size and kept as an image, in a browser too (`Painter::kept`).
Its pictures are small ones (`ArtPack::small`: the smallest size, decoded on the worker thread,
and fetched 180 pixels wide when the card has only an address; a browser's page asks the usual
address, as a site that hosts the files has one size): a card not there yet is left out and the
wall is drawn again when it comes, so a page never waits for it. The hub starts them as soon as
it opens, when the pack has no picture of the wall (`prefetch_art`). Embers drift up over it (`ui::embers`:
sparks whose place is a function of the time). The wall is one blurred tile whose columns and
blur wrap (`TileMode::Repeat` cropped to the tile), drawn twice and sliding left at `WALL_SPEED`
(9 px/s), for good. A page with only this motion is drawn 15 times a second, in a browser too
(`AMBIENT_FRAME`, `table/src/pace.rs`).
On open, the hub's five cards are dealt in (up from below, then fanned; `DEAL_TIME`,
`DEAL_STAGGER`), timed from the first frame drawn since that frame can be slow. Both follow the
Animations setting; screenshots (`--shot`) and tests set `Front.still`.

**Art decoded off the frame** (the card layer's `pictures`, held as `ArtPack::pictures`): up to
four worker threads read and decode the hub's fan and every card of the game's decks before
they are drawn (`ArtPack::prefetch`, kept by `Pictures::poll` on each tick; answers from before
an art pack was switched are dropped). A card drawn before its image is decoded is drawn
without it and handed to them: no frame waits for an image, whether it comes from a pack's file
or from the host. A picture taken of one drawing (`--shot`) decodes in that drawing, to be whole
(`Pictures::set_at_once`). A browser has no thread for it: images are decoded by the page
(`Client::art_jobs`), or when first drawn.

**A list loads what it shows** (`arbiter_x_play::remote`, `wanted`): a list of cards draws only the rows in
view and asks ahead for a screen below and a row above (`prefetch_shown`). The images to fetch
are given to the host last drawn first, in the list's order, and one that no drawing asked for
in the last rounds is forgotten (`STALE_ROUNDS`): a list scrolled fast to its end fetches its
end, not every card it passed. A card drawn again is asked again. The same holds for decoding:
what a drawing asks for goes to the front of the workers' line, and what earlier drawings
asked for falls off its end past 24 of them; the page decodes eight at once, and the rest wait for a later drawing. What a game asks ahead (`prefetch`) is never forgotten and
comes after what is drawn.

**How much art is held**: 256 MB of decoded images and 96 MB of fetched files on a computer,
96 MB and 32 MB on a phone or a tablet, the least recently used going first. A browser's page
starts with the computer's share and takes the phone's at the first touch
(`CardArt::tighten`): it cannot tell what it runs on before.

**Less work per frame on the CPU path**: the hub's fan is drawn once into a layer after the deal
when nothing moves (with animations it floats, `fan_float`), the phone hub's shade and glow too;
`cargo test --release phone_frame_times -- --ignored` times the phone pages
(`FRAMES`, `CFRAMES`).

## 4. Art packs

Packs of `kind: arts` (`riftbound-arts.axpak`, or inside any
`*.axpak`), read from the packs' folder, `riftbound-arts.axpak` here or next to the program,
`target/art`, and `--art PATH`. They add up (`arbiter_x_pack::art`, which every game reads its art packs with: a later pack wins
for a card both have; a pack made for another `ruleset` is passed over).
The Settings page's Packs tab turns each one on or off (`ArtPack::set_enabled`; saved as
`art_off`, the ids turned off) and the card and deck packs too (`packs_off`).

`ax.py rift art` builds the art pack in one command: it downloads the catalogue (the public
tcgexplorer release, into `target/art/catalog`) and the largest rendition of each card that no
cache has yet (into `target/art/images`, from Riot's image hosts only), then packs them (`tools/artpack.py`
of the root). `--cache FOLDER` names another cache to read.

```bash
python3 ax.py rift art        # -> target/art/riftbound-arts.axpak
python3 ax.py rift art --offline   # download nothing
python3 ax.py rift art --catalog DIR --cache DIR --out FILE --height 520
python3 ax.py rift art --recode PACK.axpak    # its JPEGs as WebP, no caches
```

For each card id of the card list (`games/riftbound/data/cards/*.yaml`), it finds the printing in the
catalogue (`set-*-en-v1.json.gz`), hashes its `displayUrl`, `imageUrl` and `thumbnailUrl`, and
takes the largest one found in the caches. The image is converted to WebP (quality 80, at most
720 pixels on the long side by default). Skia's prebuilt binaries have no WebP decoder, so
the client reads it with the pure Rust `image-webp` (`arbiter_x_kit_card::pictures::decode_webp`); it reads JPEG too.

**Decoding art** (`arbiter_x_kit_card::pictures`; what is this game's of it, the budgets:
`src/riftbound/art/images.rs`): an image is decoded at the size it is drawn, in
eighths of its full size (from 2 to 8): the caller says what part of the image covers
what rect, and the canvas gives the pixels. A board card on a 2× screen needs half the width,
a quarter of the memory; a hand card about three quarters; the zoomed card all of it. A JPEG
decodes at that size directly (Skia's codec scales in eighths), WebP is decoded whole and
scaled down. A larger one serves a smaller need, and decoding a larger one drops the smaller.
On a GPU canvas (OpenGL, Metal) the image becomes a GPU texture the first time it is drawn and
the CPU copy is dropped. The workers decode a game's cards ahead at a hand card's size.

The file `riftbound-arts.axpak` holds two pack folders like the card and deck packs, zipped with
the images stored, not compressed: the card images and the icons, each listed and turned off
on its own in Settings (Packs):

```text
riftbound-art.arts/
    manifest.json      format 3, kind: arts, id riftbound-art, version (the date), uses
                       [riftbound], the Riot notice in notes
    index.json         generated, cards: id -> {file, width, height, landscape, artist},
                       missing: the ids without an image,
                       tokens: name -> card id
    art/ogn-001-298.webp
    art/back-main.webp
riftbound-icons.arts/
    manifest.json      kind: arts, id riftbound-icons, the same version
    index.json         cards: none, icons: name -> {size, shapes}
    icons/rune_fury.svg
```

Beyond the cards:

- **Runes**: the six rune cards are in the card list, so they are cards of the pack like any
  other.
- **Tokens**: a token a game makes has a generated id (`token:recruit:1`), not a printing's.
  `tokens:` names the printing that shows each kind (Recruit, Sprite, Gold, Bird, Reflection,
  Mech, Sand Soldier, Bomb, Shadow Clone, Tentacle: the builder's `TOKENS`); the printings the
  card list does not have are downloaded and packed like cards. `ArtPack::art_key` sends a
  token's id to that image.
- **The card backs**: `back-main`, the blue back of Main Deck cards (the English Wikipedia's
  file), and two the builder makes from it by its colors: `back-rune`, the white back of the
  Rune Deck, and `back-dark`, the black back of legends and battlefields.
  `paint::card_back` draws the blue one wherever a back is shown (hands, decks, facedown
  cards), cropped to cover; `paint::card_back_of` the others (the Rune Deck on a plate, the
  other player's battlefield while it is chosen).
- **Icons**: Riot's Riftbound glyphs (24 by 24 SVG: `rune_fury` … `rune_order`,
  `rune_rainbow`, `energy_0` … `energy_12`, `might`, `exhaust`, `colorless`, `champion`,
  `artist`, `card_type_*`). The builder reads each file into shapes (an SVG path with a color
  or a linear gradient) written in the index, so the client draws them as vectors with no SVG
  reader; the files are kept under `icons/`. Drawn: Power symbols (`paint::power_gem`:
  the domain's rune, `rune_rainbow` for any domain), Energy in rules text
  (`paint::energy_badge`), and in the text's color (`art::glyph_inked`): in a card's rules
  text (`Painter::card_rules`, as printed cards do) Exhaust for the word in a cost ("Exhaust:")
  and Might for the word after a number ("+2 Might"); the card's type before its type line
  (`paint::type_glyph`; a champion's own icon), on cards and in the detail view; the artist
  icon before the artist's name there. Not drawn: `colorless`.

The back and the icons are the pack's skin (`art::back`, `art::glyph`): they draw nothing
when no pack in use has them, and the caller then draws its own (the drawn back, the diamond,
the disc), so the client looks as before without an art pack.

Packs add up like folders filling one resource folder: the art pack can sit beside
`riftbound.axpak` or be zipped with the other packs into one file (`arbiter-x-kernel-rift-cli pack zip`
copies its images byte for byte; `pack check` lists it as `arts`). The engine reads only its
manifest.

The pack is Riot material: never committed (it lives in `target/`), copied only into the
user's own play folder. What a build that is given away may hold: section 7.

## 5. Games with another player

What any game needs is Arbiter X's (`docs/table/CODE.md` section 2: `arbiter_x_play::meeting`, `rooms`,
`chat`, `lockstep`; `arbiter_x_kit_card::rooms`, `chat`; `relay/client`). Here: the messages and the
addresses (`client/play/src/lan.rs`), the match agreed on (`client/play/src/meeting.rs`), the game in step
(`client/play/src/session/remote.rs`), the room's seats (`front/waiting.rs`).

**Local network games**: on the Play page, the LAN tab plays someone on
the same network (desktop, or the browser opened through `serve.py`). One player chooses a deck
and Host a game: a five-letter code shows (letters only, no I, L or O). The other chooses a
deck, types the code and Join. The guest asks the network for the code over UDP (port 47842 to
47845: the limited broadcast, this network's `.255` and this machine), the host answers with its
TCP port, and the two connect (`relay/client`; one JSON message per line, a reader thread per
connection). The guest sends its deck, the host checks it and answers with the game (the host is
P1) and a seed (`client/play/src/meeting.rs`). Both roll the same dice from the seed (shown from each side),
and the winner's pick goes over the wire. Then both run the same engine in lockstep
(`Session::lan`): only choices are sent, each with the journal length before it and the state
hash after it, so a drift is caught at once. The seat at this screen is `session::me()` (P2 for
the guest; per thread, set when a session goes on screen). An undo is asked of the other player
first, and both games go back together once they agree (`lan.rs`). A player who leaves (or loses
the connection) concedes: the other wins. The finished game is kept in the history with its seat
(`GameRecord.seat`), so its replay shows it from your side. "New LAN game" goes back to the Play
page. Windows asks once to let the client through its firewall when hosting. The test
`lan_game_plays_between_two_clients` plays a whole game between two clients in one process. A
line longer than 1 MB ends the link (`relay/client/src/native.rs` `LINE_MAX`), and a guest the host turns
away (another version, an unreadable or unplayable deck, gone before its deck came) leaves the
host waiting for the next one with the same code, a toast saying why (the test
`hosting_survives_a_malformed_hello`).

**Online games**: "Online" beside LAN on the Play page plays someone anywhere, through the
common server (`relay/server/`, AxRelay; `relay/server/README.md`). Host a game opens a WebSocket to the
server, which gives a six-letter code ("Reaching the server…" until it comes); the other player
types it and Join. The server links the two and passes their messages, unread: from the guest's
`Hello` on, the game is the local network's, message for message (`lan::Message`), so
`client/play/src/meeting.rs` and `Session::lan` are shared; only how the two meet differs (`lan::Net`;
`Host::online`, `Join::online`). On the desktop and a phone the connection is `relay/client/src/conn.rs`:
one thread, tungstenite, TLS by rustls with ring and the certificate authorities built in (the
same check on every system), a ping every 10 seconds, frames of 1 MB at most. In the browser it
is the page's WebSocket (`relay/client/src/web.rs`). A guest turned away leaves the host with a new code (the
connection became that guest's). **The server's address** is `Settings::server`, else
`lan::DEFAULT_SERVER` (`wss://ax.bitsycore.com/endpoints/riftbound/`, one path per game; an
address typed as `https://` is kept as `wss://`). Settings, Game, "Online server" shows which is
used: Default, or "Another…", which opens the shared dialog (`arbiter_x_kit_card::rooms::server`) with a warning first
(whoever runs the server sees your games, deck lists and chat, and can be anyone), then the
address. Only what `lan::server_address` accepts is kept: `wss://` and a plain host, an optional
port and path; `ws://` for this machine only; no user name, query, space or control character;
200 characters at most. An address in `settings.cfg` that fails the check is dropped. What a
server says to the player (its errors) is cut to 120 characters with control characters removed
(`lan::greeting`). **Rooms** (`front/rooms.rs`, `client/play/src/meeting.rs`): online, a host opens a room
with a name (listed by the server when it has one) and an optional password; "See open rooms"
asks the server's list (`lan::Rooms`, read by `lan::rooms` as a stranger's words) and joins from
it; a locked room asks for its password. Host and guest wait in the room, a screen of the Play
page (`front/waiting.rs`, `Front::lobby`, `meeting::Lobby`): the two seats with each player's
deck, the code, the match, the chat. The host's `Message::Lobby` tells the guest the room, the
host's deck and the match, and is said again when one changes; a guest's deck change is
`Message::Deck`; `Chat` carries what they say, and the host's Start sends `Welcome`. A new
setting of a room is a group of `lobby_settings` and a field of `Message::Lobby`. What the other
player wrote and a room's name are drawn as text only, control characters dropped, cut to
length. **A cut connection** (`relay/client/src/steady.rs`, shared by the desktop and the browser through a
small `Pipe` trait): the player's id (`lan::player_id`, `player.id` in the player's files, 32
hex digits from the system's random source, told to the server only) lets them back into their
seat, which the server keeps 5 minutes. The link tries again at once, then every 3 seconds for
270; every message is numbered (`"n"`) and kept, a client back on the line says how many it has
(`{"resume":N}`) and the other sends the rest again, so `Session` and the dice see each message
once and in order and know nothing of the cut. `Link::standing` (Up, Rejoining, Away) feeds the
table's status line; `Link::other_left` is true on the server's word, or the other client's that
it let the game go on purpose (`{"bye":true}`, sent when a standing link is dropped): the one
end of a link that is a win (`Session::remote_tick`); any other end stops the game with no
winner. Tests: `relay/client/src/steady.rs` (a pretend server), `native.rs` (two clients, a real server,
a cut), `session/remote.rs` (a whole game with both connections cut every few moves; who wins
after a long absence). **The app closed, the page reloaded**: a running online game is kept like
a bot game (`current-game.json`, `App::save_running`) with what brings its player back
(`GameRecord::online`, a `lan::Kept`: the server, the code, the line's number). Closing the app
parks the link (`App::park`, on drop: no `bye`, so the other player waits as for a cut); leaving
the game inside the app still says `bye`, and removes the save. The hub's Resume asks the server
for the seat (`Link::back`: the same `back` request; "no game with this code" when the wait is
over) and opens **a new line**: every frame carries its line (`"e"`), a client takes a higher
one and forgets its counts, older lines are void, and `Link::take_reset` tells the session. Both
then stop playing and say where their game is (`Message::Sync`: journal length and state hash);
the one ahead sends what the other lacks (`Message::History`, in parts of 24 kB, the last with
the state's hash); equal lengths with different hashes, or a catch-up that does not fit, is out
of step. Picks not yet confirmed are dropped first. Only a game just taken up from its save
accepts choices of its own player in a catch-up (its save may lack the last ones). A game that
ended while its other player was away is caught up the same way (the one whose game is over
compares too). **Between two games of a match** the save is the game that just ended, as against
a bot, with its `Kept`: closing on the end of a game or while the next one's battlefields, decks
and first player are chosen parks the link too (`App::park`), and Resume comes back to the end
of the last game. `Sync` names the game (its seed): a player at the same game is compared as
above; one already choosing for the next (`Kickoff`, which says so with a `Sync` of that game at
0 and makes its choices again from nothing, `Kickoff::again`) is joined there by Next game; any
other game is out of step. Next game waits until the two stand the same. Leaving those choices
inside the app says `bye` and removes the save. The dice before a match's first game are not
kept. **A dead line**: with nothing heard for 10 seconds a link asks the server whether it is
there (`{"there":true}`, the one frame the server answers itself), and without an answer in 8 it
leaves the connection and comes back as after a cut (`Steady::ask_there`): a browser cannot ping
and learns late that a connection died. **A server that started again** knows no game: each
link comes back the same way with the key the server told when it linked the two (kept with
the saved game, `Kept.key`, never exported), the first opens the game again and the other
joins it (`relay/server/README.md`). A connection let go is closed in order (`relay/client/src/conn.rs`
`end`: the goodbye sent, then read until the server closes), so the goodbye is not lost to a
reset. Tests: `relay/client/src/steady.rs` (lines), `session/remote.rs` (a save behind, even and ahead; a
game ended meanwhile; a match between two games; the hostile catch-ups), `tests/records.rs` (two
apps on one folder, a game and a match). **A guest checks the game it is offered**
(`client/play/src/meeting.rs`, the local network too): its own deck in its seat, no test override (a
head start, a chosen hand), a duel, a match of 1 or 3, a game that starts; else it leaves and
says why. Tests: `two_players_meet_online_by_the_servers_code`,
`a_guest_refuses_a_game_it_did_not_ask_for`, `another_server_is_named_only_after_its_warning`,
and in `relay/client` the addresses, the server's answers and two clients through a real server.

**Trust on the local network.** The two clients play in lockstep: each holds the whole game,
both hands and both decks included, and only hides from its screen what its player may not see.
Nothing is encrypted or authenticated, and a changed client could read the other player's
hidden cards or send what it likes (the state hash catches a drift, not a reader). Play on the
local network only with people you trust; a game against strangers would need a server that
holds the game and sends each player only their own view. Online is the same between the
two players (the connection to the server is encrypted, and the server could read the
game): the relay is step 1, the server as the authority step 2 (not built).
The browser can't search the network or connect to another machine, so the page goes
through a relay on its own server over a WebSocket (`relay/client/src/web.rs`, `/lan`): it sends
`{"host": CODE}` or `{"join": CODE}`, waits for `{"connected": true}` (or `{"error": …}`),
then each text frame is one game message. The relay is `serve.py` in the web folder
(Python 3, nothing to install): it answers and sends the code queries and holds the TCP link
like a desktop client, so browser and desktop players meet both ways.
`the_web_relay_meets_desktop_clients` runs `serve.py` against desktop clients (skipped
without Python).

## 6. Tests

`cargo test` in `games/riftbound/client` runs the table's tests; `ax.py verify` runs its fmt,
clippy and tests after the shell's (`--no-table` skips them). The slow ones are ignored by
default (`-- --ignored`).

The tests with the test cards are in `src/tests/`, one file per topic; their shared helpers
(a test app, clicks, drags, whole games by clicks) are in `tests.rs` beside it. Each module's
own unit tests stay at its end.

Layouts are checked without a window (`docs/table/CODE.md` section 6): every legal
choice is reachable, and whole games are played by clicks (press and release on element centers, popups and the mulligan included), on the test cards
and on real decks; the opponent's hand shows only backs. The tests draw the
screens they name and write them to `target/gui-shots` with `AX_SHOTS=1` only (a PNG takes
much longer than its frame); they are not committed.

## 7. What a build may hold

Riot's policy for developers is at <https://developer.riotgames.com/policies/riftbound>. It does not
approve apps with automated rule enforcement, and allows Riftbound assets only as its API
provides them, with a key that may not ship in a client. What the builds of this project hold:

- A build that is given away never holds the art pack: no card face is in it. The card backs and the
  game's icons are in the pack of image addresses it may hold (`ax.py rift art --links`).
  `ax.py table desktop` and `ax.py table ship` refresh a local play folder, which holds it: that folder is not a release.
- The art fetcher is **off by default** on the desktop and phones. The player turns it on in
  Settings (Display, "Fetch missing pictures online", shown when an art pack holds addresses: `ax.py rift
  art --links`) and each image comes from Riot's own image host as it is drawn, into the
  player's own cache (`art-cache` in the player's files; the root's `table/play/src/fetch.rs`, with the addresses `client/play/src/art.rs` allows). Only that
  host is ever asked, over HTTPS, with no redirect followed and a size limit.
- The page for a public site (`ax.py table release-web`)
  holds no card image either: it streams them the same way, and is on there since it has no
  other art (`table/web/README.md`, "A public site"). Its owner may choose to host the images
  instead (`release-web --art`: files under `art/`, taken before Riot's host is asked;
  [DEPLOY.md](DEPLOY.md)): that folder is the art, and is never in the repository.
- No API key is compiled in, and no Riot data: cards come from packs at runtime.
- The pack's printed text is the official English text, and a card shows it as printed.
- The notice "not endorsed or sponsored by Riot Games" is in this repository's `README.md`,
  and under the browser page's own (`NOTICE` in `ax_game.py`).

The public page is <https://ax.bitsycore.com/riftbound/> (how it is put on a server:
[DEPLOY.md](DEPLOY.md)).
