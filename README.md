# Enshrouded Game Editor (Save Editor - Map - Minimap - Trainer)

![Enshrouded Game Editor: character, skill tree, quick access and inventory](images/01-character-and-skills.png)

<table><tr>
<td align="center" width="50%"><a href="#map"><img src="images/04-world-map.png" alt="World map" width="400"></a><br>World map</td>
<td align="center" width="50%"><a href="#minimap"><img src="images/preview-minimap-in-game.png" alt="Minimap on top of the game" width="400"></a><br>Minimap on top of the game</td>
</tr></table>

An unofficial save editor, world map with a minimap on top of the game, and trainer for single-player [Enshrouded](https://store.steampowered.com/app/1203620/Enshrouded/) on Windows. One exe, no installer, no internet. The interface is in the same 15 languages as the game.

**[Download the latest release](https://github.com/tremtyachiysr-boop/enshrouded-game-editor/releases/latest)** · [Nexus Mods](https://www.nexusmods.com/enshrouded/mods/491)

[Quick start](#quick-start) · [Character tab](#character-tab) · [Map](#map) · [Minimap](#minimap) · [Trainer](#trainer) · [Backups](#backups) · [If something goes wrong](#if-something-goes-wrong) · [Compatibility](#compatibility)

<details>
<summary><h2>Version history</h2></summary>

### 1.5.7

- **Minimap.** A round map on top of all windows, also on top of the game. Your character is in the center, north is at the top, and the map with your markers and Flame Altars moves around you. Show and hide it with **Ctrl+Shift+M** while **Online** is on in the Map. The mouse goes through the minimap to the game.
- Minimap settings are under the gear button at the bottom right of the map: key combination, zoom, size, transparency, screen corner and offsets.
- The minimap was tested on the author's PC only: Windows 11 Pro 26H2, build 26300.10253. No FPS drops were found. It stays on top of the game in full-screen mode, and its arrow points the same way as the game's compass.
- The Map works without the Trainer. **Online** turns on while the game is running, and **Teleport here** works without **Activate**. Before the first teleport the program copies your saves.
- If the game is modified, the Map shows the red note "Warning. The game is modified." Teleport still works, at your own risk.
- Item picker: the search finds an item or a set by its name in any of the 15 languages of the game. The list shows names only in the language of the program.
- Map: when the game is running and no save is open, a note says that fog of war and progress come from the save and that the program is started before the game.
- Supports Steam build 27410447 (Hotfix #9, game version 1326332).

### 1.5.6

- Item picker: open the **Rarity** or **Tier** list and turn on several items at once. Right-click an item to keep only that one. Tiers: T1…T7 and **No tier**.
- Item picker: an item that can be made in several rarities has an icon for each rarity, with a frame in the colour of that rarity. The icon you click sets the rarity of the new item. Sets are shown for each rarity you turn on.
- **Add several**: each item gets the rarity of the icon you clicked.
- The lists in the item windows (**Type**, **Rarity**, **Gem**, **Dye**) look like the other lists of the program.
- The **Save** window shows the change of the Flame level.
- Lower the Flame level and raise it again, or turn a source of skill points off and on: the entries keep their values and their order from the save.
- Chests tab: when you choose another world, your character changes and Ctrl+Z stay. If the world you leave has unsaved changes, the program asks first.
- **Continue without saving** when you open another save: the character is read again from the file.
- Item picker: the window stays in place when nothing matches the filters, and an open list stays at its button.
- Recipes: the Flame level changes with the **−** and **+** buttons only.
- Character tab: on a wide window the tab is as wide as the other tabs and stands in the middle. **Quick access** shows both pages in one row.
- Character tab: the page buttons next to **Quick access** stand in line with the slots.
- Saves made with mods: an entry that a mod wrote twice keeps all its copies when you change the Flame level, recipes or sources of skill points.
- Supports Steam build 27410447 (Hotfix #9, game version 1326332).

### 1.5.5

- Saves made with mods: the program checks only what you change. Values that a mod left in the save stay as they are.
- Chests tab: chests that a mod made bigger are shown with all their slots.
- When the program does not write a save, a window says why. The **Copy** button copies the details, so you can paste them into a report.
- The **Save** button checks the same things as the write itself: the game and, for a world, the dedicated server.
- Map: a new **Reveal entire map** button removes the character's fog of war from the whole map. It is written when you save, and until then Ctrl+Z undoes it.
- Trainer: new **Instant catch** for fishing.
- Trainer: when the game is modified, a red note next to **Activate** says so. The program makes a copy of the saves itself before the trainer turns on.
- Backups window: it shows the character name and the world name. You can choose another character or world right in the window.
- If saving the character and the world did not finish, the next start offers to restore both files from the backup.
- Item window: **Tools** now has the building tools and the watering can.
- Frames of blocks are filled with the block background.
- Supports Steam build 27410447 (Hotfix #9, game version 1326332).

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
| `Enshrouded Game Editor 1.5.7.zip` | The same exe with the README and the licence. |
| `SHA256.txt` | Check sums of both files. |

You need Windows 10 or 11 (64-bit) and Enshrouded installed on the same computer. The program installs nothing and downloads nothing.

The program has three parts. You switch between them with the three blocks at the top of the window:

| Part | What you do there | When it works |
|---|---|---|
| **Save Editor** | Change the character, skills, items, recipes and chests in a save file. | While the game is closed. |
| **Map** | See the world map, your progress and your Flame Altars. The minimap shows the same map on top of the game. | Always. Your position, the minimap and teleport need the running game. |
| **Trainer** | Change values in the running game. | While the game is running. Single-player only. |

---

## First steps

1. **Close Enshrouded.** The Save Editor writes saves only while the game is closed.
2. **Run the exe.** On the first start the program finds your game and reads item data, texts, icons and the map from it. This takes about 2 minutes, once per game version.
3. **Read the start page.** It lists what each part does. Tick **Don't show again** to skip this page next time.
4. **Click Save Editor** at the top. The program opens the first save it finds. Next time it opens the save you used last.
5. **Choose another save if you need to.** Click the button with the character name at the top left. The **Choose a save** window lists Steam saves and local saves together. **Open file** opens a save from any folder.

   ![Choose a save](images/ui-choose-save.png)

6. **Make a small change first.** For example, click an empty inventory slot and add one item.
7. **Click Save** at the top right. A window lists what will change. Click **Save** in that window. The program copies the old file to the backups and then writes the new one.

   ![Save changes?](images/ui-save-confirm.png)

8. **Start the game** and look at the result.

For the trainer and for your position on the map: start the game, load your world, then click **Trainer** or **Map** at the top of the program.

---

## Top bar

![Top bar](images/ui-header.png)

| Element | What it does |
|---|---|
| **Save Editor** | Opens the save editor with its four tabs: Character, Attributes, Recipes, Chests. While the game is running this block is off. |
| **Map** | Opens the world map. |
| **Trainer** | Opens the trainer. While the game is closed this block is off. Point at it to see why. |
| **Backups** | Opens the list of backup copies of the open save. |
| **Save** | Writes all your changes to the save files. It is gold when there are changes to write. |
| Line under **Save** | Says why **Save** is off: *No changes*, *Close Enshrouded to save*, *The skill tree has errors*. |

**Backups** and **Save** are shown only in the Save Editor.

### Bottom bar

![Bottom bar](images/ui-status-bar.png)

| Element | What it does |
|---|---|
| Language button (left) | Opens the list of the 15 languages. |
| Message next to it | The result of the last save and where the backup is. |
| **Trainer off / Trainer active** (centre) | Shows whether the trainer is on and how many functions it holds. |
| **About** with the version (right) | Opens the About window: program version and the game version the program is made for. |

---

## Mouse and keys

| Action | What it does |
|---|---|
| **Ctrl + Z** | Undoes the last change. On the Chests tab it undoes chest changes. |
| **Ctrl + Y** or **Ctrl + Shift + Z** | Brings the undone change back. |
| **Esc** | Closes the open window or menu. Collapses the skill tree or the map from the whole window. |
| **Enter** in a number field | Applies the number you typed. |
| **Click** on a slot | Filled slot: opens the Item window. Empty slot: opens the item list. |
| **Right-click** on a slot | Opens the slot menu. |
| **Ctrl + click** on a slot | Adds the slot to the selection or removes it. |
| **Shift + click** on a slot | Selects all slots from the last clicked one to this one. |
| **Drag** an item | Moves it to another slot. |
| **Click** on a skill | Buys the skill or adds one level. |
| **Right-click** on a skill | Removes one level. |
| **Mouse wheel** on the skill tree or the map | Zooms in and out. |
| **Double-click** on the map | Zooms in. With **Shift**: zooms out. |
| **Right-click** on the map | Opens **Teleport here** (**Online** must be on). |
| **Ctrl + Shift + M** | Shows and hides the minimap while **Online** is on. Works in the game too. You can choose another combination in the minimap settings. |

Undo works until you click **Save**.

---

## Character tab

The first tab of the Save Editor. Left column: save and equipment. Middle: skill tree, quick access and inventory. Right column: level, skill points, Shroud Roots and Elixir Wells.

### Skill tree

![Skill tree on the whole window](images/ui-skill-tree.png)

- **Click** a skill to buy it. A skill with levels (0/3) gets one more level with each click.
- **Right-click** a skill to remove one level.
- **Drag** the tree with the mouse to move it. **Mouse wheel** zooms.
- When the program refuses a click, a short note next to the skill says why: *Not enough points*, *Not connected to owned nodes*, *Would break the tree: other nodes hang on this one*.
- A small green mark with **+1** or **+2** next to a skill is a bonus from the equipment the character wears.

Point at a skill to read its name, its level and what it gives:

![Skill hint](images/ui-skill-tooltip.png)

Three buttons sit in the corners of the tree:

![Skill tree buttons and the Skill sets menu](images/ui-skill-sets-menu.png)

| Button | What it does |
|---|---|
| Top left, triangle | Opens the **Skill sets** menu. |
| Top right, corners | Opens the tree on the whole program window. Click it again or press **Esc** to go back. |
| Bottom right, arrow | Makes the tree taller and the inventory shorter, and back. The program remembers your choice. |

**Skill sets** keep whole trees so that you switch builds in two clicks:

| Menu line | What it does |
|---|---|
| **Save tree as a set** | Saves the current tree under a name you type. |
| **Load a set** | Replaces the character's tree with a saved set. The window shows how many points the set needs and how many you have. **Undo** brings the old tree back. |
| **Rename or delete** | Changes the name of a set or deletes it. |
| **Save to file** | Writes a set to a file that you give to a friend. |
| **Open from file** | Adds a set from such a file to your list. |

The list of sets is one for all characters.

### Progress

<table><tr><td valign="top" width="320">

<img src="images/ui-progress.png" alt="Progress block" width="300">

</td><td valign="top">

| Element | What it does |
|---|---|
| Level with **−** and **+** | Changes the character level. Click the number to type a level. |
| Bar and **Experience points** | Experience on the way to the next level. |
| **Available** / **Spent** | Skill points that are free and skill points in the tree. |
| **Remove extra skills** | Removes skills that you do not have enough points for and fixes errors in the tree. Nothing else changes. |
| **Reset all skills** | Removes all skills and frees the points. The program asks first. |
| **Undo** | Undoes the last change. The same as **Ctrl + Z**. |
| List at the bottom | Constitution, Spirit, Endurance, Strength, Dexterity and Intelligence that the tree gives. |

When more points are spent than the character has, a red **+N over** mark appears and **Save** is off until you remove skills or add points.

</td></tr></table>

### Shroud Roots and Elixir Wells

<table><tr><td valign="top" width="320">

<img src="images/ui-roots-wells.png" alt="Shroud Roots and Wells block" width="300">

</td><td valign="top">

Each Shroud Root gives 1 skill point and each Elixir Well gives 3.

| Switch | What it does |
|---|---|
| **All Shroud Roots** | On: marks every Root as done and adds the points. Off: puts the Roots back as they were in the save. |
| **All Elixir Wells** | The same for the Wells. |

The text under each switch says how many you found and how many points the switch adds.

Roots and Wells that you turn on count as done in the game, and Steam gives the achievements for them. Steam achievements cannot be taken back.

</td></tr></table>

### Equipment

<table><tr><td valign="top" width="320">

<img src="images/ui-equipment.png" alt="Save button and equipment" width="300">

</td><td valign="top">

The button at the top shows the open save and its source: Steam, local or file. Click it to choose another save.

Below it are the equipment slots:

- **Armor:** head, chest, arms, legs, feet and shield.
- **Accessories:** two rings.
- **Gear:** grappling hook, glider and backpack.
- **Appearance:** the five look-only slots. Click the title to fold this row.

**Click** a filled slot to open the Item window. There, **Unequip** moves the item to the first free inventory slot and **Replace** opens the list of items that fit this slot.

**Click** an empty slot to choose an item for it. The list shows only items that fit: helmets for the head, rings for a ring slot.

**Drag** an item between the equipment and the inventory to put it on or take it off.

</td></tr></table>

### Quick access and inventory

![Quick access and inventory](images/ui-inventory.png)

**Quick access** is the game's action bar: two pages of 8 slots. On a narrow window the two small buttons on the right switch the page.

**Inventory** shows the 24 slots of the character and the slots of the backpack that the character wears. The number at the top right is filled slots out of all slots.

- **Click** an item: the Item window opens.
- **Click** an empty slot: the item list opens.
- **Drag** an item to an empty slot to move it, to another item to swap them, or to the same stackable item to join the stacks.
- **Point** at an item to read what it does.

<img src="images/ui-item-tooltip.png" alt="Item hint" width="330">

**Right-click** opens the slot menu. It works in quick access, in the inventory and in chests.

<img src="images/ui-cell-menu.png" alt="Menu of a slot with an item" height="190"> <img src="images/ui-cell-menu-empty.png" alt="Menu of an empty slot" height="190">

| Menu line | What it does |
|---|---|
| **Add** | Empty slot. Opens the item list. |
| **Add several** | Empty slot. You tick many items and add them all at once. |
| **Copy** | Remembers the item. |
| **Paste** | Empty slot. Puts the copied item here. |
| **Duplicate** | Puts a full stack of the item into the first free slot. |
| **Max stack** | Fills the stack. |
| **Delete** | Removes the item at once, without a question. **Ctrl + Z** brings it back. |

---

## Item window

Click any item in the equipment, quick access, inventory or a chest.

![Item window](images/ui-item-window.png)

The left side shows the item as the game describes it. It changes at once when you change a field on the right.

The window shows only the fields that this item has:

| Field | What it does |
|---|---|
| **Quantity** | Size of the stack. **Max** sets the full stack. |
| **Rarity** | Common, Uncommon, Rare, Epic or Legendary. Rarities that the game does not give to this item are grey. |
| **Level** | Item level. The line below shows the base level, the upgrades and the cap. |
| **Upgrades** | Number of upgrades. Each upgrade unlocks the next line in the list on the left. |
| **Durability** | Current durability. **Repair** sets it to full. |
| **Liquid** | Shown for items that hold a liquid. **Refill** fills it. |
| **Gem** and **Gem level** | The gem in the weapon. **None** takes it out. |
| **Dye** | The colour of an armour piece. **No dye** removes it. |

| Button | What it does |
|---|---|
| **Duplicate** | Puts a copy into the first free slot. |
| **Unequip** / **Replace** | Shown for equipment instead of **Duplicate**. |
| **Delete** | Removes the item at once. **Ctrl + Z** brings it back. |
| **Done** | Closes the window. Changes are already applied. |

## Item list

Click an empty slot, or choose **Add** in the slot menu.

![Choose an item](images/ui-item-picker.png)

| Element | What it does |
|---|---|
| Search field | Type a part of the name in any of the 15 languages of the game. The list shows matching items, with names in the language of the program. |
| **Type** | Weapons, Equipment, Sets, Ammo, Supplies, Tools, Materials, Building, Furniture & Decor, Farm, Collections, Miscellaneous. |
| **Rarity** | Open the list and turn on one or several rarities. Right-click a rarity to keep only that one. |
| **Tier** | Open the list and turn on one or several tiers: T1…T7 and **No tier**. Right-click a tier to keep only that one. |
| Item icon | An item that can be made in several rarities has an icon for each rarity, with a frame in the colour of that rarity. The icon you click sets the rarity of the new item. |
| Item with a number in the corner | The item has several variants. Click it to see them and choose one. |
| **Quantity** | Shown for stackable items. |
| **Add** | Puts the chosen item into the slot. |

Point at an item in the list to read what it does.

With **Type: Sets** the list shows armour sets. **Add set** puts all pieces of a set into free inventory slots.

**Add several** in the slot menu opens the same list with ticks. Click items to tick them, then click **Add: N**. Stackable items come as full stacks. The line at the bottom shows how many you ticked and how many free slots there are.

![Pick several items](images/ui-pick-several.png)

---

## Selecting several slots

It works in the inventory and in chests, the same way as in Windows.

![Several slots selected in the inventory](images/ui-multi-select.png)

1. **Ctrl + click** an item to add it to the selection. **Ctrl + click** it again to remove it.
2. **Shift + click** selects every item from the last clicked slot to this one.
3. Selected slots get a frame and a tick. A bar with buttons appears above the slots when two or more are selected.

| Button | What it does |
|---|---|
| **Max stack** | Fills every selected stack. |
| **Duplicate** | Puts a full-stack copy of every selected item into free slots. If there are not enough free slots, the button is off and a line says how many are needed. |
| **Delete** | Removes all selected items. The program asks first. |
| **Clear selection** | Removes the ticks. The items stay. |

![Delete items](images/ui-delete-confirm.png)

---

## Attributes tab

![Attributes tab](images/ui-attributes.png)

This tab shows the final numbers of the character, counted from the level, the skill tree and the equipment in the save. Nothing here is changed by hand: change the level, skills or items on the Character tab and the numbers follow.

- **Left:** character level and experience, Flame level, health, mana, stamina, damage bonuses, oxygen and the Shroud values.
- **Right:** three pages. **Primary** has the six attributes, regeneration and other values. **Damage** has damage by type. **Protection** has armour and resistances.

---

## Recipes tab

![Recipes tab](images/ui-recipes.png)

**Left side**

| Element | What it does |
|---|---|
| **World** | The world whose recipes you see. |
| **Unlocked / Locked / Need Flame** | How many recipes are in each state. |
| **Flame level** with **−** and **+** | Changes the Flame level of the world. Recipes of a higher Flame level become available in the game. |
| **Unlock all recipes** | Unlocks every locked recipe. The program asks first and shows the count. |
| **Forget all recipes** | Locks the recipes again. Starting recipes and recipes from the story and the settlers stay. |
| List of stations | Shows the recipes of one station. The numbers are unlocked recipes out of all. |

**Right side**

| Element | What it does |
|---|---|
| Search field | Finds a recipe by item, ingredient or station. |
| **All / Unlocked / Need Flame / Locked** | Shows recipes in one state. |
| Recipe row | The result, the station and the ingredients with amounts. Point at an icon to read about the item. |
| **Unlock** | Unlocks this recipe. |
| **Unlocked**, **Needs Flame level N** | The state of the recipe. These are labels, not buttons. |
| **Unlock all at this station** | Shown when you choose one station. |

![Unlock recipes?](images/ui-recipes-unlock-confirm.png)

Recipes are kept in the character file and in the world file. **Save** writes both and makes a backup of both.

---

## Chests tab

![Chests tab](images/ui-chests.png)

**Left side**

| Element | What it does |
|---|---|
| **World** | The world whose chests you see. Click it to choose another world. |
| **New world name** | Type a new name for the world. |
| **Find item** | Searches all chests of the world. |
| List of chests | Click a chest to open it. The numbers are filled slots out of all slots. A chest that you named in the game shows that name. |

**Choosing the world.** A world in the game has its own number, and it is not tied to the character. If the save folder has one world, the program opens it. If there are several, click **World** and choose one. The program remembers the world for this character. The Map, the Recipes tab and the Backups window use the same world.

![Choose a world](images/ui-choose-world.png)

**Right side.** A chest works like the inventory: click, right-click, drag, Ctrl and Shift do the same things.

![A chest with several slots selected](images/ui-chest-multi-select.png)

| Element | What it does |
|---|---|
| **+** slot after the last slot | Upgrades the chest to the next size. Point at it to see how many slots the chest gets. Shown for chests that the game lets you upgrade. |
| **Enchant** | Turns a plain chest into a magic chest. The items stay. Shown for plain chests. |
| **Max stack** (gold, under the chest) | Fills every stack in this chest. |
| **View only** | The program shows this chest and does not change it. Point at the label to read why. |

**Find item** shows every chest and slot where the item is, with the amount. Click a line to open that chest.

![Search in all chests](images/ui-chest-search.png)

Chest changes are written by the same **Save** button at the top. **Discard changes** on the left drops all chest changes that are not saved yet.

---

## Map

![Map](images/ui-map.png)

The map shows the places of the game world and what your character has done there. It reads the save and changes nothing in it. While the map is open and the game saves, the map reads the save again and shows the new progress.

Fog of war and progress come from your save. Start the program before the game: then the save opens, and the map follows it while you play. If the game is already running when you start the program, the save does not open, and the map shows no fog and no progress.

**Moving around**

- **Drag** the map to move it. **Mouse wheel** zooms. **Double-click** zooms in, **Shift + double-click** zooms out.
- **Point** at a marker to read the region, the place and its state: *Completed*, *Found* or *Not found*. A place that gives skill points shows how many.

![Marker hint](images/ui-map-tooltip.png)

**Buttons at the top right of the map**

<table><tr><td valign="top" width="80">

<img src="images/ui-map-tools.png" alt="Map buttons" width="60">

</td><td valign="top">

| Button | What it does |
|---|---|
| **+** | Zooms in. |
| **−** | Zooms out. |
| Square with a dot | Shows the whole map. |
| Corners | Opens the map on the whole program window. Click it again or press **Esc** to go back. |
| Cloud | Turns the fog of war on and off. With the fog on, places you have not discovered are dimmed. |

</td></tr></table>

**Left side**

| | |
|---|---|
| <img src="images/ui-map-markers.png" alt="Online switch and marker list" width="300"> | <img src="images/ui-map-display.png" alt="Display switches" width="300"> |

| Element | What it does |
|---|---|
| Save button | The save whose progress the map shows. |
| **Online** | While the game runs, shows where your character is. It can be turned on only while the game is running; the Trainer is not needed. Turn it on again after each start of the program. |
| **Reveal entire map** | Removes the character's fog of war from the whole map. It is written when you click **Save**, and until then Ctrl+Z undoes it. |
| **Found / Completed** | Your progress for the markers that are on. |
| **Show all / Hide all** | Turns all marker groups on or off. |
| Marker groups | Click a group to show or hide it. The numbers are found places out of all. Among the groups: Shroud Roots, Elixir Wells, Dungeons, Settlements, Enemy Camps, Collections, Legendary Items, Epic Items, Bosses and Place Names. |
| **Region names**, **Region borders** | Shows or hides them on the map. |
| **Hide completed** | Hides places that are done. |
| **Discovered places only** | Shows only places you have found. |
| **Not found yet only** | Shows only places you have not found. |

**Map on the whole window.** The filter is hidden. The button at the top left of the map opens it, and it stays on the left.

![Map on the whole window with the filter open](images/ui-map-full-window.png)

**Teleport.** Start the game, load your world and turn **Online** on. The Trainer is not needed. Then **right-click** a point on the map and click **Teleport here**. A right-click next to an Ancient Spire or your Flame Altar lands the character on its platform. Before the first teleport the program copies your saves. If a mod or another program has already changed the running game, the map shows the red note "Warning. The game is modified." Teleport still works, and you use it at your own risk.

![Map with the Online switch on: the character's position and the Teleport here menu](images/ui-map-teleport.png)

### Minimap

<table><tr><td valign="top" width="380">

<img src="images/ui-minimap.png" alt="Minimap" width="360">

</td><td valign="top">

The minimap is a round map on top of all windows, also on top of the game. Your character is in the center, and the arrow shows where the character looks. North is always at the top. The map with your markers and your Flame Altars moves around the character. The mouse goes through the minimap to the game.

1. Start the game and load your world.
2. Open the **Map** and turn **Online** on. Wait for "Connected".
3. Press **Ctrl + Shift + M**. The minimap appears at the top right of the screen. Press it again to hide it.
4. Turn **Online** off and the minimap hides.

The minimap was tested on the author's PC only: Windows 11 Pro 26H2, build 26300.10253. No FPS drops were found. It stays on top of the game in full-screen mode, and its arrow points the same way as the game's compass.

</td></tr></table>

![The minimap on top of the game](images/ui-minimap-in-game.png)

**Minimap settings.** Click the gear button at the bottom right of the map.

<table><tr><td valign="top" width="300">

<img src="images/ui-minimap-settings.png" alt="Minimap settings" width="280">

</td><td valign="top">

| Setting | What it does |
|---|---|
| **Show and hide** | The key combination. Click it and press a new one; **Esc** cancels. Ctrl or Alt is required; F1–F12 work without them. If another program uses the combination, the panel says so. |
| **Zoom, m** | How many metres of the world the minimap shows. |
| **Size** | The size of the minimap on the screen. |
| **Transparency, %** | How much of the game shows through the minimap. |
| **Screen position** | A corner of the main monitor, and the horizontal and vertical offsets from it. |

</td></tr></table>

---

## Trainer

The trainer changes values in the running game. It is for single-player. Start the game, load your world and click **Trainer** at the top.

![Trainer: connection, player, workshops and combat](images/12-trainer.png)

![Trainer: combat, inventory, experience, movement and time of day](images/ui-trainer-more.png)

**Connection & safety**

| Element | What it does |
|---|---|
| **Game is running / Game is not running** | Shows whether the program sees the game. |
| **Activate** | Turns the trainer on. Before the first activation the program copies your saves. All other switches work only while **Activate** is on. |

If a mod or another program has already changed the running game, a red note next to **Activate** says so: "Warning. The game is modified." The trainer still turns on, and you use it at your own risk.

**Player**

| Switch | What it does while it is on |
|---|---|
| **Health** | Keeps health full. The character does not die. |
| **Mana**, **Stamina** | Keeps them full. |
| **Unlimited focus** | Keeps focus full. |
| **Time in the Shroud** | Keeps the Shroud timer full. |
| **Oxygen** | Keeps oxygen full under water. |
| **Body Heat** | Keeps body heat full in the cold. |
| **Comfort (level)** | Holds the comfort level that you set, from 0 to 255. |

**Workshops and crops**

| Switch | What it does while it is on |
|---|---|
| **Instant production** | Production stations finish the whole queue at once, as long as you have the materials. |
| **Instant growth** | Plants grow to ripe at once, or up to the growth limit if you set one. |
| **Instant catch** | When a fish is on the hook, the fight with it ends after the first pull. |

The game clock, day and night and the world settings stay as they are.

**Combat**

| Row | What it does |
|---|---|
| **Critical Strike Chance** | Holds the chance you set, from 0% to 75%. |
| **Critical Strike Damage** | Multiplies it, from ×1 to ×50. |
| **Melee Damage**, **Ranged & Dagger Damage**, **Magic Damage** | Multiplies the damage, from ×0.1 to ×50. |
| **Bow draw time (multiplier)** | From ×0.1 to ×1. ×0.5 draws the bow twice as fast. |

**Inventory**

| Row | What it does |
|---|---|
| **Unlimited durability** | Items do not lose durability. |
| **Max stack** → **Apply** | Fills every stack in the bag once. |

**Experience & level**

| Row | What it does |
|---|---|
| **Level**, **Experience** | Show the values from the game. |
| **Add experience** → **Apply** | Adds the number you typed, once. It stops just below the next level; the game gives the level with the next experience you earn. |
| **Experience multiplier** | Multiplies the experience you earn, from ×1 to ×10. |

**Movement**

| Row | What it does |
|---|---|
| **No fall damage** | Falls do not hurt. |
| **Unlimited gliding** | Glide with no time limit. |
| Speed row | Multiplies the movement speed, from ×1 to ×3. |

**World**

| Row | What it does |
|---|---|
| **Time of day** | **Dawn**, **Morning**, **Noon**, **Evening**, **Night**. One click moves the game clock forward to that time. |

**How the rows work**

- A row with a number has **−** and **+** and a switch. Set the number, then turn the switch on. You can also type a number, for example ×2.5.
- Switches stay on when the character dies, teleports or loads another place.
- When you turn a switch off or close the game, the game's own value comes back.
- The centre of the bottom bar shows **Trainer active** and the number of functions that are on.
- If the trainer turns a function off by itself, a window says which one and why.

---

## Backups

The program copies a save file before every write. Click **Backups** at the top of the Save Editor to see the copies.

![Backups window](images/ui-backups.png)

| Element | What it does |
|---|---|
| **Character / World** switch | Shows the copies of the character file or of the world file. |
| Save button under the switch | Shows the character name or the world name. Click it to choose another character or world. This does not change the save open in the program. |
| Row | Date and time, who made the copy and its size. **Editor backup** is made by the program before a write. **Game backup** is made by the game when it saves. |
| **Restore** | Puts this copy in place of the current file. The program asks first and copies the current file too. It is off while the game is running. |
| **Open folder** | Opens the folder with the copies in Windows Explorer. |

![Restore from a backup](images/ui-backups-restore-confirm.png)

After a restore a window says which file was restored and from which copy.

The copies are in `Documents\Enshrouded-Backups\enshrouded-editor`. For each save file the program keeps the very first copy and the 50 newest ones.

---

## Languages

<table><tr><td valign="top" width="240">

<img src="images/ui-languages.png" alt="Language list" width="220">

</td><td valign="top">

Click the button at the bottom left and choose one of the 15 languages of the game: English, Deutsch, Español, Français, Italiano, Polski, Português (Brasil), Türkçe, Русский, Українська, ไทย, 日本語, 简体中文, 繁體中文, 한국어.

The program starts in English and remembers your choice. Names of items, skills, recipes and places come from your game, so they read the same as in the game.

</td></tr></table>

---

## About window

Click **About** at the bottom right.

<img src="images/ui-about.png" alt="About window" width="560">

It shows the program version and the Steam build and game version the program is made for. Write these two lines in a bug report.

---

<details>
<summary><h2>Screenshots</h2></summary>

![Character, skill tree and inventory](images/01-character-and-skills.png)
![Minimap](images/ui-minimap.png)
![Attributes](images/02-attributes.png)
![Chests: several slots selected](images/03-chests.png)
![World map and progress](images/04-world-map.png)
![Item window](images/05-item-editor.png)
![Recipes and the Flame level](images/06-recipes.png)
![Map on the whole window](images/10-map-full-window.png)
![The 15 languages of the game](images/11-languages.png)
![Trainer](images/12-trainer.png)

</details>

---

## If something goes wrong

| What you see | What to do |
|---|---|
| The first start stops with an error | The window shows the reason. The same text is in `first-run.log` in `%LOCALAPPDATA%\local.enshrouded.editor`. If you use mods that change game files, follow the steps under **Using mods**. |
| The program does not find the game | Click **Choose folder** and choose the Enshrouded folder inside your Steam library. It is the folder with `enshrouded.exe`. |
| **Save Editor** at the top is off | The game is running. Close the game. |
| **Trainer** at the top is off | The game is closed. Start the game and load your world. |
| **Save** is off, the line under it says *Close Enshrouded to save* | The game is running. Close the game and click **Save**. |
| **Save** is off, the line under it says *The skill tree has errors* | More skill points are spent than the character has. Click **Remove extra skills** or add points. |
| A window says the save was not written | The window says why. If you cannot remove the reason yourself, click **Copy** and paste the details into a report. |
| A window says the save file is marked read-only | In Windows, open the properties of the save file, clear **Read-only** and click **Save** again. |
| The Chests tab asks to choose a world | Click **World** and choose your world. |
| A change looks wrong in the game | Close the game, click **Backups** and restore the copy made before that change. |

### Using mods

Mods that change game files (EML, Kiln, Ember and similar) can stop the first start.

1. In Steam: Enshrouded → Properties → Installed Files → **Verify integrity of game files**.
2. Start the program once and let it read the game.
3. Turn your mods back on.

You do this once per game version. The program keeps what it read.

Saves made with mods open and can be saved: the program checks only what you change, and values that a mod left in the save stay as they are. Chests that a mod made bigger are shown with all their slots.

---

## Compatibility

| | |
|---|---|
| **Game** | Enshrouded on Steam, build 27410447 (Hotfix #9, game version 1326332). After a game update all functions stay on. |
| **System** | Windows 10 or 11, 64-bit, with Microsoft Edge WebView2 Runtime (current Windows has it). |
| **Languages** | The 15 languages of the game. |
| **Linux (Steam Proton)** | Not officially supported. Players run the program with Proton: install the Microsoft WebView2 runtime into the program's own Proton prefix. |
| **Minimap** | Tested on the author's PC only: Windows 11 Pro 26H2, build 26300.10253. No FPS drops were found. |
| **Multiplayer** | The trainer and teleport are for single-player only. Do not use them in multiplayer or on someone else's server. |

---

## Report a problem

Open an [issue](https://github.com/tremtyachiysr-boop/enshrouded-game-editor/issues) and write:

- the version of the program (**About** window) and the Steam build of the game;
- what you did and what you saw;
- the file `first-run.log`, if the problem is on the first start;
- the save file, if a character or a world does not open.

---

## Safety

- The Save Editor writes saves only while the game is closed.
- Before every write the program copies the old file to the backups.
- Before a write the program checks that the file is the same as when you opened it. If the game saved it in between, the program does not write and asks you to open the save again.
- **Save** shows a list of changes first, and nothing is written until you confirm.
- Parts of a save that the program does not know stay as they are.
- The trainer copies your saves before its first activation, and the map copies them before the first teleport.
- Try new things on a spare character first.
- Use the program at your own risk.

## No game materials inside

The program and this repository contain no game materials. The program reads item data, texts, icons, interface pictures, fonts and the map from your installed Enshrouded and keeps them only on your computer, in `%LOCALAPPDATA%\local.enshrouded.editor\game-assets`. Game files are only read, never changed.

---

## For developers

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

---

## Licence

MIT. See [LICENSE](LICENSE). Third-party components are listed in [THIRD-PARTY.md](THIRD-PARTY.md).

## Disclaimer

This is a fan project. It is not affiliated with, endorsed by or sponsored by Keen Games. Enshrouded and all game data, names, icons, textures, fonts and texts belong to Keen Games.
