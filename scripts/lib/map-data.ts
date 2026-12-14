// Сборка данных карты (src/data/map.json + картинки world/borders/icons) над MapSource — без node:*, работает и в фоновом потоке окна.
// Node-оболочка — scripts/build-map.ts. Источники и формулы:
//  - маркеры: шаблоны TemplateResource с компонентом MapMarker + их размещения в SceneEntityChunkResource часть 1600;
//    тип = FNV(markerType) -> MapMarkerRegistryResource (иконка); имя = FNV(markerId | locaTag) -> локализация;
//  - Корни Пелены / Колодцы Эликсира: SceneResource.questEntities (позиция + флаг знаний в unlockOperations);
//  - позиции: метры, +x восток, +z север; мир 10240 м; картинки — строка 0 = север;
//  - фон: рисуем сами «как местность» (map-background.ts) — готовой карты в игре нет;
//  - легендарные и эпические предметы: SceneRandomLootResource.specialItems — предмет лежит в одной точке
//    (один контейнер-кандидат, рамка нулевого размера); редкость и имя — из каталога предметов;
//  - боссы: шаблон врага с BossHealthBar (displayName -> строка игры) + шаблон точки появления (TriggerSpawner.entityTemplate)
//    + размещения точек в частях мира. Отметок «предмет взят» и «босс убит» нет (сейв мира не разобран).
// Огромные типы (TemplateResource, SceneEntityChunkResource) читаются через each по одному: в памяти остаётся только нужное.
import { guidTextKey } from './fnv';
import { WORLD, loadBackgroundInput, renderBackground } from './map-background';
import type { Entities } from './map-entities';
import type { ImageSink, MapSource } from './map-source';
import { blurRgba, upscaleNearest } from './raster';
import type { MapData, MapGroup, MapPoint, MapQuery } from '../../src/core/data/map-types';

const SIZE = 10240;
const clean = (s: string | undefined) => (s ?? '').replace(/<[^>]+>/g, '').trim();
const r1 = (v: number) => Math.round(v * 10) / 10;
const pos = (frac: number, whole: number) => whole + frac / 65536;

/** Нужная часть knowledge.json (выход сборщика данных). */
export type MapKnowledge = { skillPointFlags: { id: number; kind: 'root' | 'well'; points: number }[] };
/** Входы сборщика карты из данных редактора: knowledge.json + каталог предметов (items.json: редкость и имя). */
export type MapInputs = MapKnowledge & { items: { id: number; rarity: string; nameKey?: number }[] };

export type MapBuildOptions = {
  /** Готовые сущности мира (кэш Node); нет — читаются из выгрузки. */
  entities?: Entities;
  /** Только данные (map.json), без картинок: быстро (без отрисовки фона). */
  skipImages?: boolean;
};

type GroupDef = MapGroup & { types: number[] };
// «Святилища ночи» как категории в строках нет — берём самое частое имя маркера этого типа
const NIGHT_TEMPLE_NAME = 1844990217;
const ROOT_NAME_ID = 510906219; // «Корень Пелены» (маркер без типа — тоже корень)
const SKIP_TYPES = new Set([4293256260, 3517974793, 286972634]); // маркеры Корней/Колодцев (берём questEntities), VFX, служебный

