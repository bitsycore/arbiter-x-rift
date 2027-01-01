# Riftbound: to do

What is left of Riftbound: its rules, its cards, its bots, its table in AxTable, its games
with another player and what a release needs. A checklist: tick an item when it is done
(`- [x]`), and remove ticked items at the next cleanup; what an item did goes in its
commit's message. Read `games/riftbound/CLAUDE.md` first (how a feature is built, the checks
a commit needs).

**Marks.** An item with a mark is work in Arbiter X's repository, not here; it is listed
because this game needs it. An item without a mark is this repository's.

| Mark | Where the work is |
| --- | --- |
| `[CORE]` | the kernel (`kernel/`, `pack/`) |
| `[KIT]` | the Skia toolkit (`table/kit`) |
| `[CARDKIT]` | what card tables share (`table/kit-card`) |
| `[SHELL]` | the client's shell, its platform programs and build scripts (`table/`) |
| `[SERVER]` | the relay (`relay/server/`) |
| `[SCRIPTS]` | `ax.py` and `tools/` |

The order: what is broken first, then what players report, the table, online play, the
bots, the engine, what a release needs. Dated ahead: Legacy, set 6, launches 2027-01-29.

## 1. Broken now

Nothing known.

## 2. What players report

Players send a bug from the game (Report a bug, on the hub and in the pause menu): a zip in
the server's folder, with their words, the game, the version, the device, the settings and
the end of the log ([DESIGN.md](DESIGN.md) section 1). Its `game.axgame` is an exported
game: Import on the History page or a drop on the window opens it, and `arbiter-x-kernel-rift-cli
replay` plays it again. The others are issues of this repository on GitHub, with their date,
the device and browser, and how to see it again; a game is then sent with Export on the
History page (`.axgame`), which is the same file.

- [ ] **`judge` takes no file**: a "judge this record" option, for a player who says a bot
  played a game badly.

## 3. The table and the menus

The look is settled; its rules are in [DESIGN.md](DESIGN.md) section 1, the UX decisions in
its section 3.

### Acting and seeing

- [ ] **Hold-priority key**, and a phone's button for full control. `[SHELL]` part: no
  key-up reaches a game.
- [ ] **Small things in the questions and the history**:
  - Combat damage is still planned with free +, − and All, though the rules only choose
    who takes lethal first (a split they cannot deal is now refused): rows clicked in
    order, "Dies" or "Survives" on each.
  - "X → where?" names the source when a token is placed. Two targets of one kind for
    one instruction are only numbered ("A friendly unit (1)", "(2)": `sfd-163-221`, `ogn-108-298`), not told apart by what happens to each.
  - A card's name is not a link in the History window's rows nor in a button's label
    (DESIGN.md decision 35).
  - A lone Gold token opens the "Add to it?" popup after each of your own actions.
  - The total of a cost is not explained for Accelerate (Deflect is).
  - A showdown does not say who attacks; Might totals count units that deal no damage.
  - The menu's rows have no keys (1 to 9): the kit's `Named::of_letter` takes letters only.
- [ ] **Left by the card walk and the positions of 2026-12-29** (`client/src/tests/cardwalk.rs`,
  `client/src/tests/positions.rs`); every card's state is in [CARD_STATUS.md](https://github.com/bitsycore/arbiter-x-rift-data/blob/main/docs/CARD_STATUS.md):
  - The log: "X resolves." comes before what a question left to do (`unl-148-219`, `ogn-080-298`).
  - Not tried in a position: `rad-070-167` after a unit played to a battlefield; `sfd-045-221` and
    `rad-163-167` on a gear; `unl-042-219`, `sfd-043-221`, `ogn-220-298` and `sfd-202-221`
    from face down; three units moved together beside `rad-065-167`; `rad-080-167` after two
    conquests; `sfd-148-221` winning twice in a turn; `unl-060-219` against 8 Might or more.

### Formats and bots

- [ ] **A level for each bot in Bot v Bot**: one `bot` for both seats (`front/setup.rs`,
  `Session::watch`). Bot v Bot is offered in development builds only.
- [ ] **A watched game stays watched after a restart**: `GameRecord` says it (`watched`),
  and resuming does not read it (decision 29).
