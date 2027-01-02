# Riftbound's table: design

The look of Riftbound's client in AxTable, how its table behaves, and the decisions taken
while playing it. Keep them when adding anything. The rules every table of AxTable follows
(the theme, the one accent, the kit's elements, the one sound) are the shell's:
`docs/table/DESIGN.md` at the root of the Arbiter X checkout. How this client is built:
[TABLE.md](TABLE.md); its platforms: `docs/table/PLATFORMS.md` at the root. A4, American
English.

Contents:

1. [The look](#1-the-look): the rules, card faces, the screens
2. [The table](#2-the-table): acting, questions, motion, a game's start and end
3. [UX decisions](#3-ux-decisions): numbered, cited by number elsewhere
4. [Code decisions](#4-code-decisions)
5. [Sound](#5-sound)

## 1. The look

What is Riftbound's alone is in `riftbound/theme.rs` and `riftbound/sizes.rs` (and
`paint::domain_toggle`); the rest of the look: `docs/table/DESIGN.md` section 1.

### 1.1 The rules

- One dark table, lit at its center, with a fine grain and darker corners; open base rows.
  With an art pack its ground is one painting as a tint (`GROUND` in
  `app/draw.rs`, `rad-160-167`; `riftbound::theme::TABLE_SCENE_ART`, 25% of it, `TABLE_SCENE_BLUR`, 8;
  kept as one picture, `Painter::kept`). A battlefield is as far from a base's tray as from
  its neighbor (`riftbound::sizes::BATTLEFIELD_GAP`, 10).
  A battlefield is its painting (`paint::mat_art`: a little soft, dimmed to
  `riftbound::theme::MAT_ART`, darker toward its edges, its header band dark) in a metal frame
  (`ui::frame`). The hub stands on the card wall, as every page.
- Cards carry the color: the domain on the card's name band and cost ring, nowhere else; every
  card's edge is the same faint ivory line.

### 1.2 Card faces

One anatomy (`paint.rs` `card_face`) in three sizes picked by width (board 80, hand 125, large
200): the art framed in the body (a margin, rounded, a hairline), the cost ring top left, the
Might disc top right (Power gems under the cost; a legend's domains where the cost would be),
the name, the type line between two hairlines in the card's color (tags drop from the end when
it is too wide; the champion's own tag first), keyword tags colored by kind
(`keywords::TagKind`), the rules text on its panel. Board cards keep the art to the edge and no
type line; under 56 wide a card shows its art only (`thumb_face`). A rune with its picture is
the printed card in every style, without it solid; battlefields are full-bleed. "Art" style
(Settings) draws the printed card instead.

**Two card styles** (button or A, `--full-art`): **clean** (the frame drawn from pack data,
readable from afar, the card's art seen through its art window, cropped from the printed card)
and **full card art** (the printed card itself, with live Might, damage and status marks on
top). Battlefields show their art faintly behind their area; the detail panel credits the
artist. Without an art pack both styles draw the frame.

**Shapes by type**: a card without art shows its letter in a window shaped by
its type, so it is known from afar even small: a unit's stays a rectangle, a spell's is an arch
(round on top), a gear's a hexagon (`paint::type_window`; a card without a domain fills it a
touch lighter, `cardkit::theme::CARD_GROUND_NEUTRAL`).

**Name bands**: a card's name sits on a band in its domain's color, as printed cards color
their name bar
(`paint::name_band`); a card of two domains blends from the first to the second, left to
right, and a card without one gets a neutral band. Card edges, clean and printed, are one faint
ivory line (`card_edge`), so no colored border clashes with a printed card's own frame. Deck
boxes keep their blended edge (`paint::edge_stroke`).

**A board card's text** keeps one size (7.5 units for a card 80 wide, `faces::BOARD_TEXT`):
shrunk to fit more, it reads less. It starts a gap under the name and is cut between two lines,
never through one, with three dots for what is left out (`fitted_text`); the wheel over the
card scrolls it a line a notch, with dots above too once it has moved (`App.text_scroll`,
`Painter::text_from`), and the card's zoom and its sheet show it all. An exhausted card's picture lands on whole pixels, so its text is as
sharp as an upright card's (the kit's `cache`).

### 1.3 The screens

**The hub**: the pages down a
dark rail with Play as the one accent, a fan of five champions picked for their crop on the
painting, `front::HUB_FAN`, and what to play as tiles of art at the right, `hub_tile`: New
match, Play with someone, Resume game, each in the frame of a tile of art,
`ui::art_frame`: cut corners, a ridge of metal and a gem past each corner shaded as seen
from above, a shade over the picture's edge; the fan floats, each card on its own beat,
`fan_float`; on a phone the logo and name, the two tiles, Resume
as the accent, the five pages as a grid of raised buttons, the credits. Games, beside Quit (a chip
on a phone), leads back to the choice of a game where the program has several.

**Play**, the match's settings (`front/setup.rs`: who you play as tabs, Bot, LAN, Online, Bot v
Bot; your deck and the bot's as two deck boxes with "vs" between, each opening the deck picker
as a sub screen, `draw_deck_picker`, which leads to New deck, Import list and Packs when
there is no deck; the settings in a panel at the right, under the decks on a
phone: level, the custom bot's four rows when "Custom" is the level (`session::Recipe`), Best of
1 or 3, the LAN or Online panel, the start button; a new setting is a row of `play_options`).

**The grids** (Decks, Collection, the builder, the deck pickers) have one strip of tools under
the title on a wide window (`front/tools.rs`: search, domains, chips, the size slider and the
count; it wraps when narrow) and zoom sliders (`settings.cfg`: `card_zoom`, `deck_zoom`).

**The board**: rails of 250 with player plates and the log left, the turn and chain panels
and the actions right; a fanned hand that lifts on hover. The card sheet (right click) and
the game's end are `ui::sheet`s.

**Deck page**: the main deck list has Units, Spells and Gear headers with their
copies. The right side shows the Energy curve, the average Energy cost, the make-up (one bar
split by type), the runes by domain, and the battlefields as art tiles (hover zooms them);
the buttons follow under them.

**Settings** (`settings.rs`, a front page reached from the hub or the in-game Menu; its rows are
drawn by the kit, `Ui::settings`): bot speed, animations, card style, react popup, stop to
react, your move alert, sound, tips, tap to target, full screen (desktop, F11), drawing,
missing pictures fetched online, the online server. Kept
in `settings.cfg` beside the player's decks (`key = value` lines; local storage on the web).

**About** (`front/about.rs`, a front page reached from the hub: a row of its rail, a chip at
the top of a phone's): what the program is built from, as the shell gives it
(`arbiter_x_table::about`: the build with this game's commit, the system, how it draws, every
library's version), then the cards, every pack read with its version and the art packs.
Copy puts it all on the clipboard, for a report; under the facts, the Discord and the
source.

**Report a bug** (`front/report.rs`, `app/report.rs`, over `arbiter_x_kit_card::report` and
`arbiter_x_play::report`; the hub's rail, a chip on a phone's,
and the pause menu): what happened in the player's words, and one game chosen from a list.
From the pause menu it is the game on the table (a replay whole, with its step), and Back
returns to it; from the hub none is chosen, and the game left, the saves and the finished
games are there to pick. One line says what else goes: the player's name, the version, the
device, the settings, the end of the log. The shell writes it as files (`arbiter_x_table::report`:
`message.txt`, `info.txt`, and `game.axgame`, an exported game that Import reads), and it
goes to the server of online games (`relay/server/README.md`, "Bug reports"), which only
keeps it. The player's id is a secret, so a tag made from it is sent
(`arbiter_x_relay_client::player_tag`). Not sent, the words stay on the page, which says why.

**The Packs tab** (`front/settings.rs` `draw_packs`, over `arbiter_x_table::packs`): one list of
every pack of Riftbound (another game's are on the screen that chooses a game), card packs, then deck packs, then art packs, each a row with its icon (`paint::pack_icon`:
cards, a list, a picture), name and version, kind, game and size, where it comes from
("Comes with AxTable" or "Installed", with its path), Show (the file in the system's file
manager), On and Off, and Remove for an installed pack only. Install (desktop) opens the
system's file dialog (`arbiter_x_table::packs::picked`); a file dropped on the window is installed too (during a
game the table stays, and its status line says what became of the file). An
install checks the file reads as a pack of its game, then copies it into `packs/riftbound/` in the player's
folder (`arbiter_x_pack::installed`: its limits);
installed packs are read after those that come with the program and replace one of the same
name (`PackShelf::extend`), and one that does not read, or waits for its cards, is left out. The
game needs its card pack only (`Entry::needs`): deck lists may be in it (`decks/`, as in a deck
pack), in deck packs or nowhere, and it opens all the same. Packs beside the program or inside an app are never removed. Every
card pack can be turned off: the pool is then empty (`deckbuild::assemble`), no deck is
valid and no game starts. "?" opens a help popup (`Hit::Help`, `front::Help`; any click or Esc
closes it).

**Compact layout** (phones, narrow windows): a window taller than about 1.1 times its width gets
a canvas as wide as its shape (400 to 1000 units wide; the table 900 high, up to 1,200
where the window leaves the room, a page as tall as the window gives at the player's UI
size; `board::is_compact`, `Front::upright`) and the board in one column: the opponent's bar (name, score, runes, hand, deck, trash, then the legend
and champion small at its right end), their hand as small backs, their base, the battlefields
side by side, your base, the action
bar (`Layout.bar`: the prompt in the middle of its room, icons on its right for what is
minimized, the question, the chain and the reaction, and a row of buttons: Cancel on the left,
the main answer in the middle, End, held, or Pass on the right; End is the word and a turn's
circle; held, the button fills), your hand, then your bar beside Log, Tips and Menu. On a phone
each base and each side of a battlefield is as tall as what it holds needs: an empty side is a
thin strip, and the room left goes to the rows with cards (rows want 124 for a base, 134 for a
side, and share what is left evenly). In any layout a row with more cards than its width holds
closes its gap, then draws smaller cards, on two rows where there is height, before a card
covers another (`cardkit::hand::fit_row`). The log opens over the board (Log), as the tips list does.
The front pages follow: the hub title shrinks to fit, the Play page puts the two decks side by
side above a panel with the settings and Play, the Settings rows put their choices under their
help (no key table), the card sheet puts the card above its facts, the deck builder has its own
page (`front/builder.rs` `draw_builder_compact`). Tests: `phone_games_play_by_clicks` (four
games by clicks at 390x844), `mobile_survey` (ignored; PNG in `target/gui-shots/mobile`).

**Size classes** (`Front::classes`, the kit's `SizeClass`): a page asks its class, not a
width of its own. A phone's width (under 600 units, `Front::phone`) has no room in a row: the
collection shows two cards a row, a History row's buttons are signs. An upright tablet or a
small window (600 to 1000 units) is one column still (`Front::upright`), with three cards a
row or more, words on the buttons and larger decks on the Play page. From 1000 units, the
wide layout.

**A short window** (a phone on its side, a short wide window). A page gets a shorter canvas,
down to 560 units, not a smaller picture: the lists and the grids show fewer rows, the
Settings rows and the keys scroll with Reset under them, a deck's page drops the
battlefields' pictures (the list has them) and keeps its buttons, the Play page's panel
starts beside the tabs. The wide table is laid out shorter, down to 780 units
(`board::SHORTEST`), in a window wider than the widest table: the battlefields and the hand
give up their spare room, and the table is shown larger. Tests:
`a_short_window_keeps_every_page_whole`, `a_tablet_gets_more_columns_than_a_phone`.

**A phone on its side** (a window lower than 520 density-independent pixels:
`board::CANVAS`, `Layout.low`). The wide table, as on a desktop, packed on a canvas 600
units tall, so everything on it is about a third larger than the wide table would be: the
opponent's hand is only the number on their plate, each player's piles are a phone's
column at the end of their base (deck, trash, runes), your hand stands straight and shows
its upper part, the right rail's panels are closer (the turn's panel has no phase name, the
chain keeps two rows), and the stage card takes the log's room while it shows. The card
sheet is the wide one. Test: `screenshots` (`test-board-low-*.png`); `low_survey`
(ignored; PNG in `target/gui-shots/low`). The goal is the density of a phone card game
(what is left: `TODO.md`).

## 2. The table

### 2.1 Acting

**Drag and drop.** Hold a card from your hand and drag it: every place or target it can go
has a dashed gold border, solid with a faint fill under the pointer
(`cardkit::hold::Hold::draw_drops`). A battlefield that refuses a held unit has a red border
and says why ("No units here"). Over a place that takes the card, a short label beside the
pointer says what the drop does: "Play → Far Gate", "→ Corvin", "Hide → …", "Move → …", or
"2 ways" when the drop has several answers, which then open as a small menu
(`App::start_drag` in `app/input.rs`). A unit or gear shows a ghost card in the slot it will
take. A targeted spell waits above the hand once it leaves it, and an arrow goes from it to
the pointer: one ribbon that widens to its head, with a dark rim (`cardkit::fx::arrow`). The
target under the pointer is locked by four gold corners around it (`fx::lock`), so its face
and what the drop would do stay readable; where the waiting card stands on its target, the
card is drawn faint. Releasing elsewhere sends the card back; right click or Esc drops it. A ready
unit on the board drags the same way to the places a Standard Move can reach: the drop plans
the move (a ghost stands there) and nothing is sent until "Confirm move". An ability is used
by dragging its card onto its target; a legend or a gear whose abilities all choose nothing
there is dropped anywhere on the board. A unit or an Equipment let go beside its place fires
nothing: such an ability of theirs is in their menu (decision 33).
What a card's cost acts on is never chosen by the drop ("kill a friendly unit", "you may
exhaust a friendly unit"): the card is dropped to be played, and the cost is asked next by its
name on a line of its own, under a tag ("COST Kill a friendly unit.", "OPTIONAL COST Exhaust a
friendly unit."), declined by its verb
("Don't exhaust", never "Skip"), even when only one object could pay it.
A click on a card never plays it (`board::by_drag`): it answers a question, opens the menu of
its abilities (decision 33), or picks the card up when "Tap to target" is on (decision 23).

**What a drop would do.** Over a target with one answer (a held card's, or a question's under
the pointer), the cards on the board it changes say how, on chips hung from their bottom edge:
the damage, the Might after ("3 → 2"), "Stunned", "Exhausted", and where a card goes ("Dies"
with a red wash and a cross, "To hand", "To deck", "Banished", "Leaves"). The answer is tried
on two imagined games, with the hidden cards dealt differently, and only what both agree on is
shown: nothing hidden or random leaks (`app/aim.rs`). Not on a touch screen, where nothing
hovers.

**More drags.** A mulligan card dragged onto the table is set aside ("Recycle"), and dragged
again kept ("Keep"). A gear that attaches, dropped on a unit, is played and then attached to
it once its ability is offered ("Play, equip → Name"; `app/equip.rs`); one with two Equip
costs then asks which, in a menu beside it. A planned move that
cannot stand with the others planned is refused at the drop, with the reason.

**No action list by default.** Choices a board element offers are only on the board. The rest
(Accelerate yes or no, modes, named tags, dig picks) open a **choice panel** over
the board with the prompt as its title. End turn, Pass, Skip and Cancel are large buttons
on the right (a phone: its action row); moves planned by dragging add "Confirm move" and
"Undo moves" (`board/build/bars.rs`). **Tips** (button or T) brings back the full action
list ("Every choice").

Keys (`riftbound/client.rs`): Space or Return ends the turn or passes (or sends the picks
held), U undoes one decision and R plays it again, T shows the tips, A changes the card
style, M opens the menu, N starts a new game once one is over, the left and right arrows
jump a turn in a replay, F stops at every window for this game (full control). Esc closes what is open (the card sheet, a pile, a popup, a held
card), else cancels a play or a move, else opens the pause panel (`App::escape`).

### 2.2 Questions

**Questions and states**: when the game waits on the player for anything besides
a normal action, a reaction window, the mulligan or a planned move (`app::question_of`: a
target, a destination, a discard, "use this ability?", a mode, Predict, a dig, triggers to
order, damage to assign), the table dims (`riftbound::theme::QUESTION_DIM`) and its answers
are drawn again above the dim. The card the question comes from gets an ivory ring.

**Which target is which.** A target's question is what that target gets, not the whole card:
"Deal 4 to a unit". A card with several targets gets a numbered line each, the targets
chosen with their names and an arrow before the one asked now ("1 · Stun a unit: Mira", "→ 2 ·
Deal 3 to a unit"); the same instruction for every target is said once ("Deal 6 to a unit ·
2/2", then "1: Bram") (`Session::target_text`); under a total Might it counts what is chosen
("… with total Might 8 or less · 3/8 Might"). An instruction is said with those after it
about the same target ("Banish a friendly unit, then its owner: play it"), and a modal card
shows the mode chosen alone. The button that ends an "up to N" says Skip, then Done once one
is picked.

**A question names who asks and what the answer does.** "Move it" is a unit moving only: a
token is "Play a Recruit token, 2/3", a battlefield is chosen (`open_place` in the engine). A
card to take, to discard or to look at names the card that asks (`Session::asker`), what may
be taken and what becomes of the rest. "You may" says its price and what it does, and its
button the price ("Exhaust this"). None says what is best. A keyword in it is its tag, and "3 Might" is
the number and the Might icon when an art pack has it, as in the react popup and the damage
popup (`Painter::card_rules`). The window is 600 units wide at most (`board::ASK_WIDEST`). Targets already chosen keep a white ring
and a chip, "Target" or "Target 1", "Target 2" in the order chosen; a planned mover says
"Moves" (`App::draw_chosen`).

**The question window**: a question, its answers and its buttons stand in one window
(`board::Ask`, `Board.ask`): on top the kind of ask, the source card's art, its name and the
question (with the source's rules text), under it the answers the board has no element for (up
to 8 rows, 4 on a phone, 2 when the answers are cards, then scrolled: `App.list`, a `kit::scroll::Scroll` as every list of the
client, by the wheel, a drag that is thrown, or its bar, with edges that fade; the "Every
choice" list of the tips is the same one), at the bottom the question's own buttons (Cancel,
Confirm, the mulligan's confirm). The app measures the header
(`App::ask_header_height`) and passes it in `Options`. The window stands where it covers the
fewest answers, then the fewest targets already chosen and cards the question is about: on a
wide table on top, at the bottom or over the battlefields, centered or against a side, and
narrower or with fewer rows when it must (`ask_widths`); on a phone in the middle of the board,
at the top, above the action bar, or over the hand. More than 8 names have a search
field above it ("Name a spell": `app/search.rs`). Cards of their hand shown to be chosen from
are drawn large over the table, once: the strip of revealed cards waits. Clicks inside it reach only its own elements.
Each answer row carries a gold bar and a chevron, full under the pointer (`ui::answer_mark`;
the menu of a drop with several answers too). Hide
(top right, an eye crossed out) folds it into a "Show question" pill (a phone: an eye icon in
the action bar) and puts the buttons back in their usual places, with the question in the
prompt; the next question opens it again (`App.ask_hidden`, `Action::ToggleAsk`; the button is a
crossed-out eye, `ui::eye_icon`). Choices with no board element and no question (a card played
from the trash) get a slim "Also possible" window instead of a panel. The answer rings pulse
once when a question opens (`app::QUESTION_PULSE`). A keyword's tag, wherever one is drawn (rules text, the states), is the
printed cards' leaning box (`paint::tag_shape`), with the same room around every word
(`paint::tag_box`). A card's states hang under it as
keyword tags (`paint::status_pills`): Stunned (ivory), Empowered, Buffed, Might changed
this turn (green up, red down), keywords given this turn and the name chosen for it, over the
card's ring. Only what was added to a card shows there: its
printed keywords are on its face and in its sheet, with no mark of their own (tried and
removed 2026-12-27: too small to read, and in the way). Damage stays on the face. Each
battlefield side shows its units' total Might in a column at its left (`board::might_column`;
ivory for the side with more). A Might changed from the printed one is the clean card's ivory
disc in every style (the Art style too). A zoomed card on the table is drawn as printed, so all
of it reads, with its live Might and states in a column beside it (`paint::live_aside`). Every
question kind and some states are shot by `AX_SHOTS=1 cargo test --release waiting_shots -- --ignored`
(`target/gui-shots/waiting-*.png`).

**Kinds of ask**: each kind of question has a vector icon (`cardkit::marks::AskIcon`: crossed
swords for a showdown's Focus, a bolt for an ability, a play mark, a target, a place, discard,
take, choice, pay, damage; `marks::ask_icon`, and `marks::ask_badge` on a dark disc with an
ivory edge). The icon is on the question window and on the react popup as an emblem centered on
its top edge, half in and half out (the panel grows 14 upward to seat it). The react popup opens in the
middle of the table, whatever is under it, and a drag moves it (`App::react_rects`). It draws
any battlefield flat, as a landscape card (a showdown's or a triggered ability's). A battlefield
face shows only the printed picture (`paint::BATTLEFIELD_PICTURE`, between the printed text
along the top and the name along the bottom) above a solid strip with its name and text, so no
text shows twice. End turn sits alone at the very bottom of the right strip
(`board::Layout.end_turn`), filled red (`ui::Style::Stop`), and is never the accent: the other
buttons stack above it.

**Candidates and picks**: a card or place that answers the question glows gold
and carries no chip (the question says what it is for). One picked and held (a mulligan card,
a pick of several) gets a white ring and an ivory chip with a check and what happens to it
(`cardkit::marks::picked_chip`: "Recycle" for the mulligan, the rules' word; "Picked", or
"Picked 1" and on when several cards are picked in order). The marks, their numbers and Cancel
are those of the action asked about only (`Session::marks`): what was picked for the card just
played is not marked while its trigger asks. A place picked wears its chip on its own title,
clear of the cards (`mark_place`). One picked that may be picked again keeps the gold ring, a
place too. A card picked for something else than a target says it ("Shown off", "Cost":
`board::subject::roles`). A
pile or bar that only opens something to look at (`Action::only_shows`) glows under the
pointer, never gold.

**What a question is about** (`board/subject.rs`): a unit it speaks of ("ready it"), a place
("here"), the other units dying or already kept is lit over the dim with an ivory ring, and a
word where the ring is not enough ("Dying", "Kept").
Where a card moves its units, an ivory arrow goes from each to its place. A Predict of several shows
all its cards at once, the one asked about ringed and those kept named.

### 2.3 Piles, motion and whose turn

**Piles and motion**: each base ends on the right with its player's piles (deck, trash with its
top card, runes; a tap opens the trash), cards changing zones fly between the piles and the
hands (`app/fx.rs`), and points are diamonds (`cardkit::marks::points_track`). The runes, the
pool, the deck and the trash show only there; the opponent's hand is tiny backs on their bar or
plate (`paint::hand_backs`). This is a phone's layout: a wide window lays a player's cards out as
on a table (decision 27).

**Whose turn, the log, short drop labels**: the player whose turn it is has their
plate (a phone's bar) and base washed in faint ivory with a brighter hairline
(`riftbound::theme::TURN_WASH`, `TURN_EDGE`; none during the mulligans). On a phone a tap on either
player's bar opens the log over the table (`Action::ToggleLog`) and a tap anywhere else closes
it; the trash opens from the piles. A dragged card shows a label only over a place that takes
it (2.1). When a turn starts, that player's plate frame lights in ivory for a moment
(`turn_light`). The plates, the turn panel and the piles cast a shadow; a trash shows its
depth. An undo leaves a line in the log, "Taken back to here", with the undo arrow. A pass
made for you when you could have reacted says so: "Passed for you · Undo takes it back".

**Table and pause**: each battlefield mat shows its art faintly behind the units
(`paint::mat_art`: the printed card's picture band only, `paint::BATTLEFIELD_PICTURE`, 23% to
57% of its height, lightly blurred at 58% opacity (`riftbound::theme::MAT_ART`), darker toward
the edges, the header band kept dark; drawn once per size through `Painter::cached`). Answer places in question mode keep their own single dashed outline. The
turn panel shows the phases as one row of six ticks with the current phase named under its
tick, which frees room for Undo and Redo buttons under it, each with a curved arrow
(`board::Layout.undo`, `Key::Undo` / `Key::Redo`, `ui::history_arrow`; U and R on the
keyboard). Undo keeps what it took back (`Session.redo`); Redo plays it again one decision at a
time, and any other choice drops it. A clock at the row's end (`Key::History`) opens the
timeline. The mulligan asks through the question window too, with its confirm at the
window's bottom. Status lines fade out after
3.2 s (`STATUS_TIME`). The question window shows
the source card (a battlefield's too, from the game's objects when the view has no card for
it) with its rules text under the question, except while a card is being played. A Power
payment's answers show the runes recycled, one rune icon each, grouped and named by domain
("Recycle 2: ◆ ◆ Fury"; `rune_label`). Esc with nothing to cancel, or the Menu button, opens a
pause panel over the table (`app/pause.rs`: Resume, History…, Save game, Settings, Report a bug,
Concede, Main menu, Quit on the desktop; a phone adds Game log and Tips, a replay has Leave
replay); the bot waits while it is open (`App.pause`), and Esc closes it again.

**Hand zoom**: on a wide table a hovered hand card lifts at once and, after
0.6 s (`HAND_ZOOM`), opens at full size above the hand, as a board card zooms. The art credit
sits under the zoomed card (above it near the screen's bottom).

### 2.4 A game's start and end

**Who goes first**: a new game first rolls a blue die (you) and a red die (the
opponent); ties roll again (`client/play/src/kickoff.rs`). The higher die chooses: you pick "I go first"
or "Opponent goes first"; the bot picks by its preference (it starts; a Novice
leaves it to chance) and the game starts after a short countdown or on Start. The game is
then made with `TestOverrides.first_player`, so the saved game replays the same. The client
rolls only when the host sets `App.dice_roll` (desktop play and the browser; not `--shot` nor
tests). The mulligan question opens with who goes first.

**End of game** (`app/finish.rs`): Victory or Defeat over the board, the score, the decks and the
turns, a line of what stood out and Statistics, which opens the game's page; Play again,
Change decks, Main menu; a click outside hides it.

**A game in numbers** (`client/play/src/stats.rs`; `front/game.rs`, from the end panel and from History): the
finished game is played again from its record and counted, an answer at a time (about 5 ms).
The page shows who was ahead as each turn ended (`RiftEvaluator`, less what a turn itself
gives its player, so the curve moves with the game), the turns that moved it most in a ring,
the two sides beside each other and the cards that did most. A turn is pressed to watch the
game from it; leaving the replay comes back to the page. A game of other rules that no longer
plays again says so.

**Key moments** (`client/play/src/review.rs`, after a game only, on "Review this game"): each decision of your
turns is searched again as you saw it (hidden cards are guessed, never read). Told: a win that
was there (found on three guesses, then played through on the real game), the bot's play where
yours lost 0.9 point or more (three at most, never called a mistake), and a turn that left 3
Energy or a card to play. It takes a few seconds on up to six threads, one decision a frame in
a browser, and stops when the page is left.

**Statistics** (`front/stats.rs`, a page of the hub): every game together, as an overview, by
legend (one pressed shows its pairings), by deck and by card; against players or bots, a
bot's level, the last 30 days. Under five games a score is a count ("2 of 4"), not a share.
Each game's summary is a line of `statistics.jsonl` beside the player's decks, so it outlives
the history's newest 100; the newest 5,000 are kept (500 in the browser), on the device only,
never sent. Not counted: imported games, Bot v Bot, and the bot of the tests.

**History and replays**: every finished game with a card pack is kept
(`client/play/src/history.rs`: `GameRecord`, on the shared `arbiter_x_play::store`, with the decks, seed, bot, every journal entry and a summary;
JSON in `games/` beside the player's decks, local storage on the web; the newest 100 on the
desktop, 25 in the browser, and as many imported ones, counted apart). The hub's History page lists them, newest first, with Statistics,
Watch, Export and Remove, which asks first and removes that game's file alone (a phone's row
opens the game's page). A replay is a `Session` with `replay` set: nobody decides, and a game in progress
waits aside (`App.stashed`) until Leave. Its engine keeps an undo point for every step
(`replay_policy`), so going back is a jump, not a rebuild; forward applies the steps. The
timeline on top of the table (`app/replay.rs`, drawn by `arbiter_x_kit_card::timeline`) marks every turn (numbered), score (diamond:
ivory yours, red theirs), fight (crossed swords), death (red dot) and the end; hovering a
mark names it, a click or a drag on the track travels (dragging scrubs, without the slide
animations), Play steps on at 1×, 2×, 4×, 8× or 16×, Space plays or pauses and the arrows jump
a turn. The view is yours (the opponent's hand stays hidden).

**Saves**: "Save game" in the pause menu writes the running game as a record of
its own in `saves/` (`history::save_as`, never pruned); the History page lists the saves
above the finished games, with Resume and Remove (`app/save.rs`: `save_game`, `load_save`,
`delete_save`). Resume saves the game on the table first. A record carries the match it is
part of (`GameRecord.series`, `arbiter_x_play::series`), so a best of three goes on from a
save, and from the running game's file after the app closed between two games.

**Unfinished games**: a game left for another one is never lost. Starting a
game, taking up a save or a game online while one is on the table (or waits in the running
game's file) writes it to `saves/` first (`App::keep_unfinished`, called by `enter` and
`show_kickoff`), and a toast says so. A game against a person is kept too, listed as
"Unfinished"; taken up later with no seat to come back to, a bot plays the other seat
(`GameRecord::against_person`). A person can take that seat instead: "Invite" on the save
opens a room on it (`App::invite_to_save`), the Play page shows the code and says that who
joins plays that seat's deck and sees its hand, and the guest plays the game again from the
host's choices before anything new is played (`Message::Welcome.seat`, then `Sync` and
`History`; `Session::host_saved`, `Session::take_seat`).

### 2.5 The card sheet and keywords

**Card sheet** (`inspect.rs`): a right click on any card (hand, board, a battlefield, legends,
the log, the collection, a deck's list; not the builder, where it takes a card out) shows it
over the whole screen: the printed image when the art pack has it, else the clean card, beside
the type line, costs, Might, domains, the rules text with its icons, keywords, what an Equipment
gives, the card's state on the table in a game (controller, Might now and printed, damage,
ready or exhausted, Stunned, Empowered, buffed, keywords this turn, what it is attached to and
its Equipment), how much of it the engine plays, its printing and artist. A click, a right
click or Esc closes it; the game goes on behind it. On a touch screen, a touch held still for
half a second opens it, on every build (`App::long_press`, timed by the app with the kit's
values, the same for every screen: `kit::input::LONG_PRESS`, 450 ms, within `LONG_REACH`,
12 units). A phone's sheet fills the screen and closes by its round button, the kit's
(`Ui::close`), as an open pile does.

**Keywords** (`client/play/src/keywords.rs`): in rules text every `[Keyword]` is a colored tag, as on the
printed card: teal for timing (Action, Reaction), green for conditions (Empowered, Mighty,
Level N, Legion, Show Off), purple for trigger labels (Deathknell, Vision, Hunt, Disarm,
Temporary), slate for the rest; the arrow written after a label (`[>]`) is the tag's point and
`[>>]` is dropped. The card sheet lists each keyword of the card (its text, its engine keywords,
what its Equipment gives, keywords given this turn) with a one-line explanation summarizing the
rules (`games/riftbound/data/rules/index.yaml`); engine keys read as names ("assault:2" is "Assault
2"). The engine keeps "can't"s as prohibitions (rules: prohibition); those
that bind only their own card and always hold read as the keywords they were
(`keywords::prohibition_name`: Untargetable, Can't be countered, Deals no combat damage), on
the card, from its Equipment and given this turn (`CardView.turn_prohibitions`, also as a
status pill); conditional or "here" ones stay in the text. Cost changes have no badge. A
test checks every bracket word of the card pack, every named engine key and every such
prohibition has an explanation.

### 2.6 Names and chat

The game says "Opponent" for the other player (no bot
names: "Opponent is thinking…"). In a game with another player (on the local network or
online) it says the other player's nickname instead,
everywhere: the plate, the log, the dice, the react popup, the end panel, the history
(`session::opponent()`, per thread like the seat; `Session.opponent_name`). The nickname is
typed on the Play page's LAN panel ("Your name", saved in the settings as `nickname`, up to 20
characters) and sent in `Hello` / `Welcome`. Such a game has a chat: a speech-bubble icon at the
table's top right opens a small panel (`app/chat.rs`) with the lines so far and a field; Enter
or Send sends (`Message::Chat`, up to 200 characters), Esc or the icon closes, and lines that
come while it is closed show as a count on the icon. While it is open the keyboard types into
it (Space does not pass). The field is the kit's (`Ui::field` on `App.panels`, its length
the rule `Rule::up_to`): a click places the caret, a drag selects, with copy, paste and undo
as in every field of the menus.

## 3. UX decisions

Most come from playing on a phone and over the local network. A date is the day of the
decision. The numbers are stable: code and other documents cite
them ("decision 27").

1. **Two ways to act, no more.** A card action is a drag onto the table (an ability of a
   card of the board also from its menu, decision 33); everything else is a
   tap in the action bar (a phone, between your base and your hand) or the right strip (a
   desktop). When the bar needs more room it opens a dialog or popup (the question, the chain,
   a reaction), never a new screen.
2. **Timed popups wait, and never make you wait for nothing.** Every Pass that answers a
   chain or a Focus is timed: the reaction popup (Wait and Pass (n)) comes for the
   opponent's chain item and for your own (2026-12-16: "Add to it?"), and passes by itself
   when the time runs out. Wait, or touching the table, stops the countdown and drops the
   popup into the action bar (`BarIcon::React`; a tap brings it back), and its panel flies to
   its icon so the eye sees where it went (2026-12-18). A click on the popup itself stops the
   countdown and leaves it open; dragged, it moves, and stays there until this offer is
   answered (2026-12-30). Once it waits, its Wait button reads Minimize. A gold ring
   spreads from its emblem while it waits, or from its icon once minimized
   (`marks::calling_ring`; a still ring with animations off). The phone's chain
   dialog keeps its minimize button.
3. **A phone's chain is a dialog**, minimizable to the bar like the popups.
4. **Little text; icons and arrows first.** Questions are short, never the rules text, never
   "Card:" before them (the card's name is the window's title). Prompts, toasts and labels
   are a few words ("Drag to play or use it", "Hold to end turn"). A dragged card shows a
   label only over a place that takes it, without its own name ("Play → Far Gate",
   "→ Corvin", "2 ways"). Arrows (→) instead of "to", "send it to", "on". Two exceptions
   asked on 2026-12-18: a place that refuses the held card by a rule says why in a few words
   ("No units here") and has a red border during the drag; the reaction popup says what the
   chain's top item does (up to three lines). A showdown's popup shows crossed swords and
   each side's Might, never the battlefield's card, which read as that card's effect. A
   pill in the popup's corner says whose item it is: ivory "YOURS", or the opponent's name
   outlined.
5. **The turn, quietly.** Your turn is a faint gray "Your turn" (as "Opponent is thinking"),
   not an instruction. Whose turn it is shows on the table: that player's plate (a phone's
   bar) and base get a faint ivory wash and a brighter hairline; nothing during the mulligans.
6. **End turn** is a snug button, its O a turning circle, held to end: it fills as it is
   held (the old fill, kept by request). Alone in a phone's action row it sits at the bar's
   right end.
7. **Gold means "you can act here"** and nothing else. Candidates of a question glow gold
   without a chip (the question says what they are for). Something picked and held gets a
   white ring and an ivory chip with a check and what happens to it ("✓ RECYCLE"). The
   mulligan says Recycle, the rules' word. A tap that only opens something to look at (a
   trash, the log) glows ivory under the pointer, never gold. What is only shown (the chain's
   top item, a revealed card taken, the battlefield chosen) is ringed in ivory; lethal damage
   is red.
8. **Cards.** The domain color is on the name band (white lettering with a dark rim, centered on
   the band; two domains blend left to right), never on the edge: every card's edge is one faint
   ivory line, so no colored border fights a printed card's frame. A card without art shows its
   letter in a shape by type, read from afar even small: unit a rectangle, spell an arch, gear a
   hexagon.
9. **One place per player for their resources.** Each base ends with that player's piles: deck,
   trash with its top card, runes with the pool. Points are diamonds. The opponent's hand is
   tiny backs: along the table's top edge on a desktop (not again in their plate, 2026-12-16),
   at the full height of their bar on a phone (they shrink only when too many). No count of
   your own hand (you see it).
10. **Motion tells what happened.** Draws, discards, burns, kills, recycles, returns and the
    mulligan fly a card between the piles and the hands, for both players; the destination
    holds the card back until it lands, so nothing shows twice. A showdown and its fight stamp
    one after the other, and "End" when it ends, so its deaths read as its outcome
    (2026-12-18). A point gained rings the player's plate with "+1 CONQUER", "+1 HOLD" or
    "+1 BURN OUT" (a conquest's diamond flies there from its battlefield first). Undo and a
    resumed game replay no effects.
11. **What you hold is on top.** The card you hold, its arrow and a zoomed card are drawn over
    everything of the table (the chain's box and the react popup too); only a panel that
    takes the whole table (the pause, a pile, a payment) covers them.
    **Every small card opens.** Any card drawn anywhere (board, chain rows, the card beside the
    prompt, the log, piles) zooms under the pointer and opens whole on a right click or a long
    press. Revealed cards too: a click in their popup, its crossed eye or any action puts it
    away, and it goes by itself after a while. The eye of the action bar brings it back until
    the next turn. A click in it reaches nothing under it.
12. **The log on a phone** opens with a tap on either player's bar, over everything on the
    table; a tap anywhere else closes it. The trash opens from the piles.
13. **Nothing is lost.** The running game is saved after every change (atomic writes on a
    writer thread) and offered as "Resume game" at the next launch; Settings opened from a game
    return to it; a desktop has "Open folder" for the player's files (decks, settings, history,
    the running game, installed packs), kept in the system's folder for the user's app data.
    Each kept or running game also notes the engine, the card pack (id and version) and its
    state hash (2026-12-17): resumed or watched with another engine or pack, a toast says so
    ("Saved with cards 0.160.0: it may differ"); a resume that does not reach the kept hash,
    or a replay whose end differs, says that too. Decks an older build kept in `decks/`
    beside the packs, the program or its macOS app are copied to the player's folder once,
    when it has no deck yet (the old folder stays; a toast says so; 2026-12-17).
14. **Decks as text.** Import and export use the common list format ("Legend:", "Champion:",
    "MainDeck:", "Battlefields:", "Runes:", "Sideboard:"; a sideboard is kept since
    2026-12-22, decision 31). Import opens a dialog with a
    text editor (Paste, Ctrl/Cmd+V); export copies to the clipboard. A phone's deck page shows
    the legend, its buttons and the whole list, each card opening on a tap.
15. **The hub** shows the logo without its background, "AxTable" and the subtitle "Riftbound
    Mod", no "Pick your deck" line, and faint centered credits.
16. **Undo is one step; the timeline has its own button** (2026-12-18). Undo takes back
    one decision, yours or the bot's, and Redo plays one again (U and R). After a step
    nothing automatic happens for one second (`session::STEP_HOLD`: the bot, your automatic
    pass), so the button can be pressed again to go further; a choice of yours ends the
    wait. The clock next to Redo (a phone: "History…" in the menu) opens the timeline
    (2026-12-16): the decisions undo can reach, newest
    first, both players', under a "Now" line that names the turn and phase (2026-12-18). Your
    own passes are listed with what they let resolve ("Pass: let Boon resolve", "Pass Focus ·
    BF1"), so you can go back to react; the opponent's passes are left out. A decision of
    yours goes back to before it, those taken back stay above "Now", dimmed, and play again
    when picked. On the local
    network a decision of yours asks the other player ("Bo asks to undo", what it takes back,
    Allow or Refuse); both games go back together, checked by their state hash. A choice made
    instead of answering refuses.
17. **You see what was decided for you.** A person (`GameSetup.ask_single`, never a bot) is
    asked even a target, player or forced dig take with one answer, so a lone target shows and
    a play can still be canceled (a single place to play a unit is still just taken). Cards
    looked at with nothing to take show a moment ("You look at: nothing to take").
18. **Cards off the table are cards.** Answers that are cards in a trash or a deck show as
    their faces in the question window (two rows, scrolled), zoomed under the pointer and
    opened on a long press, never as a list of names.
19. **Splits are planned, then sent.** Combat damage between several units is split in a
    popup over the hand: a picture, − and + per unit, All, "lethal" once it dies, the rules'
    reason at once when a split cannot be dealt (Tank first, lethal before more), Confirm.
    A spell's damage split among units is planned in the same popup. Points given by a click
    on a unit count there: the rows start from them, and "Lethal" adds only what is missing.
20. **One popup look.** A question nothing on the table answers (the hand may: the mulligan)
    is the reaction popup's look: in the middle of the table, its emblem on the top edge, no
    amber edge. A question with candidates on the table stays a window where it covers the
    fewest of them.
21. **Plays from elsewhere wait in the bar.** Cards you may play from outside your hand (a
    trash, banished, a permit) are an action bar icon with their count; a tap shows them as
    cards ("Play from outside your hand"). On a desktop the rail's chain panel ends above the
    bar icons.
22. **Might says where it comes from.** A unit's large view lists each part of its Might:
    printed, each aura source by name (a battlefield marked so), Equipment, Empowered, buff,
    this turn, in combat.

23. **Tap to target is an option, drag stays the default** (2026-12-17). For players who
    can't drag, Settings has "Tap to target" (off by default, `tap_to_target` in
    `settings.cfg`): a tap on a card whose actions are dragged picks it up, lifted in its
    place with the same drops lit as a drag (`Drag.tapped`); a tap on a drop does exactly what
    dropping it there does (the same `drop`, so the same choices, popup or planned move); a
    tap anywhere else, Esc or Back puts it back. The test `tap_to_target_matches_drag_and_drop`
    checks every drop of several states against a twin app that drags. A card with abilities
    opens its menu instead (decision 33), whose last row, "Move", picks a unit up.
24. **A warning sign on cards the engine does not fully play** (2026-12-18). Every card face
    (`paint::card_face`: the hand, the table, piles, the Collection, the deck builder, the card
    sheet) carries a small triangle with "!" in its top right corner when its card pack status
    is not "implemented": orange (`theme::warning()`) when part of its text does nothing, red
    (`riftbound::theme::WARNING_MISSING`) when only its stats are played; on a unit it sits below the
    Might. Deck list rows show it before the copies, and a deck box shows it with the number
    of such cards. The card sheet says which in words ("In this engine"). Not the gold
    accent, which stays for "you can act here". The statuses come from the card packs
    (`Painter::set_unplayed`, refreshed when packs are read again).

25. **The bot has a level** (2026-12-20). The Play page's "Level" row
    picks Novice, Casual, Skilled (the default), Expert or Custom; the pick is kept
    (`settings.cfg`, `level`); the level is a quiet chip after the opponent's name on its
    plate, and on a phone's bar.
    No hint and no "why" (removed 2026-12-27): the table does not say
    what a bot would answer in your place, nor what the bot expects of its turn.
    The bot thinks on its own thread inside the delay the table waits anyway
    (`client/play/src/thinker.rs`), so the table never freezes. A browser's page has one thread: there the
    question goes to the page's worker (`table/web/page/bot.js`, `thinker::post`) as the
    game's `Script` (`arbiter_x_play::thinker`: its setup and every input so far), and the bot thinks on the
    page, with a smaller budget, only until the worker is there or when it cannot answer.
26. **No coach** (removed 2026-12-22, asked): the lessons shown at the table during a
    first game (2026-12-21) are gone, with their setting and `--coach`. Nothing teaches a
    first game, and nothing will (2026-12-23).
27. **A wide window lays a player's cards out as on a table** (2026-12-21; this replaces
    decision 9 there, a phone keeps it). At the right end of each player's rows, a side column
    of board-sized cards (`Layout::side`, `Layout::piles`, `riftbound::sizes::SIDE_W`): the
    legend then the champion at the end of the base; under them, at the end of the hand, the
    deck (a back) then the trash (its top card), each with its count on a chip. The opponent's
    is mirrored: their deck and trash run off the top of the screen beside their hand's backs. A
    tap on the deck or trash opens the trash (`board::pile_spots`). The left rail's plate
    (`riftbound::sizes::PLATE_H`, shorter: the log gains the room) holds what is not a card on
    the table: the name, the score, and the runes as on a table: the Rune Deck as a back with
    what is left on it, then each rune in play as a small card (its printed card from the art
    pack, else a card of its domain's color), ready ones bright, exhausted ones dim and lower
    (`HeroInfo::rune_cards`), under "Runes · N ready"; the pool's chip and the XP sit on that
    line. The chip says all the pool holds (`board::pool_parts`): Energy as its badge, Power
    with its domain's rune, and a word for what pays for some cards only ("spells").
28. **A match is one game or the best of three** (2026-12-21; "Best of 1", "Best of 3" in the
    "Match" row of the Play page, kept in `settings.cfg`: `best_of`; against a bot and on the
    local network, where the host's choice holds, `Welcome.best_of`). A best of one is as
    before: each player's battlefield is one of their three at random. A best of three
    (`kickoff::Series`) follows the tournament rules: before each game both players choose
    the battlefield they bring without seeing the other's (the panel shows your three, the
    ones brought to a decided game dimmed, and the other's as a black back until both have
    chosen); a battlefield brought to a game that was won or lost is not brought again; game
    1 rolls the dice, then the loser of the game before chooses who goes first; two games
    won end the match. The end panel shows the match's score and "Next game"; on the
    network each player goes on by themself (`Message::Battlefield`, kept by the session
    when it comes early). The engine takes the choice as `TestOverrides.battlefields`. Not
    done: a best of five. A match is kept across a restart of the app since 2026-12-22
    (`GameRecord.series`, section 2.4). The battlefields to choose are drawn in the player's card
    style, clean or printed (`paint::card_face`).
29. **Who plays first, then the level** (2026-12-21). The Play page asks who plays (tabs
    since 2026-12-23): Bot, LAN, Online (2026-12-22) or, in a development build only (`front::WATCHABLE`,
    2026-12-27: a build that is given away has no such tab), Bot v Bot (`Hit::Versus`, `Hit::Lan`,
    `Hit::Online`), then the level (Novice, Casual,
    Skilled, Expert, Custom; none on the network), then the match. **Bot v Bot** is a game you
    watch: a second bot of the same level takes your seat and your deck
    (`Session::watch`, `Session::thinker`), the button says "Watch", nothing is asked (no
    dice, no battlefield, no mulligan, no card: `human_turn` is never true), and the next
    game of a match is watched too. The table is seen from your seat, so your bot's hand
    shows. On a plate a bot is named by its level with a "Bot" chip (the other seat's, and
    yours when you watch), then "1st". Not done: a level for each bot, a watched game kept
    as watched across a restart (resumed, it is yours to play).
30. **A payment has its panel** (2026-12-21, `app/payment.rs`). When the engine asks how a cost
    is paid (a rune to recycle, even with one way: a recycle is never silent; or an ability that
    adds could pay some), a panel over the hand, like the damage split, shows the cost (Energy,
    Power symbols; [C] of a card of two domains is a rune split between them), what Deflect
    adds, who an ability is for ("Equip Old Blade → Nella"), your ready runes and pool, then one row per answer: "Recycle" with the
    runes' gems, what it leaves of each color ("Chaos runes 2 → 1") and **Pay** (the accent when
    it is the only way to pay; with several, none is the main answer),
    and for each ability that adds its card, what it adds and **Use**; used, it adds at once and
    the panel shows what is left. "Your runes can't pay it all" in the accent when only
    abilities are offered. Cancel, the only one on screen while the panel shows, gives the play up
    and takes back what was used to pay it (an undo to before the play; when there is nothing
    to go back to, the engine's own way out); Esc does the same. Rows that do not fit the
    window scroll between the head and Cancel, as the damage split's do. The question
    window asks nothing of a payment. Not done: picking the runes exhausted for Energy one by
    one.
31. **Sideboards** (2026-12-22, `client/play/src/kickoff/siding.rs`; rules: deck.sideboard). A deck has a
    seventh part, the sideboard: 10 cards at most, copies counted with the main deck's. The
    builder edits it like any part (the "Sideboard" tab, "Side" where tabs are short), a
    deck page lists it, import and export keep it. In a best of three, from the second
    game on and not after a drawn game, once both battlefields are chosen (face down) a
    player whose deck has a sideboard gets a panel: the deck and the sideboard as rows of
    names in as many columns as fit (rows shrink on a phone). A tap on a row of each side
    swaps one copy, if the deck stays legal (why not is said in the warning color); a card
    that came in is green; the eye of a row opens the card; "Champion ›" takes the next
    champion of the main deck as the Chosen Champion (shown when there are several: one in
    the sideboard is swapped in first); Reset is the registered deck again; Done goes on to
    who plays first. Only the deck of the next game changes: the saved deck is never
    written, the match keeps the registered decks (`Series.registered`) and a new match
    starts from them. On the network each player sends the finished deck
    (`Message::Sideboard`), taken only if it is the registered deck with cards swapped; a
    player with nothing to do sees that the other is at it. A bot keeps its deck. Not done:
    sideboarding before the first game of a best of one (406.1.h), a bot that sideboards.
32. **A band on banned cards** (2026-12-27, `paint::banned_band`). A card a ban list names
    (the card pack's `bans/standard.txt`) carries a band across
    it with the word "BANNED", in the warning color: in the Collection and the builder's
    grid, on a battlefield tile of a deck page, and as a small chip in a deck list's row. A
    deck box carries the band across its art when the deck holds such a card. It says and
    refuses nothing: a starter with a banned card stays playable. Not on the table, where
    a card is what it is; not on the hub, the card sheet or the builder's legend banner.
    What refuses is the Play page's "Ban list" switch (off at first, kept in the settings
    file): on, a deck with a banned card is not taken and starts no game (yours, the
    bot's), and the bot's deck taken at random holds none. In a room the host sets it and
    the guest reads it (`Message::Lobby`); the host checks both decks as the game starts
    and turns away a guest whose deck holds one. Each client reads the list from its own
    card packs: the host's decides.
33. **A click on a card of the board opens the menu of its abilities** (2026-12-28;
    `app/cardmenu.rs`). Your legend, your units and gear, and a battlefield with
    an ability of its own: one row per activated ability, in the card's order, its whole cost
    then its effect as rules text ("{1}, Exhaust: Ready a gear"), beside the card and never
    over it, with no panel behind the rows but the refused ones, each as high as its text.
    The rows slide out of the card as they fade in (0.14 s, with animations on), and the one
    under the pointer lights. A row is the act: an ability that chooses nothing
    on the board is sent; another holds the card as a tap does, with only that ability's
    targets lit, and a click on one sends it. A row that cannot be used is dimmed and says
    why in a word or two, from the engine's own checks (`ability_lines`: "Exhausted", "Used
    this turn", "Can't pay", "No target"; a condition in its own words, "Only if I'm at a
    battlefield"): a reason, never a hint. The menu opens even when
    no row can be used, and never while a question is open (a click then answers it). A
    click beside it, Esc or a right click closes it; the reaction countdown waits while it is
    open. A drag onto a target still works. A hand card has no menu: it is played by a drag.
    A battlefield's ability no longer opens the "Also possible" window.
34. **A card being played has a line for its cost and for each target** (2026-12-28;
    `Session::play_lines`, `app/draw/ask.rs`). While the cost's object or a
    target is asked, the question window lists them in the order they are asked: "[Cost]
    Kill a friendly unit", then each target's instruction. Targets of one instruction are
    named by what each is, under it ("A friendly unit", "An enemy unit": `target_labels`),
    with a number only when two read alike. One more target of an "up to N" group has no
    line until it is asked or filled. Each line is a small panel of its own: the
    one asked now has the accent's edge and dot, a filled one shows the card chosen, a line
    not reached yet is dim. A click anywhere on a filled
    line takes that pick and the later ones back and asks it again (`Session::unpick_from`):
    the rules ask them in order, so a later line cannot be filled first. A card with one
    target and no such cost keeps its plain question. An ability whose cost takes chosen
    cards has the same lines (`open_activation` in the engine says what is open): its targets
    first, as the rules ask them, then "[Cost] Recycle 3 from your trash · 1/3", one for each
    card; what the ability does is the heading when it has no target. An ability with
    several targets has them too, used or triggered. The verb and the
    answers say what happens to the card clicked ("Kill Ossian"), never "Target". The only
    card a cost could take is asked too, as when a card is played: nothing is killed that was
    not clicked. The payment panel says what else is taken ("Also: kill Ossian").
35. **A card named in a text is a link** (2026-12-28). Its small card
    stands before the name, and the pointer on either shows the card, as on any small card
    (`App::shown_cards`). So small a card is its art alone: a Might disc would cover it. In the
    log, each line holds the cards its event names
    (`LogLine::cards`): the name is underlined and its card drawn in the room kept before
    it. In laid-out text (the question and its lines, the prompt, the chain's
    text, a card menu's rows) the name is marked "[[Name]]" (`Painter::link`, for the cards
    of this game only: `set_names`) and laid as the card and the name in bold
    (`Icon::Link`). A link is never the gold accent: it acts on nothing. Not linked: the
    History window's rows and the labels of buttons.

## 4. Code decisions

- Big files are split by what they draw or handle: `front/` (one module per page),
  `app/input.rs`, `app/save.rs`, `board/build.rs` (a `Builder` whose steps
  `Board::build` lists), and named helpers for `draw_game`, `draw_element` and `draw_place`.
- Nothing costly per frame: the card filter result, each card's search text, wrapped text
  layouts (`Painter.paragraphs`) and the question (`Session.question`, per revision) are kept;
  plain ASCII text is measured without being cut into runs; decoded art and drawn faces are
  bounded (TABLE.md section 3) and emptied with Skia's GPU resources on SDL's low memory
  event and when the app goes to the background (`App::release_memory`); the save
  is serialized on its writer thread.
- The Collection's and the builder's card grid ask for art ahead (`ArtPack::prefetch_shown`,
  TABLE.md section 3; measured by `cargo test --release collection_scroll_frame_times --
  --ignored --nocapture`).
- The lit table is drawn once per window size (`Painter::layer`). Board cards (their state
  in the key) and the hub's fan are laid out once (`Painter::cached`), turned cards too.
  The wall's fade is baked into its tile.
- Measure a frame of each screen with `cargo test --release frame_times -- --ignored
  --nocapture`, and with `frame_speed`. The rules: `docs/table/DESIGN.md` section 3.

## 5. Sound

The one sound, and how it is made: `docs/table/DESIGN.md` section 4. It
plays when your turn begins, once each time the game starts waiting for you in another
player's turn (a window to react, a question of theirs), and when a popup to react opens,
in your own turn too. Not for each play of your own turn, not in a replay, and not for a
window the game passes for you (Settings, "Stop to react"). It plays against a bot too.
The game asks for it in `App::rebuild` (`called`, `called_turn`, a fresh popup).

Settings has Sound, a slider: 0 ("Off") to 100% in steps of five, 100% by default
(`settings.cfg`: `volume`; `Hit::Volume`); let go,
it plays the sound once. "Sound when" is Always, or Away: only while the window is not in
front (`sound_away`; each host asks `sound::heard` with whether its window is in front; a
volume tried is `sound::TRIED`, always heard). The "your move" chime against a person is
apart (`alert.rs`, its own setting).
