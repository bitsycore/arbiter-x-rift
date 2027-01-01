# Riftbound scripts

Card data, art, decks and coverage for Riftbound: the game's part of `ax.py`, the project's
one entry. `python3 ax.py rift COMMAND`, from any directory: the default paths are found
from the scripts' place in the repository (`python3 ax.py rift -h` lists the commands). The
part is `rift.py` here (it also runs by itself: `python3
games/riftbound/tools/scripts/rift.py COMMAND`); each command is the file of its name, here or,
for those about the card data (`decks`, `status`, `catalog`, `art`, `positions`, `census`, `unread`), in
`games/riftbound/data/scripts`, with its usage at the top.

Their tests are in the `tests` folder beside them, here and there (the standard library alone,
cards made up for them; `ax.py verify` runs them).

| Command | What it does |
|---|---|
| `ax.py rift decks check\|coverage\|starters …` | Deck lists and card coverage, one command per report (`decks.py`): `check` the deck lists against the card list (sizes, copies, domains, names, the sideboard, the card pack's ban list); `coverage` the pack by set and card type and, with deck folders, the share of copies implemented, the closest decks and the cards blocking the most; `starters` what keeps each official starter deck from complete. |
| `ax.py rift status [--check]` | Writes `games/riftbound/data/docs/CARD_STATUS.md`: every card, is it implemented, how many positions play it (`status.py`). `--check` (in `ax.py verify`) fails when the list is stale or an implemented card was lost. |
| `ax.py rift catalog CATALOG OUT` | Writes the card list (`games/riftbound/data/cards/<set>.yaml`) from the tcgexplorer catalogue, the one source of card data (`catalog.py`). |
| `ax.py rift art [OPTIONS]` | Builds the graphical client's art pack (`art.py`; `target/art/riftbound-arts.axpak`: a `kind: arts` pack folder, `riftbound-art.arts/`, zipped) in one command: downloads the catalogue and each card's largest image from Riot's hosts (once; later runs fetch only new cards; `--offline` downloads nothing), then packs them; `ax.py table desktop` copies it into the play folder. It also holds the menus' wall as one picture. Never committed. Needs Pillow. `--links` writes a pack of image addresses instead, with no card image in it (`target/art/riftbound-links.axpak`), and `--static FOLDER` an art pack's images as files, for a site that hosts them. |
| `ax.py rift positions show WORD …\|ids FILE …` | The positions the table's tests play (`positions.py`; `games/riftbound/data/positions/*.json`), where a card is its id: `show` prints those of a card (an id, or a word of its name) with names, `ids` writes ids for the names of a file, which is easier to write with names. |
| `ax.py rift census [--unread [FILE]] [--md OUT]` | Every building block in the card text (keywords, openings, conditions, effects, targets, costs), with cards and deck copies (official and meta), and a work order (`census.py`). `--unread` reads the recognizer's unread lines: those of FILE, or the ones `arbiter-x-kernel-rift-cli pack unread` finds now. |
| `ax.py rift unread [N] [--unread FILE]` | Card text the recognizer can't read yet, ranked by how many decks (official and meta) use the card (`unread.py`): the first N lines (default 60). It runs `arbiter-x-kernel-rift-cli pack unread` itself, or reads the FILE that command wrote (`--out FILE`). |
| `ax.py rift fit [FILE] [OPTIONS]` | Fits the bots' evaluation weights to positions recorded by `arbiter-x-kernel-rift-cli features` (`fit.py`, needs numpy). Local numbers only. |
| `data/scripts/packs.py` | Shared by the commands beside it: the repository's root, where the pack folders keep their card files and deck lists, and the recognizer's unread lines. |