- [ ] **Sideboarding before a best of one, and by a bot** (decision 31).
- [ ] **Hot seat, and more than two players**: the board lays out two seats.

### Menus and pages

- [ ] **Packs and exported games cannot be opened from a file on phones or in a browser**:
  a game comes in by the clipboard only, a pack has no way in at all; the page has no drop
  handler.
- [ ] **A file dropped during the dice or the setup screens says nothing** (`app/draw.rs`
  draws no toast there).
- [ ] **Test cards as packs**: the client's built-in test cards become a test card pack and
  a test deck pack.

### Accessibility, keyboard and text

- [ ] **Keyboard-only play**: no key picks a card, a target or a place (`app/typing.rs`).
- [ ] **Menus without a mouse**: focus reaches text fields only (`front.rs`, `front/kit.rs`).
- [ ] **Domains told by color alone without an art pack**: one diamond for all six
  (`paint/icons.rs`); our own six shapes, never letters.
- [ ] **Card faces ignore the UI size** (by design today; small rules text needs the card
  opened).
- [ ] **`[SHELL]` The system's "reduce motion" is not read**.
- [ ] **Names come from `Debug`**: domains, phases and card types (`app/payment.rs`,
  `paint/faces.rs`, `app/undo.rs`, `app/draw.rs`); display names are the first step to a table of
  strings. Domains have theirs
  (`domains.rs`, `domain_name`), used by the menus.

### Tests and code size

- [ ] **Phone screenshots of the question states**: payment, the reaction and the dice have
  none (`tests/questions.rs`, `tests/shots.rs`, `tests/games.rs`).
- [ ] **Very long functions**: `front/click.rs` `click`, `inspect.rs` `draw`, `hold_card`,
  `framed_face`, `draw_payment`, `released` (250 lines and more each).

## 4. Games with another player

The goal: a common server reached by a code from anywhere, in two steps (the server only
connects, then the server is the authority), with proper security.

### Security: what a hostile player or server can do to a client

- [ ] **A different player id per server**: `lan::player_id` sends the one id to whichever
  server is set. Since relay protocol 6 a seat is taken back with the game's key too, so
  the id alone no longer does it.
- [ ] **Joining on the local network can hold the table for 2 seconds** (`Join::poll`).
- [ ] **`[SHELL]` A Content Security Policy in this project's own files**: the public page
  gets one from the server it is on; `index.html` and the proxy examples of
  [DEPLOY.md](DEPLOY.md) have none, and `connect-src` there would still allow `wss:`.
- [ ] **Random hostile messages for the client**: hand-written hostile cases exist (a
  catch-up without end, the chat, undo questions past what was sent or in a flood); no
  random or mutated `Message` is fed to `Steady`, `meeting_tick`, `kickoff_tick` and
  `remote_tick`.
- [ ] **What a link has sent and not yet seen answered has no cap**
  (`relay/client/src/steady.rs`, `sent`).

### Cheating possible today, without the server as the authority

- [ ] **Draw the seed from both players**: the host alone picks it, the guest checks
  nothing, and a match's next game takes `seed + 1` (`client/play/src/kickoff.rs`); a
  commit-then-reveal exchange (raises `lan::VERSION`).
- [ ] **Hide battlefield picks until both are made**: sent in clear today (`client/play/src/kickoff.rs`).
- [ ] **A clock for a player who stops playing**: nothing on the local network; online,
  the server's 8 hours.
- [ ] **Record games that end "out of step"**: say which side declared it, keep the record.
- [ ] **Mute, and a limit on undo questions that fit**: each opens a popup; those that fit
  no step are refused three times, then left unanswered (`session/remote.rs`).

### Meeting, rooms and coming back

- [ ] **Read the version before the rest of `Hello`**: another version reads as "unreadable
  message"; on LAN the guest just searches.
- [ ] **Show a cut before the game starts**: in the room, the dice, the battlefield choice
  and sideboarding nothing shows until the client gives up (270 seconds).
- [ ] **Detect a dead LAN connection**: no heartbeat; `standing()` always says `Up`.
- [ ] **List LAN games**: a guest must type the code (`serve.py` too).
- [ ] **Room comfort**: the chat does not scroll, a deck cannot be edited there, leaving
  asks nothing, a guest invited to a saved game is seated without being asked.