/** Собирает map.json и пишет картинки (`map/world.webp`, `map/borders.webp`, `map/icons/<имя>.webp`) в sink. */
export async function buildMapData(
  src: MapSource,
  knowledge: MapInputs,
  sink: ImageSink,
  log: (s: string) => void = () => {},
  opts: MapBuildOptions = {},
): Promise<MapData> {
const ru = await src.loca('Ru_Ru');
const en = await src.loca('En_Us');
const text = (id: number) => ({ ru: clean(ru[id]), en: clean(en[id]) || clean(ru[id]) });

// ---------- группы фильтров (порядок = порядок в панели) ----------
// name: id строки игры; i18n — своя подпись (в игре названия категории нет), ключ в src/i18n.
const GROUPS: GroupDef[] = [
  { id: 'root', icon: 'mapmarker_well_plant', muted: 'mapmarker_well_plant_muted', name: text(510906219), types: [], on: true },
  { id: 'well', icon: 'mapmarker_well_plant', muted: 'mapmarker_well_plant_muted', name: text(1812872703), types: [], on: true },
  { id: 'shrine', icon: 'mapmarker_flame_essence', muted: 'mapmarker_flame_essence_muted', name: text(1042854961), types: [2068618774], on: true },
  { id: 'spire', icon: 'mapmarker_tower', name: text(3572085406), types: [2708501182, 278227022, 2561857117], on: true },
  { id: 'obelisk', icon: 'mapmarker_obelisk', muted: 'mapmarker_obelisk_muted', name: text(393219820), types: [2909445535], on: true },
  { id: 'nightTemple', icon: 'mapmarker_nighttemple', muted: 'mapmarker_nightTemple_muted', name: { ru: '', en: '' }, types: [1844990217], on: true },
  { id: 'gemForge', icon: 'mapmarker_shroudforge', muted: 'mapmarker_shroudforge_muted', name: text(3565695531), types: [4099254117], on: true },
  { id: 'lair', icon: 'mapmarker_fognest', muted: 'mapmarker_fognest_muted', name: text(1717467694), types: [660000613], on: true },
  { id: 'balefire', icon: 'mapmarker_balefire', muted: 'mapmarker_balefire_muted', i18n: 'map.group.balefire', types: [2671522318], on: true },
  { id: 'bigDungeon', icon: 'mapmarker_bigDungeon', muted: 'mapmarker_bigDungeon_muted', name: text(56015203), types: [1322152652], on: true },
  { id: 'dungeon', icon: 'mapmarker_dungeon', muted: 'mapmarker_dungeon_muted', i18n: 'map.group.dungeon', types: [3089427013, 1101555824], on: true },
  { id: 'chamber', icon: 'mapmarker_challenge_chamber', i18n: 'map.group.chamber', types: [1419656634], on: true },
  { id: 'cave', icon: 'mapmarker_cave', muted: 'mapmarker_cave_muted', name: text(3833915845), types: [3675766579], on: true },
  { id: 'mine', icon: 'mapmarker_mine', muted: 'mapmarker_mine_muted', name: text(858188033), types: [1755200041], on: true },
  { id: 'village', icon: 'mapmarker_village', muted: 'mapmarker_village_muted', i18n: 'map.group.village', types: [3050313574], on: true },
  { id: 'survivor', icon: 'mapmarker_survivorcamp', muted: 'mapmarker_survivorcamp_muted', name: text(2388529584), types: [1789853740], on: true },
  { id: 'enemyCamp', icon: 'mapmarker_special_enemy_camp', muted: 'mapmarker_enemycamp_muted', i18n: 'map.group.enemyCamp', types: [2704970124], on: true },
  { id: 'farm', icon: 'mapmarker_farm', muted: 'mapmarker_farm_muted', i18n: 'map.group.farm', types: [1359276241], on: true },
  { id: 'fishing', icon: 'icon_fish', name: text(590133869), types: [], on: true },
  // из questEntities: сбор коллекций и статуи душ; флаг знаний = «собрано/получено»
  { id: 'collection', icon: 'icon_loot', i18n: 'map.group.collection', types: [], on: false },
  { id: 'soul', icon: 'mapmarker_tomb', i18n: 'map.group.soul', types: [], on: false },
  { id: 'hint', icon: 'mapmarker_investigation', i18n: 'map.group.hint', types: [2949516383], on: false },
  // места предметов и боссов: состояния в сейве нет (stateless), значок игры в цвет редкости (tint)
  { id: 'legendary', icon: 'icon_chest', tint: 'legendary', stateless: true, i18n: 'map.group.legendary', types: [], on: true },
  { id: 'epic', icon: 'icon_chest', tint: 'epic', stateless: true, i18n: 'map.group.epic', types: [], on: true },
  { id: 'boss', icon: 'icon_combat', tint: 'boss', stateless: true, i18n: 'map.group.boss', types: [], on: true },
  { id: 'place', i18n: 'map.group.place', types: [2072506214, 2542184947, 3507827154, 1162749170], on: true },
];
// ---------- маркеры ----------
const markerReg = await src.names('MapMarkerRegistryResource');
const reg = (await src.one('MapMarkerRegistryResource', markerReg[0]!)).mapMarkers;
const typeKeys = new Set<number>(reg.keys.map((k: any) => k.value));
// один проход по всем шаблонам: маркерные (компонент MapMarker), имена (guid -> name), рыбалка (компонент FishingSpot)
const tpl = new Map<string, { name: string; mm: any; unlock: any; loca: string | null }>();
const tname = new Map<string, string>();
const fishTpl = new Set<string>();
const NULL_GUID = '00000000-0000-0000-0000-000000000000';
const bossName = new Map<string, number>(); // шаблон врага-босса -> id строки имени (полоса здоровья босса)
const spawnOf = new Map<string, string[]>(); // шаблон точки появления -> шаблоны врагов (TriggerSpawner, RandomSpawner)
await src.each('TemplateResource', undefined, (_f, j) => {
  tname.set(j.$guid, j.name);
  const comps: any[] = j.components ?? [];
  if (comps.some((x) => x.$type === 'keen::ecs::FishingSpot')) fishTpl.add(j.$guid);
  for (const x of comps) {
    if (x.$type === 'keen::ecs::BossHealthBar' && x.$value?.displayName && x.$value.displayName !== NULL_GUID) bossName.set(j.$guid, guidTextKey(x.$value.displayName));
    if (x.$type === 'keen::ecs::TriggerSpawner' && x.$value?.entityTemplate) spawnOf.set(j.$guid, [x.$value.entityTemplate]);
    if (x.$type === 'keen::ecs::RandomSpawner') {
      const list = (x.$value?.spawnEntries ?? []).flatMap((s: any) => s.entityTemplates ?? []).filter((g: string) => g && g !== NULL_GUID);
      if (list.length) spawnOf.set(j.$guid, list);
    }
  }
  const c = Object.fromEntries(comps.map((x: any) => [x.$type.replace('keen::ecs::', ''), x.$value]));
  if (c.MapMarker) tpl.set(j.$guid, { name: j.name, mm: c.MapMarker, unlock: c.RuntimeMapMarkerUnlockRequirements, loca: c.LocaTagComponent?.locaTag ?? null });
});
const chunk = await src.one('SceneEntityChunkResource', `${WORLD}_df08aa5a_1600.json`);

const groupOfType = new Map<number, string>();
for (const g of GROUPS) for (const t of g.types) groupOfType.set(t, g.id);

const points: MapPoint[] = [];
const spireType: number[] = []; // тип маркера шпиля для точки (0 — не шпиль), для склейки пар
const nightNames = new Map<number, number>();
for (const e of chunk.entities) {
  const t = tpl.get(chunk.templates[e.templateIndex]);
  if (!t) continue;
  const type = t.mm.markerType ? guidTextKey(t.mm.markerType) : 0;
  if (SKIP_TYPES.has(type)) continue;
  const nameId = [t.mm.markerId, t.loca].filter(Boolean).map((g: string) => guidTextKey(g)).find((h) => ru[h] !== undefined);
  let group = groupOfType.get(type);
  if (type === 0) {
    // без типа: «Заброшенная деревня/дом» — поселения; служебные зоны без имени и «Корень» (есть в questEntities) — пропуск
    if (nameId === undefined || nameId === ROOT_NAME_ID) continue;
    group = 'village';
  }
  if (!group) {
    if (typeKeys.has(type)) log(`тип маркера ${type} без группы: ${t.name}`);
    continue;
  }
  if (type === NIGHT_TEMPLE_NAME && nameId !== undefined) nightNames.set(nameId, (nightNames.get(nameId) ?? 0) + 1);
  const tr = e.transform;
  const p: MapPoint = { g: group, x: r1(pos(tr.positionX0, tr.positionX1)), z: r1(pos(tr.positionZ0, tr.positionZ1)) };
  if (nameId !== undefined) { const n = text(nameId); p.ru = n.ru; p.en = n.en; }
  const cq = t.unlock?.completedStateQuery;
  if (cq && cq.knowledgeOrQueryId.value !== 0 && cq.type === 'SimpleBool' && cq.compareOperator === 'Equals') {
    p.done = { id: cq.knowledgeOrQueryId.value, player: !!cq.isExplicitPlayerKnowledgeQuery } satisfies MapQuery;
  }
  // «открыто игроком» — флаг знаний видимости метки (visibleStateQuery): ставится, когда игрок обнаружил место
  const vq = t.unlock?.visibleStateQuery;
  if (vq && vq.knowledgeOrQueryId.value !== 0 && vq.type === 'SimpleBool' && vq.compareOperator === 'Equals' && vq.compareValue === 1) {
    p.vis = { id: vq.knowledgeOrQueryId.value, player: !!vq.isExplicitPlayerKnowledgeQuery } satisfies MapQuery;
  }
  points.push(p);
  spireType.push(group === 'spire' ? type : 0);
}
// Шпили: у каждого в игре две метки в одной точке (2–25 м) — «закрытый» (2561857117) и «открытый, быстрое
// перемещение» (2708501182); игра показывает одну по составному условию. Оставляем одну метку на шпиль.
{
  const open = points.filter((p, i) => spireType[i] === 2708501182);
  for (let i = points.length - 1; i >= 0; i--) {
    if (spireType[i] !== 2561857117) continue;
    const p = points[i]!;
    if (open.some((o) => Math.hypot(o.x - p.x, o.z - p.z) < 60)) { points.splice(i, 1); spireType.splice(i, 1); }
  }
}
// название группы «Святилище ночи» — самое частое имя маркера этого типа
const nightTop = [...nightNames].sort((a, b) => b[1] - a[1])[0];
const nt = GROUPS.find((g) => g.id === 'nightTemple')!;
if (!nightTop) throw new Error('нет маркеров святилищ ночи');
nt.name = text(nightTop[0]);

// Корни и Колодцы: позиция и флаг из questEntities
const flagDef = new Map<number, { kind: 'root' | 'well'; points: number }>(knowledge.skillPointFlags.map((f: any) => [f.id, f]));
const scene = await src.one('SceneResource', `${WORLD}_2bc68ebe_0.json`);
// «Колодец Эликсира» — имя маркера у колодцев (берём id строки по тексту, он один)
const wellId = Number(Object.entries(ru).find(([, v]) => v === 'Колодец Эликсира')?.[0]);
if (!wellId) throw new Error('нет строки «Колодец Эликсира»');
const wellName = text(wellId);
const rootName = text(ROOT_NAME_ID);
const seenFlags = new Set<number>();
for (const q of scene.questEntities) {
  for (const u of q.unlockOperations) {
    const id = u.unlockOperation.knowledgeId.id.value;
    const f = flagDef.get(id);
    if (!f || seenFlags.has(id)) continue;
    seenFlags.add(id);
    const n = f.kind === 'root' ? rootName : wellName;
    points.push({ g: f.kind, x: r1(q.transform.position.x / 2 ** 32), z: r1(q.transform.position.z / 2 ** 32), ru: n.ru, en: n.en, done: { id, player: true }, sp: f.points });
  }
}

// Коллекции (находки, песни бардов, картины, мозаики, окаменелости…) и статуи душ: по шаблону объекта,
// флаг «собрано» — первый ненулевой флаг знаний объекта (один и тот же флаг может стоять у нескольких копий предмета)
{
  const KIND: [RegExp, string][] = [[/soul_knowledge_spawnStatue/i, 'soul'], [/^LootPickup_(Collections_|NPC_bard_song)/, 'collection']];
  for (const q of scene.questEntities) {
    const name = tname.get(q.templateGuid) ?? '';
    const g = KIND.find(([re]) => re.test(name))?.[1];
    if (!g) continue;
    const id = q.unlockOperations.map((u: any) => u.unlockOperation.knowledgeId.id.value).find((v: number) => v !== 0);
    if (!id) continue;
    points.push({ g, x: r1(q.transform.position.x / 2 ** 32), z: r1(q.transform.position.z / 2 ** 32), done: { id, player: true } });
  }
}

// Места рыбалки (компонент FishingSpot, шаблоны _FishingLocation_*) и точки появления боссов — один проход по всем частям сцены.
// Новые группы добавляются в конец points: номера прежних точек (ключи fast-travel.json) не сдвигаются.
const bossTpl = new Map<string, number>(); // шаблон точки появления -> строка имени босса
// точка — босс, только если все враги в её списке — боссы с одним именем (случайный выбор не даёт «может, босс»)
for (const [sp, enemies] of spawnOf) {
  const names = new Set(enemies.map((g) => bossName.get(g)));
  const n = [...names][0];
  if (names.size === 1 && n !== undefined && ru[n]) bossTpl.set(sp, n);
}
const bossSpots: { x: number; z: number; name: number }[] = [];
{
  let n = 0;
  await src.each('SceneEntityChunkResource', WORLD, (_f, ch) => {
    const idx = new Set<number>();
    const boss = new Map<number, number>();
    (ch.templates as string[]).forEach((g, i) => {
      if (fishTpl.has(g)) idx.add(i);
      const b = bossTpl.get(g);
      if (b !== undefined) boss.set(i, b);
    });
    if (!idx.size && !boss.size) return;
    for (const e of ch.entities) {
      const tr = e.transform;
      const b = boss.get(e.templateIndex);
      if (b !== undefined) bossSpots.push({ x: r1(pos(tr.positionX0, tr.positionX1)), z: r1(pos(tr.positionZ0, tr.positionZ1)), name: b });
      if (!idx.has(e.templateIndex)) continue;
      points.push({ g: 'fishing', x: r1(pos(tr.positionX0, tr.positionX1)), z: r1(pos(tr.positionZ0, tr.positionZ1)) });
      n++;
    }
  });
  if (n === 0) throw new Error('не найдено мест рыбалки');
}

// Легендарные и эпические предметы: «этот предмет лежит здесь» (specialItems) с точной точкой.
// Берём только записи с одним контейнером-кандидатом и рамкой нулевого размера — у остальных место не одно.
{
  const rarity = new Map(knowledge.items.map((it) => [it.id, it]));
  // нет ресурса (игра поменяла устройство) — карта без этих слоёв, а не ошибка первого запуска
  const loot = await src.one('SceneRandomLootResource', `${WORLD}_3118478f_0.json`).catch((e: unknown) => { log(`места предметов: ${e}`); return { specialItems: [] }; });
  const RAR: Record<string, string> = { Legendary: 'legendary', Epic: 'epic' };
  for (const s of loot.specialItems as any[]) {
    const it = rarity.get(s.itemId.value);
    const g = it && RAR[it.rarity];
    if (!g || s.isQuestItem || s.lootContainerCandidates.length !== 1) continue;
    const { min, max } = s.lootContainerBoundingBox;
    if (min.x !== max.x || min.z !== max.z) continue;
    const p: MapPoint = { g, x: r1(min.x), z: r1(min.z) };
    if (it.nameKey !== undefined && ru[it.nameKey]) { const n = text(it.nameKey); p.ru = n.ru; p.en = n.en; }
    points.push(p);
  }
}

// Боссы: у одного босса бывает несколько точек в одном месте (фазы боя) — одна метка, имена через « / ».
{
  const merged: { x: number; z: number; names: number[] }[] = [];
  for (const b of bossSpots) {
    const m = merged.find((o) => Math.hypot(o.x - b.x, o.z - b.z) < 30);
    if (m) { if (!m.names.includes(b.name)) m.names.push(b.name); } else merged.push({ x: b.x, z: b.z, names: [b.name] });
  }
  for (const m of merged) {
    const ns = m.names.map(text);
    points.push({ g: 'boss', x: m.x, z: m.z, ru: ns.map((n) => n.ru).join(' / '), en: ns.map((n) => n.en).join(' / ') });
  }
}

// ---------- регионы: биомы -> регионы, подписи, границы ----------
const biomeRes = await src.one('BiomeMapResource', `${WORLD}_6287e034_0.json`);
const REGION_OF: Record<string, number> = { Grassland: 1, Deepforest: 2, TallTrees: 8, Steppes: 3, Desert: 4, ColdHeights: 5, Wetland: 6, AncientLand: 7 };
// названия регионов — как у шпилей на карте игры (во мн.ч. «Нагорья кочевников»)
const REGION_NAME: Record<number, number> = { 1: 2707167467, 2: 1772990165, 3: 1930616658, 4: 2184550779, 5: 115605210, 6: 1584713029, 7: 661006542, 8: 3028808123 };
// 8 — «Черная трясина» (биом TallTrees): своя область карты, в достижения регионов Корней не входит
const C = 1280; // клетки по 8 м; строка 0 = юг
const regionS = new Uint8Array(C * C);
biomeRes.biomeMap.forEach((b: string, i: number) => { regionS[i] = REGION_OF[b] ?? 0; });
// в «север сверху»
const region = new Uint8Array(C * C);
for (let y = 0; y < C; y++) region.set(regionS.subarray((C - 1 - y) * C, (C - y) * C), y * C);

const bgIn = await loadBackgroundInput(src);
const H = bgIn.heights;
const VOID_H = 9200; // плоское дно за краем суши ≈ 9073..9098
const land = (i: number) => H[i]! > VOID_H + 250;

// подписи: в каждой крупной части региона — самая «глубокая» клетка (дальше всего от края/пустоты)
const dist = new Float32Array(C * C);
for (let i = 0; i < C * C; i++) dist[i] = region[i] && land(i) ? 1e9 : 0;
for (let pass = 0; pass < 2; pass++) { // двухпроходный chamfer
  const ys = pass ? [...Array(C).keys()].reverse() : [...Array(C).keys()];
  for (const y of ys) {
    const xs = pass ? [...Array(C).keys()].reverse() : [...Array(C).keys()];
    for (const x of xs) {
      const i = y * C + x;
      if (!dist[i]) continue;
      const d = pass ? 1 : -1;
      for (const [dx, dy, w] of [[d, 0, 1], [0, d, 1], [d, d, 1.414], [-d, d, 1.414]] as const) {
        const nx = x + dx, ny = y + dy;
        const ni = ny * C + nx;
        const v = nx < 0 || ny < 0 || nx >= C || ny >= C ? 0 : region[ni] === region[i] ? dist[ni]! : 0;
        if (v + w < dist[i]!) dist[i] = v + w;
      }
    }
  }
}
const comp = new Int32Array(C * C).fill(-1);
const labels: MapData['regions'] = [];
const best = new Map<number, { d: number; i: number }[]>();
let nComp = 0;
for (let s = 0; s < C * C; s++) {
  if (comp[s] !== -1 || !dist[s]) continue;
  const r = region[s]!;
  let top = { d: 0, i: s };
  const stack = [s];
  comp[s] = nComp;
  while (stack.length) {
    const i = stack.pop()!;
    if (dist[i]! > top.d) top = { d: dist[i]!, i };
    const x = i % C, y = (i / C) | 0;
    for (const [nx, ny] of [[x + 1, y], [x - 1, y], [x, y + 1], [x, y - 1]]) {
      if (nx! < 0 || ny! < 0 || nx! >= C || ny! >= C) continue;
      const ni = ny! * C + nx!;
      if (comp[ni] === -1 && dist[ni] && region[ni] === r) { comp[ni] = nComp; stack.push(ni); }
    }
  }
  nComp++;
  (best.get(r) ?? best.set(r, []).get(r)!).push(top);
}
for (const [r, tops] of [...best].sort((a, b) => a[0] - b[0])) {
  tops.sort((a, b) => b.d - a.d);
  const at = tops.filter((t, k) => k === 0 || t.d > tops[0]!.d * 0.55).slice(0, 2)
    .map((t) => ({ x: (t.i % C) * 8 + 4, z: SIZE - (((t.i / C) | 0) * 8 + 4) }));
  labels.push({ id: r, ...text(REGION_NAME[r]!), at });
}

// подписи не должны наезжать: близкие по высоте и по горизонтали раздвигаем в стороны (по 1/2 недостающего)
{
  const all = labels.flatMap((l) => l.at);
  for (let it = 0; it < 40; it++) {
    let moved = false;
    for (let a = 0; a < all.length; a++) for (let b = a + 1; b < all.length; b++) {
      const A = all[a]!, B = all[b]!;
      const need = 2200 - Math.abs(A.x - B.x); // ширина длинной подписи на дальнем масштабе ≈ 2 км
      if (Math.abs(A.z - B.z) > 600 || need <= 0) continue;
      const d = (need / 2 + 10) * (A.x <= B.x ? 1 : -1);
      A.x -= d; B.x += d;
      moved = true;
    }
    if (!moved) break;
  }
  for (const p of all) { p.x = Math.round(Math.min(SIZE - 600, Math.max(600, p.x))); }
}

// ---------- ассеты ----------
const N = 2560;
if (!opts.skipImages) {
// biomeN — биомы 1280² строка 0 = север (loadBackgroundInput уже перевернул BiomeMapResource)
const bg = await renderBackground(src, bgIn, N, opts.entities);
await sink('map/world.webp', { data: bg, width: N, height: N, channels: 3 }, 84, 0);

// границы регионов: клетка на суше, у которой сосед (тоже суша) из другого региона; светлая линия с мягким краем
const edge = new Uint8Array(C * C * 4);
for (let y = 0; y < C; y++) for (let x = 0; x < C; x++) {
  const i = y * C + x;
  if (!land(i)) continue;
  let border = false;
  for (const [nx, ny] of [[x + 1, y], [x, y + 1], [x - 1, y], [x, y - 1]]) {
    if (nx! < 0 || ny! < 0 || nx! >= C || ny! >= C) continue;
    const ni = ny! * C + nx!;
    if (land(ni) && region[ni] !== region[i]) border = true;
  }
  if (border) edge.set([245, 230, 190, 255], i * 4);
}
// клетка 8 м -> 2×2 пикселя без сглаживания, затем размытие по Гауссу σ = 1,2 пикс
const borders = blurRgba(upscaleNearest(edge, C, C, 4, N / C), N, N, 1.2);
await sink('map/borders.webp', { data: borders, width: N, height: N, channels: 4 }, 90, 90);

const usedIcons = new Set(GROUPS.flatMap((g) => [g.icon, g.muted]).filter(Boolean) as string[]);
usedIcons.add('mapmarker_completed');
for (const name of await src.layerNames('icons')) {
  if (!usedIcons.has(name)) continue;
  const ic = await src.layer(`icons/${name}`);
  if ('bits' in ic) throw new Error(`значок ${name}: 16 бит`);
  await sink(`map/icons/${name}.webp`, { data: ic.data, width: ic.width, height: ic.height, channels: ic.channels }, 90, 100);
  usedIcons.delete(name);
}
if (usedIcons.size) throw new Error(`нет иконок: ${[...usedIcons].join(', ')}`);
}

// ---------- данные ----------
const data: MapData = {
  size: SIZE,
  groups: GROUPS.map(({ types: _t, ...g }) => g),
  points,
  regions: labels,
};
const byGroup: Record<string, number> = {};
for (const p of points) byGroup[p.g] = (byGroup[p.g] ?? 0) + 1;
log(`точек ${points.length} ${JSON.stringify(byGroup)}, с флагом «пройдено» ${points.filter((p) => p.done).length}, «открыто» ${points.filter((p) => p.vis).length}, регионов ${labels.length}`);
return data;
}
