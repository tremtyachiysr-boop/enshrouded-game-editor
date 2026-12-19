# Enshrouded Game Editor

An unofficial save editor, world map and trainer for single-player Enshrouded on Windows.

## What it does

- **Save Editor.** Opens your character and world saves. You can change inventory, equipment, skills, stats, recipes, chests and more. Skill sets let you save a skill tree and load it again or share it as a file. Chests can be upgraded and enchanted, as in the game, chests you named in the game show their name, and the Max stack button sets every stack in a chest to the max.
- **Map.** Shows the world map with your progress, fog of war, your Flame Altars, places of legendary and epic items, bosses and, while the game runs, where your character is. With the trainer on, you can teleport to a point on the map or to a Flame Spire platform.
- **Trainer.** While the game is running, it can hold values such as health, mana and stamina, change damage, experience and movement, set the time of day, and make workshops finish their whole queue and crops grow to ripe at once. When you switch a feature off or close the game, the original values are put back.

The program works offline. It does not download anything, and it does not install anything.

## No game materials inside

The program and this repository contain no game materials. On the first start the program finds your Enshrouded installation and reads item data, texts, icons, interface pictures, fonts and the map from it (about 2 minutes, once per game version). It keeps them only on your computer, in `%LOCALAPPDATA%\local.enshrouded.editor\game-assets`. Game files are only read, never changed.

## Screenshots

![Character and skill tree](images/01-character-and-skills.png)
![Skill sets](images/02-skill-sets.png)
![Chests](images/03-chests.png)
![World map and progress](images/04-world-map.png)
![Item editor](images/05-item-editor.png)
![Trainer](images/08-trainer.png)
![Live map and teleport](images/10-live-map.png)
![First start](images/11-first-start.png)

## Download

Ready-to-run builds:

- **Nexus Mods:** https://www.nexusmods.com/enshrouded/mods/491
- **GitHub:** the [Releases](https://github.com/tremtyachiysr-boop/enshrouded-game-editor/releases) page of this repository

The program is a single `.exe`. Run it; no installer is needed.

## Requirements

- Windows 10 or 11 (64-bit)
- Microsoft Edge WebView2 Runtime (already included in current Windows 10/11)
- Enshrouded installed on the same computer

## Linux (Steam Proton)

Linux is not officially supported, but players run the program with Proton. It needs the Microsoft WebView2 runtime installed into the program's own Proton prefix. When the program asks for the game folder, choose the Enshrouded folder inside your Steam library.

## Using mods

Mods that change game files (EML, Kiln, Ember and similar) can stop the program from reading the game on the first start. If that happens:

1. Restore the original game files: in Steam, Enshrouded → Properties → Installed Files → **Verify integrity of game files**.
2. Start the program once and let it read the game.
3. Turn your mods back on.

The program keeps what it read, so this is needed only once per game version. If the first start fails, the window shows the reason, and the same text is written to `first-run.log` in `%LOCALAPPDATA%\local.enshrouded.editor`. Please attach this file when you report a problem.

## Safety notes

- Edit saves only when the game is closed. The program checks that the file did not change since you opened it.
- A backup is made before every write. You can restore one from the Backups page.
- Try new things on a spare character first.
- The trainer is for single-player only. Do not use it in multiplayer or on someone else's server.
- Use at your own risk.

## Game version support files

After a game patch, support for the new game version can come as a small signed file (`<steam build>.ens-support`) instead of a new exe. The program accepts only files signed with the keys in `crates/ens-support/keys/`. Published support files are in `support/`. How they are made: `support/README.md`.

## Build from source

You need:

- Windows 10/11, Rust (stable, MSVC toolchain) and Visual Studio Build Tools
- Node.js 20 or newer and npm

```
npm ci
npm run dist
```

`npm run dist` runs `tauri build` and then checks that no game materials and no private keys ended up inside the exe. The program is at `src-tauri/target/release/enshrouded-save-editor.exe`. It needs no game data to build: everything from the game is read at run time.

### Reference data for tests and development

The tests and the development mode (`npm run dev`, `npm run tauri dev`) use reference data made from the game files: `src/data/`, `src/assets/`, the trainer stack lists and the ground height map. They are not in this repository. Make them from your own installed game:

```
npm run patch -- "<path to Enshrouded>"
```

This runs the `ens` command-line tool (`crates/ens-cli`) and the scripts in `scripts/`. Game files are only read.

## Tests

With the reference data in place:

```
npx vitest run
cargo test --workspace
```

Useful extra checks:

```
npx tsc --noEmit -p .
npx tsx scripts/check-licenses.ts
cargo deny check licenses
```

## Project layout

- `src/` - React and TypeScript front end
  - `boot/` - first start: reading the game, progress window, cache
  - `core/` - save format, game data catalogue and rules (no UI)
  - `ui/` - pages and components (save editor, map, trainer)
  - `i18n/` - interface texts
- `src-tauri/` - Tauri 2 desktop shell (Rust commands, game data cache, window, configs, icons)
- `crates/` - Rust libraries
  - `ens-kfc` - game archive reader
  - `ens-reflect` - game type descriptions
  - `ens-save`, `ens-save-wasm` - save file container and editing core
  - `ens-live` - running-game access used by the trainer
  - `ens-support` - signed game version support files
  - `ens-assets`, `ens-pipeline`, `ens-cli` - reading and converting game data
- `scripts/` - data builders (shared with the program), build and release checks
- `support/` - published game version support files
- `test/` - Vitest tests and small test saves

## Licence

MIT. See [LICENSE](LICENSE). Third-party components are listed in [THIRD-PARTY.md](THIRD-PARTY.md).

## Disclaimer

This is a fan project. It is not affiliated with, endorsed by or sponsored by Keen Games. Enshrouded and all game data, names, icons, textures, fonts and texts belong to Keen Games.