- [ ] **Keep the dice before a match's first game**: closing the app there counts as leaving
  (`app/save.rs`).
- [ ] **Try online play between two real machines**: desktop, phone and browser, rooms, a
  cut from each side, Resume, the server started again in the middle of a game. The page
  and the relay are deployed together.

### The relay: what is left of step 1

- [ ] **`[SERVER]` Turn a guest away and keep the code**: a refused guest uses the code up;
  a "next guest" frame also allows a Kick button.
- [ ] **`[SERVER]` A restart that warns players**: a game survives a restart since relay
  protocol 6 (its two players open it again), but no shutdown signal is handled: nobody is
  told, and a host still waiting for a guest is lost.
- [ ] **`[SERVER]` More in the room list**: match length and age, ordered by age, a search
  (the first 50 by name are sent today).
- [ ] **Watchers**: waits for step 2 (in lockstep a watcher would hold both hands).

### Step 2: the server as the authority, in build order

- [ ] **`[CORE]` Views that can be read back**: the kernel asks `Ruleset::View`, `Event` and
  `Decision` to be `Serialize` only, and so is `Pending` (this game's `Decision`, `Choice`
  and `Event` can be read back already).
- [ ] **This game's view over the wire**: `GameView` read back; check that what one player
  is sent reveals nothing hidden.
- [ ] **`[CORE]` A game host without a network**: owns an `Engine`, takes a seat's choice,
  returns each viewer's view, events and legal choices; undo consent, concession, clocks.
- [ ] **`[SERVER]` Split connections from relaying**, so both modes share the hardened part.
- [ ] **`[SERVER]` A versioned protocol for authority games**: fixed messages, a size limit
  and hostile tests for each, limits on engine time and memory per game, a panic kept to
  its own game.
- [ ] **A Riftbound server program**: a crate here that links the relay's connection code
  with the engine, loads only its own packs, checks decks, draws the seed and never sends it.
- [ ] **A client session without the full game**: `Session` holds a complete `Game` and the
  table reads `state()`, `sim()` and `propose()`; the largest piece.
- [ ] **Reconnect, history and replay from the server**.

## 5. Bots

Kept local: no win rate from bot games is published.

### Found by reading

- [ ] **Measure the reply dial and two worlds again**: both were measured while the
  search's prior cancelled every move it had not started (fixed 2026-12-28,
  `Tuning::resume_moves`; the search won more with it at Skilled and at Expert).
- [ ] **`tricks` counts stuns the bot will not play** (`tactical.rs`: what it counts
  against `best_stun`): sequences, and stuns of an attacker only.
- [ ] **`[CORE]` A search stopped during its second look can keep a plan of the first**
  (`rethink`, `kernel/src/search.rs`), and with several worlds a stop in a later one
  discards what the earlier ones found.
- [ ] **Decisions answered with the first answer** by every bot: which fight comes first,
  the order of triggers and of replacements, a dig's order, a play's mode.
- [ ] **`[CORE]` `Said` and `Answer.why` have no reader** outside `table/play/src/thinker.rs`: no
  table shows a why.

### How the bots see the other player

- [ ] **`[CORE]` The opponent is never searched**: every level has `reply: 0`; attacks are
  scored as if no trick can come. Measured and lost or won nothing: the reply dial (twice),
  and other players answering inside the searched turn as the tactical bot would with the
  hand imagined for them (it lost: one guessed hand taken as fact makes the bot timid). It
  needs a better guess first.
- [ ] **One imagined hand is taken as fact**: `worlds: 1` at all four levels (a custom
  bot of the tournament may take 1 to 3). Two worlds at
  half the budget each were measured and won nothing: a better guess comes first.
- [ ] **The guess draws nothing from behavior** (`Guess::of`, `engine/src/view.rs`): a pass
  with runes open, a card kept, a card hidden.
- [ ] **Knowledge per observer**: deck positions, and per-viewer ids re-randomized on
  entering hidden zones (`engine/src/view.rs`; looked-at cards are kept per player,
  `known_to`).

### Evaluator and prior

- [ ] **The prior ranks one answer only**: the rest stay in rules order, and inner decisions
  try 4 or 6 answers (`RiftPrior::order`). Asking the tactical bot again for a second and a
  third answer was measured and lost; the rest ordered by kind (cards, abilities, moves)
  won nothing.
