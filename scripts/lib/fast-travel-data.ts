// Точки приземления при быстром перемещении к шпилям -> src/data/fast-travel.json.
// Библиотека без node:* (MapSource); Node-оболочка — scripts/build-fast-travel.ts.
// Правило:
//  - метка = точка группы `spire` из src/data/map.json; ключ в файле = её индекс в map.json `points`;
//  - ищем площадку Teleport_Platform_SavePoint_Tower_Gameplay (затем Teleport_Platform_SavePoint_Gameplay)
//    в сцене мира в пределах 5 м по горизонтали от метки; точка = площадка + landingPads[0] шаблона (PlayerSpawnPoint);
//  - ориентация сущности — два 16-бит числа, формулы в данных нет. Сверено по меткам (шпили и входы в
//    подземелья, лежащие в 1,3 м от центра pad-ов): 4 вида поворота кратны 90°. Для трёх видов направление
//    pad[0] подтверждено меткой, для остальных берём поворот, при котором pad[0] ближе всего к метке.
//    Угол (yaw) не выводим — он не сверен;
//  - метки без площадки (Древние земли: у телепортов Teleporter_AncientLands_* нет PlayerSpawnPoint) не включаем.
import type { MapSource } from './map-source';
import type { MapData } from '../../src/core/data/map-types';

const WORLD_CHUNK = '509feadb-4c60-425f-9c7c-deeefd9b6920_df08aa5a_1600.json';
const TOWER = '354e2b06-9d3c-4bb2-8436-85fda042ae70'; // Teleport_Platform_SavePoint_Tower_Gameplay
const SAVEPOINT = '2c29696f-1637-4d59-b817-904f512d13b6'; // Teleport_Platform_SavePoint_Gameplay
const ALTAR = '5bcf6d3e-6067-4e25-a0f9-dab49aed4ae3'; // Home_Base_FlameAltar
const RADIUS = 5;
const r2 = (v: number) => Math.round(v * 100) / 100;

type Vec = { x: number; y: number; z: number };
type Pad = { localOffset: Vec };

export type FastTravel = { build: number; points: Record<string, Vec>; altarPad: Vec };

async function template(src: MapSource, guid: string, expectName: string): Promise<{ pads: Pad[]; target: string }> {
  const f = (await src.names('TemplateResource')).find((n) => n.startsWith(guid + '_'));
  if (!f) throw new Error(`Нет шаблона ${guid} (${expectName})`);
  const t = await src.one('TemplateResource', f);
  if (t.name !== expectName) throw new Error(`Шаблон ${guid}: имя «${t.name}», ждали «${expectName}»`);
  const c = (t.components as { $type: string; $value: { target: string; landingPads: Pad[] } }[]).find((x) => x.$type === 'keen::ecs::PlayerSpawnPoint');
  if (!c) throw new Error(`В шаблоне ${expectName} нет PlayerSpawnPoint`);
  return { pads: c.$value.landingPads, target: c.$value.target };
}

export async function buildFastTravel(src: MapSource, map: MapData, steamBuild: number, log: (s: string) => void = () => {}): Promise<FastTravel> {
const tower = await template(src, TOWER, 'Teleport_Platform_SavePoint_Tower_Gameplay');
const savepoint = await template(src, SAVEPOINT, 'Teleport_Platform_SavePoint_Gameplay');
const altar = await template(src, ALTAR, 'Home_Base_FlameAltar');
if (tower.target !== 'SavePoint' || savepoint.target !== 'SavePoint' || altar.target !== 'Base') throw new Error('Неожиданная цель PlayerSpawnPoint');

const chunk = await src.one('SceneEntityChunkResource', WORLD_CHUNK) as {
  templates: string[];
  entities: { templateIndex: number; transform: Record<string, number> }[];
};
const pos = (t: Record<string, number>, a: 'X' | 'Y' | 'Z') => t[`position${a}1`]! + t[`position${a}0`]! / 65536;
type Plat = { x: number; y: number; z: number; o0: number; o1: number };
const platforms = (guid: string): Plat[] => {
  const idx = chunk.templates.indexOf(guid);
  if (idx < 0) return [];
  return chunk.entities
    .filter((e) => e.templateIndex === idx)
    .map((e) => ({ x: pos(e.transform, 'X'), y: pos(e.transform, 'Y'), z: pos(e.transform, 'Z'), o0: e.transform.orientation0!, o1: e.transform.orientation1! }));
};
const towers = platforms(TOWER);
const savepoints = platforms(SAVEPOINT);

// Поворот по кратным 90°: k=0 без поворота, 1: (x,z)->(z,-x), 2: (-x,-z), 3: (-z,x).
const rot = (k: number, x: number, z: number): [number, number] => [[x, z], [z, -x], [-x, -z], [-z, x]][k]! as [number, number];
// Подтверждено метками карты: вид поворота (orientation0,orientation1) -> k.
const KNOWN: Record<string, number> = { '0,49152': 0, '0,49160': 0, '64512,49159': 1, '0,16384': 2 };

const points: Record<string, { x: number; y: number; z: number }> = {};
const notes: string[] = [];
const pad0 = (p: { pads: Pad[] }) => p.pads[0]!.localOffset;
map.points.forEach((m, i) => {
  if (m.g !== 'spire') return;
  const near = (list: Plat[]) => list.filter((p) => Math.hypot(p.x - m.x, p.z - m.z) <= RADIUS).sort((a, b) => Math.hypot(a.x - m.x, a.z - m.z) - Math.hypot(b.x - m.x, b.z - m.z))[0];
  // Только площадка на верхушке шпиля (Tower). Промежуточная SavePoint (Чёрная топь) стоит у основания
  // и ниже земли по карте высот на ~100 м — не та точка, куда переносит игра; без точки телепорт берёт землю.
  const plat = near(towers);
  const kind = plat ? 'Tower' : null;
  if (!plat || !kind) { notes.push(`${i} «${m.en}»: площадки на верхушке нет (${near(savepoints) ? 'есть промежуточная' : 'нет'}), пропущена`); return; }
  const l = pad0(kind === 'Tower' ? tower : savepoint);
  let k = KNOWN[`${plat.o0},${plat.o1}`];
  let how = 'по виду поворота';
  if (k === undefined) {
    how = 'по ближайшей метке';
    k = [0, 1, 2, 3].map((q) => ({ q, d: Math.hypot(plat.x + rot(q, l.x, l.z)[0] - m.x, plat.z + rot(q, l.x, l.z)[1] - m.z) })).sort((a, b) => a.d - b.d)[0]!.q;
  }
  const [dx, dz] = rot(k, l.x, l.z);
  points[String(i)] = { x: r2(plat.x + dx), y: r2(plat.y + l.y), z: r2(plat.z + dz) };
  notes.push(`${i} «${m.en}»: ${kind}, k=${k} (${how}), до метки ${r2(Math.hypot(points[String(i)]!.x - m.x, points[String(i)]!.z - m.z))} м`);
});

const a = pad0(altar);
const out: FastTravel = { build: steamBuild, points, altarPad: { x: r2(a.x), y: r2(a.y), z: r2(a.z) } };
log(notes.join('\n'));
return out;
}
