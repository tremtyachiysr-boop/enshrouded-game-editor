# Enshrouded Game Editor (Save Editor - Map - Trainer)

![Enshrouded Game Editor: character, skill tree and inventory](images/01-character-and-skills.png)

An unofficial save editor, world map and trainer for single-player [Enshrouded](https://store.steampowered.com/app/1203620/Enshrouded/) on Windows. One exe, no installer, no internet. The interface is in the same 15 languages as the game.

<details>
<summary><h2>Version history</h2></summary>

### 1.5

- The program is in the 15 languages of the game: English, Deutsch, Español, Français, Italiano, Polski, Português (Brasil), Türkçe, Русский, Українська, ไทย, 日本語, 简体中文, 繁體中文, 한국어. Choose the language in the list at the bottom left. Names of items, skills and places come from your game.
- All tabs and windows have one look: the same buttons, cards, text sizes and spacing.
- Long names under slots and on buttons are no longer cut off with "…". Point at a name with the mouse, and it moves to show the whole text.
- Inventory and chests: select several slots. **Ctrl+click** adds or removes a slot, **Shift+click** selects a row of slots. **Max stack**, **Duplicate** and **Delete** then work on all selected slots. Before it deletes several slots, the program asks you.
- Chests tab: **Ctrl+Z** and **Ctrl+Y** undo and redo your chest changes.
- Skills: a new **Undo** button. It does the same as Ctrl+Z.
- Character tab: the inventory has more room. A button at the bottom right of the skill tree switches to the old layout and back, and the program remembers your choice.
- Map: a new button opens the map on the whole program window. Press it again or press **Esc** to go back. Long region names are on two lines.
- Item window: 20% bigger. Type, rarity and tier are three lists in one row, and the buttons are always visible.
- Backups window: one switch for **Character** and **World**. After you restore a backup, the program tells you which file it restored. The first backup of each file is always kept.
- The map, your Flame Altars and the Backups window use the world you chose for the save. Before, they took the world with the same number as the character. The world list shows worlds from all save folders.
- A save file with the Windows "Read-only" mark: the program does not write it and shows a window with the reason.
- If the program cannot check whether the game is running, it does not write the save.
- If another program holds the save file for a moment, the program waits and tries again.
- Chests tab: if some chests could not be read, the tab says how many.
- Dye: the program writes only dyes that exist in the game.
- If one tab cannot be shown, the other tabs keep working.
- The program finds Steam in any folder: it takes the Steam folder from Windows.
- If the first start could not prepare a part of the game data, a window says which part and what it affects. It shows once for each new list.
- The smallest window size is 1280×720.
- Supports Steam build 27410447 (Hotfix #9, game version 1326332).

### 1.4.3

- Chests tab: a new gold button **Max stack** under each chest that you can change. It sets every stackable item in that chest to its max stack. Press **Save** to write it.
- Character: if you placed more than one marker of your own on the map, the editor shows the character name again. Before, it showed "?" instead of the name.
- Supports Steam build 27410447 (Hotfix #9, game version 1326332).

### 1.4.2

- Chests tab: a chest that you gave a name in the game now shows its items. Before, the editor skipped such a chest. Thanks to Bokkoors for the report!
- Chests tab: a chest with a name shows that name in the list, in the chest window and in search results, for example "Chest 3 · Wood".
- Trainer: new block **Workshops and crops**. **Instant production**: while it is on, production stations give the whole queue at once, as long as you have the materials. **Instant growth**: plants grow to ripe at once, or up to the growth limit if you set one. The game clock, day and night and world settings stay as they are.
- Trainer: the Take no damage switch is gone. Health still makes you immortal, and No fall damage still has its own switch.
- Trainer: the Player block has a fixed order. Left column: Health, Mana, Stamina, Focus. Right column: time in the Shroud, Oxygen, body temperature, Comfort.
- Trainer: the − and + buttons of multipliers (critical damage, damage, speed, experience) now change the value by a whole ×1. You can still type any value with one decimal place, for example ×2.5. Bow draw time still changes by 0.1.
- Supports Steam build 27410447 (Hotfix #9, game version 1326332). After a game update all functions work right away, as in 1.4.1.

### 1.4.1

- Supports the game update of 15 December (Hotfix #9, game version 1326332).
- After a game update all functions of the program work right away. The trainer no longer turns functions off on a new game version, and the program no longer shows "New game version".

### 1.4

- Recipes: Flame level of the world. A new World block on the Recipes tab shows it; change it with − and +. Recipes of a higher Flame level become available in the game. Your character's Flame steps change together with it.
- Map: new marker layers: Legendary Items, Epic Items and Bosses.
- Trainer: Health now makes you immortal.
- All tabs: rows, labels, buttons and cards look the same everywhere.

### 1.3.2

- Chests tab: choose the world, the same way you choose a save. If there is only one world in the save folder, it opens right away. "Open file" with a world file opens it as the world for the current character. The program remembers your choice.
- Trainer: Max stack now fills the first row of the backpack too.
- Recipes: the Unlock button and the Unlocked / Locked labels are the same size in every row.

### 1.3.1

- No more "Different game version" window after updating from an older version of the program.
- The About window shows one line: which Steam build and game version the program is made for.

### 1.3

- Trainer switches stay on when you die, teleport, travel or load. The trainer waits until your character is back and goes on by itself.
- Supports the game update of 9 December (Hotfix #8, game version 1321983).

### 1.2.1

- The trainer works with mods that change the running game. A window warns you, and you can turn it on at your own risk. Your saves are copied first.

### 1.2

- A character with the Fell Curse opens in full.
- Characters changed by mods (extra skill points, level above 50) can be saved.
- Backups work when Documents cannot be written to (OneDrive, Proton and similar).
- If a save has something unknown, the character still opens: level, skills and recipes can be changed, the unknown part is kept as it is.

### 1.1

- Dyed items are read correctly, and dye can be picked or removed in the item window.
- The program opens the save you used last time.
- Game files changed by mods no longer stop the first start. The reason of a failed first start is shown and written to first-run.log.

### 1.0

- Save Editor: level and experience, skill tree with skill sets, Shroud Roots and Elixir Wells, inventory and equipment, recipes, chests (change items, upgrade, enchant), backups.
- Map: points of interest with your progress, filters, fog of war, check lists, your position while the game runs, teleport.
- Trainer: hold health, mana, stamina and more; combat, inventory, experience and movement changes; time of day. Original values come back when you turn a function off or close the game.
- No game materials inside: on the first start the program reads them from your installed Enshrouded (about 2 minutes, once per game version) and keeps them on your computer.
- Support for new game versions can come as a small signed support file, without a new exe (About window, "Add support file").
- Supports Steam build 27093864 (game version 1317040).

</details>

---

## Quick start

Download from the [latest release](https://github.com/tremtyachiysr-boop/enshrouded-game-editor/releases/latest) or from [Nexus Mods](https://www.nexusmods.com/enshrouded/mods/491):

| File | What it is |
|---|---|
| `Enshrouded Game Editor.exe` | The program. One file. Put it in any folder and run it. |
| `Enshrouded Game Editor 1.5.zip` | The same exe with the README and the licence. |
| `SHA256.txt` | Check sums of both files. |

You need Windows 10 or 11 (64-bit) and Enshrouded installed on the same computer. The program installs nothing and downloads nothing.

---

## What it does

**Save Editor**

- **Character:** level and experience, skill points and the whole skill tree, Shroud Roots and Elixir Wells.
- **Skill sets:** save a skill tree, load it again or share it as a file.
- **Inventory and equipment:** add, change, duplicate and delete items; rarity, level, upgrades, gems and dye. Select several slots with Ctrl and Shift.
- **Recipes:** unlock recipes and change the Flame level of the world.
- **Chests:** change items, upgrade and enchant chests as in the game. A chest that you named in the game shows its name. **Max stack** sets every stack in a chest to the max.
- **Backups:** the program copies the save before every write. You restore a copy in the **Backups** window.

**Map**

- The world map with your progress, the fog of war and your Flame Altars.
- Marker layers: Legendary Items, Epic Items, Bosses, Shroud Roots, Elixir Wells and more.
- While the game runs, the map shows where your character is.
- With the trainer on, you teleport to a point on the map or to a Flame Spire platform.

**Trainer** (single-player only)

- Holds health, mana, stamina and other values.
- Changes damage, experience and movement, and sets the time of day.
- Workshops finish their whole queue at once, and crops grow to ripe at once.
- When you switch a function off or close the game, the original values come back.

---

## Getting started

1. **Close Enshrouded.** The Save Editor changes saves only while the game is closed.
2. **Run the exe.** On the first start the program finds your game and reads item data, texts, icons and the map from it. This takes about 2 minutes, once per game version.
3. **Choose a save.** Steam saves and local saves are in one list. Next time the program opens the save you used last.
4. **Make a small change first.** For example, add one item. Use a spare character for bigger changes.
5. **Press Save.** The program copies the old file to the backups and then writes the new one.
6. **Start the game** and look at the result.

For the trainer and the live map: start the game, load your world, then choose **Trainer** at the top of the program.

---

<details>
<summary><h2>Screenshots</h2></summary>

![Character, skill tree and inventory](images/01-character-and-skills.png)
![Attributes](images/02-attributes.png)
![Chests: several slots selected](images/03-chests.png)
![World map and progress](images/04-world-map.png)
![Item window](images/05-item-editor.png)
![Recipes and the Flame level](images/06-recipes.png)
![Map on the whole window](images/10-map-full-window.png)
![The 15 languages of the game](images/11-languages.png)

</details>

---

## If something goes wrong

| What you see | What to do |
|---|---|
| The first start stops with an error | The window shows the reason. The same text is in `first-run.log` in `%LOCALAPPDATA%\local.enshrouded.editor`. If you use mods that change game files, follow the steps under **Using mods**. |
| The program does not find the game | Choose the Enshrouded folder inside your Steam library when the program asks for it. |
| The **Save** button is off | The game is running. Close the game and save again. |
| A change looks wrong in the game | Close the game, open **Backups** and restore the copy made before that change. |

### Using mods

Mods that change game files (EML, Kiln, Ember and similar) can stop the first start.

1. In Steam: Enshrouded → Properties → Installed Files → **Verify integrity of game files**.
2. Start the program once and let it read the game.
3. Turn your mods back on.

You do this once per game version. The program keeps what it read.

---

## Compatibility

| | |
|---|---|
| **Game** | Enshrouded on Steam, build 27410447 (Hotfix #9, game version 1326332). After a game update all functions stay on. |
| **System** | Windows 10 or 11, 64-bit, with Microsoft Edge WebView2 Runtime (current Windows has it). |
| **Languages** | The 15 languages of the game. |
| **Linux (Steam Proton)** | Not officially supported. Players run the program with Proton: install the Microsoft WebView2 runtime into the program's own Proton prefix. |
| **Multiplayer** | The trainer and teleport are for single-player only. Do not use them in multiplayer or on someone else's server. |

---

## Report a problem

Open an [issue](https://github.com/tremtyachiysr-boop/enshrouded-game-editor/issues) and write:

- the version of the program (**About** window) and the Steam build of the game;
- what you did and what you saw;
- the file `first-run.log`, if the problem is on the first start;
- the save file, if a character or a world does not open.

---

## Safety notes

- Edit saves only when the game is closed. The program checks that the file did not change since you opened it.
- A backup is made before every write.
- Try new things on a spare character first.
- Use the program at your own risk.

## No game materials inside

The program and this repository contain no game materials. The program reads item data, texts, icons, interface pictures, fonts and the map from your installed Enshrouded and keeps them only on your computer, in `%LOCALAPPDATA%\local.enshrouded.editor\game-assets`. Game files are only read, never changed.

<details>
<summary><h2>For developers</h2></summary>

### Game version support files

After a game patch, support for the new game version can come as a small signed file (`<steam build>.ens-support`) instead of a new exe. The program accepts only files signed with the keys in `crates/ens-support/keys/`. Published support files are in `support/`. How they are made: `support/README.md`.

### Build from source

You need:

- Windows 10/11, Rust (stable, MSVC toolchain) and Visual Studio Build Tools
- Node.js 20 or newer and npm

```
npm ci
npm run dist
```

`npm run dist` runs `tauri build` and then checks that no game materials and no private keys ended up inside the exe. The program is at `src-tauri/target/release/enshrouded-save-editor.exe`. It needs no game data to build: everything from the game is read at run time.

#### Reference data for tests and development

The tests and the development mode (`npm run dev`, `npm run tauri dev`) use reference data made from the game files: `src/data/`, `src/assets/`, the trainer stack lists and the ground height map. They are not in this repository. Make them from your own installed game:

```
npm run patch -- "<path to Enshrouded>"
```

This runs the `ens` command-line tool (`crates/ens-cli`) and the scripts in `scripts/`. Game files are only read.

### Tests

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

### Project layout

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

</details>

## Licence

MIT. See [LICENSE](LICENSE). Third-party components are listed in [THIRD-PARTY.md](THIRD-PARTY.md).

## Disclaimer

This is a fan project. It is not affiliated with, endorsed by or sponsored by Keen Games. Enshrouded and all game data, names, icons, textures, fonts and texts belong to Keen Games.