- [ ] **The score ignores readiness and most resources**: ready or exhausted units,
  Empowered, deck size. `features.rs` records some; `Weights` has no field. Measured as
  terms and left out (they won nothing): XP, a Chosen Champion still in its zone, another
  player's facedown cards.
- [ ] **Five weights sit at 0** (`scarce`, `safe`, `race`, `last`, and `forward` since a
  bonus for a unit at a battlefield was measured to lose): new terms or a joint fit, not
  the same trials. Every weight was moved one at a time, twice (2026-12-27): `forward` went
  to 0 and `rune` to 40; from there no other moved (a card in hand, a unit, Might, a
  battlefield, gear, a hidden card, the five at 0), and a wider search bought nothing.
- [ ] **A hidden card is worth a flat 40**, whatever the card.
- [ ] **The mulligan reads costs only**: a hand with no unit of 3 Energy or less loses its
  two most expensive cards (`Tuning.mulligan`). Setting aside every card above a cost was
  measured and lost at every cost.
- [ ] **TacticalBot habits that are missing**: moves between battlefields or back, Repeat,
  a kill that takes two spells or a split. Measured and left out: hiding a card with Hidden as the
  turn ends (it lost), a unit that enters ready played first (it won nothing), a banish
  used as a kill (it lost), the abilities of units at battlefields (nothing).
- [ ] **TacticalBot leaves payment abilities for last**: a rune is recycled where a Seal
  could pay; not a `Tuning` flag yet.

### Levels and matches

- [ ] **Novice and Casual are stronger than they were**: a mistake on purpose no longer
  costs more than `search::SLIP` of the score (a point can still go when the rest of the
  board makes up for it), and their noise was not raised to make up for it. The
  levels stay in order.
- [ ] **Bots do not sideboard and pick battlefields by seed** (`client/play/src/kickoff/siding.rs`,
  `client/play/src/kickoff.rs`).

### Budgets, phone and browser

- [ ] **Phone and browser budgets were never measured** (`PHONE_TIME`, `WEB_NODES`,
  `WEB_TIME` in `thinker.rs`); the time limit also applies per world. To check: whether
  the page's worker is held to the browser's limits, or only the page's own thread.
- [ ] **A browser's search cannot be cancelled**: the page's worker has one thread and reads
  no message while it searches; a worker silent for 20 seconds is answered here instead.
- [ ] **The browser worker holds a second copy of the game**: the module's code is shared,
  its memory and the packs read are there twice (`table/web/page/bot.js`): a module with the
  bot only.
- [ ] **`[CORE]` Search speed**: worlds are searched one after another on one thread.

### Tools, tests and puzzles

- [ ] **Puzzles are few**: 26, test cards only. None with an opposing trick or a real card
  (a real card needs the card pack).
- [ ] **TacticalBot has no unit tests** (it orders every search): `verify` holds it to the
  21 puzzles it solves. It fails the 5 others: a kill that takes two spells, a split or a
  banish, a unit readied or rushed to conquer.
- [ ] **The judge shares the bots' blind spots**: same evaluator and prior, stops at the
  turn's end.
- [ ] **`[CORE]` Generic bot tools**: the loops of `judge`, `explain` and the paired-seat
  tournament; waits for a second large game.

## 6. The engine

### Found by the rules recheck of 2026-12-27, still open

The whole Core Rules text (2026-10-09) was read against the engine, section by section.
What is left: each needs a question or a play step the engine does not have. The rule is in parentheses.

- [ ] **Discounts**: the player cannot order them (356.4.e); a discount that counts
  something is read again during the payment (356.4.g).
- [ ] **A "you may" death replacement** is taken without asking when another question is
  open (371.2).
- [ ] **Runes recycled together** go to the bottom in the engine's order; their owner
  chooses it (417.5). A payment's answer names the domains, not their order: listing every
  order would multiply what a searching bot tries, and asking it would add a question to
  most payments.
- [ ] **New choices for a spell taken** are its mode (one "Choose one —"), its targets and
  its opponent: not a move's destination, the modes of a "Choose two —", a repeat's, or
  which player when it may choose among several (the one it had stays) (752.1).
