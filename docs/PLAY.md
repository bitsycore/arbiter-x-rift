# Riftbound below its screen (`client/play/`)

`arbiter-x-play-rift` is everything a client of the game needs that draws nothing. AxTable's
table (`client/`) is one client of it. Another toolkit, a terminal or a tool takes the same
crate and writes only its screen.

## 1. The crates to take

| Crate | What it gives |
| --- | --- |
| `arbiter-x-kernel-rift` (`engine/`) | the rules, the cards, `GameView`, `Choice` |
| `arbiter-x-play-rift` (`client/play/`) | a game in progress, bots, games online, decks, records, statistics |
| `arbiter-x-play` (the root's `table/play/`) | files, clock, saves, a match, scores: for any game |

None of them links a window, SDL or Skia.

## 2. What is in it

| Module | What it does |
| --- | --- |
| `session` | A game in progress (`Session`): who plays, the legal answers and their words, several targets picked at once, the narrated log, undo, a finished game watched again, a game with someone. |
| `meeting` | Finding the other player (`Meeting`): a code, a room and what is said in it, a seat in a saved game, the checks of what a stranger sends. |
| `kickoff` | Before a game (`Kickoff`): the dice, a match's battlefields, sideboarding, who goes first. |
| `question` | What the player is asked: the words, the verb, the card it comes from. |
| `subject` | The cards and places a question is about, where a spell moves its units. |
| `thinker` | The bots, thinking beside the program. |
| `lan` | Games with another player, on the local network or through the relay. |
| `deckbuild`, `packs` | The cards and decks (`Catalog`), a deck being built, the packs read, shipped and installed. |
| `history` | Games kept, saved, exported, imported (`GameRecord`). |
| `stats`, `review` | A finished game in numbers, every game together, its key moments. |
| `keywords` | A keyword's name, the kind of its tag and its meaning. |
| `art` | Where card images are online, which addresses may be asked, a fetcher. |

A match of several games is `Series`.

## 3. A client in short

`client/play/examples/terminal.rs` is a whole client in about a hundred lines:

```bash
cargo run -p arbiter-x-play-rift --example terminal        # from games/riftbound/client
cargo run -p arbiter-x-play-rift --example terminal auto   # answers by itself
```

1. `Catalog::read(places, user_dir, off)` reads the packs and the player's decks.
2. `Session::new(pool, setup, seed, bot, names)` starts a game.
3. On every frame or turn of a loop: `session.tick(hold)` lets the bot and the link move. It
   says whether something changed.
4. Draw `session.view()`, `session.log` and `question_of(&session)`.
5. When `session.human_turn()`, offer `session.legal()` (`session.label` says each one) and
   give the answer to `session.apply`.
6. At the end, `GameRecord::of(&session)` is what is kept (`history::save`) and counted
   (`stats::Reader::read`).

The view is what the player may see. A client never reads the state itself for what it shows.

A seat is its thread's (`session::set_seat`): two games side by side run on two threads.

## 4. Before a game, and with someone

**With someone.** `Meeting::host`, `room`, `join` or `invite` starts one, on the local network
or online (`At`). While the player waits, call `meeting.tick(side)` often: `Side` says what this
side brings now (its catalog, name, deck chosen, match). Show `stage()` (the code to give) and
`lobby()` (the room). The `Step` it returns says what to do:

- `Changed`, `TurnedAway`, `DeckKept`: show it and go on.
- `AsksPass`: ask for the password and join again.
- `Agreed`: the game is agreed. `Series::of(agreed.best_of)` is the match,
  `agreed.kickoff(series)` what comes next.
- `TakesSeat`, `Seated`: a game under way, ready to play.
- `Failed`: say why.

Dropping the `Meeting` leaves.

**Before the game.** A `Kickoff` (`against_bot`, `Agreed::kickoff`, or `next` for the next game
of a match) asks in this order what applies:

1. `choosing()`: the battlefield to bring (`fields_of(me())`, then `bring`).
2. `siding()`: the sideboarding (`side_pick`, `side_champion`, `side_reset`, then `side_done`).
3. Once `settled()`, who goes first: if `you_won()`, give the answer to `choose_first`, then
   call `start`.

Call `tick` meanwhile: `Starts(first)` means to call `start(pool, first)`, `Left` that there is
no game. When a game of a match ends, `Series::record` counts it.

`client/play/tests/meeting.rs` does all of this for two players, with no client.

**A game left.** `Session::take_up` puts a recorded game back where it stood, online too.

## 5. What stays in the table

- What draws: the board, the pages, the painter, the images decoded.
- `settings.rs`: the table's own preferences.
