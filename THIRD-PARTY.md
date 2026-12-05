# Third-party components

The program code is original and released under the MIT licence (see `LICENSE`).
It contains no code copied from other projects.

Libraries are used as dependencies (npm and Cargo) and keep their own licences.
Allowed licences are checked with `scripts/check-licenses.ts` and `cargo deny check licenses`.
The full dependency lists are in `package-lock.json` and `Cargo.lock` in this repository.
Among them is libwebp (Google, BSD-3-Clause licence): the program uses it to save pictures in WebP format.

- Noto Serif font: The Noto Project Authors, SIL Open Font License 1.1.

## Game materials

Enshrouded and its data, icons, textures, fonts (including Harmonique), map and texts belong to Keen Games.
They are not included in the program. On the first start the program reads them from the game installed
on the user's computer and keeps them there (`%LOCALAPPDATA%\local.enshrouded.editor\game-assets`).
Game files are only read, never changed. The build checks that no game materials are inside the program.
This project is not affiliated with Keen Games.