- [ ] **A trigger's cost that a replacement undoes** counts as paid: the unit a cost
  killed and a "you may" replacement saved still buys the effect (383.3.b). The question
  itself is asked before anything else since 2026-12-28.

### Rules handled approximately

- [ ] **"As this is attached to a unit" is an ability on the chain** when another card's
  effect attaches `ven-137-166` (`trigger.attached`): "as" gives no time to react.
- [ ] **"A Mech instead?" is asked once for an instruction's tokens** (`rad-132-167`), not token by token; "an additional copy" of a token (`token.double`)
  is always taken.
- [ ] **`ogn-194-298` drawn by the effect that showed it** is not asked: the engine
  asks once the look is over, for a card still in the deck or the trash.
- [ ] **`unl-212-219`'s damage is the turn player's** ("At the start of each player's
  Beginning Phase, deal 1 to each unit here"): a controlled battlefield's ability is its
  controller's (190.6), which only changes who killed.
- [ ] **A linked instruction** is ignored with the one it refers to only when that one's
  target is no longer legal (359.3.e.14.a); an instruction ignored for another reason does
  not stop the later one.

### Payments

- [ ] **Choose the runes exhausted for Energy**: `pay_energy` exhausts recycled runes first,
  then base order; no decision exists, and the panel never offers it (`app/payment.rs`). Nothing reads which basic rune is exhausted today, so
  no outcome differs.
- [ ] **Resource abilities with another cost** are not offered while paying
  (`timing/resources.rs`): `ogn-113-298` (kills a unit or gear), `rad-143-167` (banishes from the trash), `ven-141-166` (pays Power). They can
  be used before the play, and what they add stays in the pool.

### Single cards and errata

- [ ] **Displayed text of errata'd cards**: 29 of the 67 show it (21 through `errata.rs`,
  8 from the catalogue); enter the other 38 from `data/docs/tournament-errata-bans.md`, section 5.
- [ ] **Readings to check against rulings**: the "No ruling found" entries of
  `data/docs/card-rulings.md`.

### Modes and formats

- [ ] **More than two players**: `Mode` has only `Duel`; FFA3, FFA4 and 2v2 need their
  score, battlefields, first-turn rules, teams and third parties in a combat.
- [ ] **Leaving a game of three or more** (rule 652), and "chooses an opponent" for a burn
  out (432.2.c).
- [ ] **Ban list in the deck builder**: the menus mark a banned card and a deck that holds
  one, and the Play page's switch keeps such a deck out of a game; the builder refuses
  nothing (`validate_deck` has no list), and `BanList` has no date, format or region.
- [ ] **Sealed and Draft deck rules**: `validate_deck_with` knows Constructed only.
- [ ] **Best of five and battlefield removal** in a match (`formats()` offers 1 and 3 only).

### Scenarios and documents

- [ ] **Few real cards are played in the tests**: the table's positions
  (`data/positions/`) play most cards of the built pack ([CARD_STATUS.md](https://github.com/bitsycore/arbiter-x-rift-data/blob/main/docs/CARD_STATUS.md)
  says which); next, the errata'd ones.
- [ ] **Rule keys with no scenario**: `deck.champion-tag`, `deck.signature`,
  `deck.ban-list`, `deck.sideboard`, `hidden.here-exempt`, `condition.showdown-here`,
  `effect.returned-might`, `effect.dig-it`, `attachment.take`,
  `recycle.order`.
- [ ] **Blocks real cards use that no test card has** (by name; one may spell it in parts):
  `another_tag`, `battlefields` (count), `cards_in_trash`, `enemy_alone_here`, `exhausted_units`,
  `facedown`, `facedown_here`, `friendly_units_die`, `min_power`, `not_near_victory`,
  `other_battlefields`, `other_exhausted_units`, `other_might`, `other_units_in_base`,
  `ready_enemy_here`, `signature`, `token_units`, `trash_gear`.
- [ ] **FAQ answers as scenarios**: three are in `rulings/`.
- [ ] **Export a game as a scenario**: `SCENARIO_FORMAT.md` section 9.

### Kernel

- [ ] **`[CORE]` Scenario runner**: loading, the step loop and `until` live in
  `tools/scenario`, tied to this game.
- [ ] **`[CORE]` Prompt and resume machinery**: "one open question, the rest waits" is
  written in `state/prompts.rs`; waits for a second large game.
- [ ] **`[CORE]` Bindings for other languages**: none exists.

### Speed

Measured on Windows, 2026-12-26: the fuzz (`selfplay 15000 4163325309`) went from 27.5 s to
15.5 s, two games between searching bots (`judge --bot skilled --against casual --games 2
--seed 3`) from 58.5 s to 26 s, with the same winners and the same answers.

- [ ] **Memory**: a quarter of a search is the system's allocator, spread over many small
  lists (`units_at`, `board_ids`, a state's copy and its drop): no single place to fix. No
  other allocator: it would be a dependency of the programs. What
  is left is fewer lists: the reads that return a new list at each call.
- [ ] **A state's copy** in a search copies the list of every object ever made (a counter
  raised and lowered for each): 8% of a search. A list in shared pieces would copy only what
  changed.
- [ ] **The state** still holds keywords as text and whole effect trees in chain items.
  Low: neither shows in the profile.
- [ ] **A pack format without field names**. Low: the shipped pack (233 KB zipped) takes
  9 ms to unzip and 21 ms to read for 1,098 cards on a desktop; not measured in a browser.

## 7. Legacy (set 6, launch 2027-01-29)

The Radiance patch notes announce a "complete reformat" of the rules documents and a card
templating overhaul (pre-rifts 2027-01-22 to 28; `tournament-errata-bans.md`). Rule numbers,
rule texts and every card's wording may change at once.

- [ ] **Baseline tag**: an annotated `prelegacy-baseline`, before Legacy work starts, so
  before the pre-rifts of 2027-01-22; never named `riftdata-v*`.
- [ ] **Ruleset as data**: `core-2026-10-09` is written by hand in `engine/src/game.rs`. Replays of older games need the older
  rules beside the new.
- [ ] **Rules-diff tool and rule-key remap**: two Core Rules texts, the 476 keys of
  `data/rules/index.yaml` keep their names and move their anchors.
- [ ] **One list of sets**: written in `data/scripts/catalog.py`, `data/printings/src/lib.rs`
  and `client/src/riftbound/front.rs`, held equal by a test; all stop at `RAD`.
- [ ] **Hand-read lines at risk**: `manual.yaml` has 388 entries matched on exact wording;
  move the wordings several cards share into recognizer readers first.
- [ ] **Cards**: re-import the catalogue, rebuild the pack, compare the implemented sets
  with the baseline; a card lost is a reader to update, not a card to patch.
- [ ] **Scenarios**: every snapshot rerun against the baseline; a changed outcome is a rules
  change or a bug.
- [ ] **Decks**: the starter and meta lists checked again under the new ban list.

## 8. What a release needs

### Packs and data

- [ ] **Meta lists**: another pass after Las Vegas, Osijek, Taiwan and Korea
  (`riftbound-meta.decks/SOURCES.md`), then the usage tables again.

### Builds to give away

- [ ] **`[SHELL]` Pictures fetched online on a phone, tried on a device**: no APK or iOS app with the
  pack of addresses has been run yet; Android has no pack picker.

### Platforms

- [ ] **`[SHELL]` Android release key**: chosen and backed up before the first APK is given
  away; `VERSION_CODE` raised for each later one.
- [ ] **`[SHELL]` iOS local network permission text** (`NSLocalNetworkUsageDescription`) is
  missing; try a LAN game on a device.
- [ ] **`[SHELL]` iOS has development signing only**.
- [ ] **`[SHELL]` Desktop builds are unsigned for distribution** (macOS ad hoc, Windows none).
- [ ] **`[SHELL]` No desktop package**: a bare folder on Windows and Linux (macOS has one
  `AxTable.app`); Linux has no launcher entry.
- [ ] **`[SHELL]` Start colors**: `#15110D` in the three Android `styles.xml` and twice in
  `index.html`; an empty iOS launch screen.
- [ ] **`[SHELL]` Updates of the web page**: no notice of a new build; fixed file names can
  mix old and new during a deploy.
- [ ] **`[SHELL]` Never tried by hand**: a real install on Android, desktop and iPhone, the
  installed app offline, sound on a phone and in Safari.
