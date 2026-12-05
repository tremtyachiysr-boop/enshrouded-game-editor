// Растительность, камни и постройки мира для фона карты: позиции из выгрузки игры.
//  - SceneEntityChunkResource (части основного мира): кусты/травы, камни, постройки; позиция X1 + X0/65536, масштаб scale/8192,
//    имя = TemplateResource.name;
//  - RenderModelChunkModelResource: статичные модели (деревья); позиция origin/2^32 + position, имя = RenderModel.debugName.
// Подземное (ниже рельефа > 10 м; y = 0.0625·baseHeight + 0.1) отбрасываем.
// Библиотека без node:* (работает и в фоновом потоке окна): читает выгрузку через MapSource, огромные ресурсы — по одному.
// Кэш для Node (entities-cache.bin) — в map-entities-cache.ts.
import type { MapSource } from './map-source';

export type VegKind = 'tree' | 'bush' | 'stone';
export type VegRule = { re: RegExp; color: [number, number, number]; radius: number; height: number; layer: VegKind; tag?: 'heather' | 'juniper' };

// (регулярка по имени; «M:» — модель, «E:» — сущность), цвет, радиус м, высота м, слой. Порядок важен: первое совпадение.
export const VEG: VegRule[] = [
  { re: /^M:env_.*tree.*(broken|ruined|stump|leafless)/, color: [98, 86, 72], radius: 1.6, height: 6, layer: 'tree' },
  { re: /^M:env_(deepforest_)?underworld_tree|^M:env_tall_trees_tree_01_underworld|^M:env_steppes_underworld/, color: [70, 58, 74], radius: 3.6, height: 10, layer: 'tree' },
  { re: /^M:env_tall_trees_tree_01/, color: [44, 82, 36], radius: 8.5, height: 26, layer: 'tree' },
  { re: /^M:env_tall_trees_treefern/, color: [74, 116, 44], radius: 2.6, height: 5, layer: 'tree' },
  { re: /^M:env_deepforest_tree_0[134]/, color: [50, 98, 40], radius: 6.0, height: 16, layer: 'tree' },
  { re: /^M:env_deepforest_willow/, color: [88, 128, 52], radius: 6.0, height: 12, layer: 'tree' },
  { re: /^M:env_deepforest_(below_)?hazelnut/, color: [84, 124, 46], radius: 2.8, height: 5, layer: 'tree' },
  { re: /^M:env_greenhillzone_tree_0[123]/, color: [70, 120, 44], radius: 5.2, height: 13, layer: 'tree' },
  { re: /^M:env_greenhillzone_bush/, color: [88, 132, 50], radius: 2.2, height: 3, layer: 'tree' },
  { re: /^M:env_coldheights_tree_03|mountainpine/, color: [44, 76, 56], radius: 3.4, height: 14, layer: 'tree' },
  { re: /^M:env_(coldheights|ancient|underworld)_tree_birch/, color: [120, 140, 70], radius: 3.2, height: 11, layer: 'tree' },
  { re: /^M:env_wetland_(LupunaTree|lupuna)/, color: [58, 112, 48], radius: 8.0, height: 24, layer: 'tree' },
  { re: /^M:env_wetland_mangrove/, color: [62, 106, 54], radius: 5.5, height: 9, layer: 'tree' },
  { re: /^M:env_wetland_(below_)?(coconutpalm|licualapalm|bananaplant)/, color: [92, 140, 58], radius: 3.2, height: 9, layer: 'tree' },
  { re: /^M:env_wetland_bambooplant/, color: [128, 156, 66], radius: 1.6, height: 7, layer: 'tree' },
  { re: /^M:env_steppes_tree/, color: [122, 128, 50], radius: 5.0, height: 9, layer: 'tree' },
  { re: /^M:env_desert_(datepalm|yucca)/, color: [104, 128, 66], radius: 2.8, height: 7, layer: 'tree' },
  { re: /^E:Scatter_Loot_Desert_Below_Mushrooms/, color: [150, 110, 150], radius: 1.4, height: 1.5, layer: 'bush' },
  { re: /^E:Scatter_Loot_Desert_.*(Bush|Cactus)/, color: [120, 128, 74], radius: 1.5, height: 1.6, layer: 'bush' },
  { re: /^E:Scatter_Loot_Steppes_Bush_02_Leafless/, color: [134, 112, 62], radius: 1.4, height: 1.5, layer: 'bush' },
  { re: /^E:Scatter_Loot_[Ss]teppes_.*(Bush|Rooibos|Aloe)/, color: [126, 128, 52], radius: 1.6, height: 1.6, layer: 'bush' },
  { re: /^E:Scatter_Loot_Coldheights_.*(Heather|Alpinrose)/, color: [124, 98, 104], radius: 1.3, height: 1.0, layer: 'bush', tag: 'heather' },
  { re: /^E:Scatter_Loot_Coldheights_.*Juniper/, color: [58, 88, 58], radius: 1.6, height: 1.6, layer: 'bush', tag: 'juniper' },
  { re: /^E:Scatter_Loot_Wetland_.*(Bush|Monstera|Plant)/, color: [84, 130, 52], radius: 1.6, height: 1.8, layer: 'bush' },
  { re: /^E:Scatter_Loot_(Grassland|[Gg]reenhillzone)_.*(Bush|Ripfern|Plant)/, color: [74, 118, 44], radius: 1.5, height: 1.5, layer: 'bush' },
  { re: /^E:Scatter_Loot_Deep(forest|Forest|Woods)_.*(Bush|fern|Plant|Blackberry|Hazelnut)/, color: [60, 104, 40], radius: 1.6, height: 1.8, layer: 'bush' },
  { re: /^E:Scatter_Loot_Tall_Trees_Treefern|RedLargeMoss/, color: [92, 70, 44], radius: 1.4, height: 1.2, layer: 'bush' },
  { re: /^E:Scatter_Loot_Ancient[Ll]and_(Plant|Bush)/, color: [86, 74, 62], radius: 1.1, height: 1.0, layer: 'bush' },
  { re: /^E:(Prop_Destructible_Resource_Stone|LootPickup_Material_Stone).*(ColdHeights|coldheights)/, color: [136, 136, 140], radius: 2.0, height: 1.8, layer: 'stone' },
  { re: /^E:(Prop_Destructible_Resource_Stone|LootPickup_Material_Stone).*Ancientland/, color: [58, 50, 60], radius: 2.0, height: 1.8, layer: 'stone' },
  { re: /^E:(Prop_Destructible_Resource_Stone|LootPickup_Material_Stone)/, color: [140, 134, 120], radius: 1.8, height: 1.5, layer: 'stone' },
];
export const PROPS = /^E:(Prop_(?!Destructible_Resource)|Buildings_)/;
const PROP_CLASS = 255;

export type Entities = {
  x: Float32Array; z: Float32Array; k: Uint8Array; s: Float32Array; // растительность/камни: позиция, правило из VEG, масштаб
  px: Float32Array; pz: Float32Array; // постройки/руины
};

export const WORLD_PREFIX = '509feadb'; // основной мир (префикс имён частей)
const W = 10240;
const C = 1280;

/** Сущности мира из выгрузки (без кэша: ≈1–2 мин в Node). heights — 1280², строка 0 = север. */
export async function extractEntities(src: MapSource, heights: Uint16Array, log: (s: string) => void = () => {}): Promise<Entities> {
  const tn = new Map<string, string>();
  await src.each('TemplateResource', undefined, (f, j) => { tn.set(f.slice(0, 36), typeof j.name === 'string' ? j.name : '?'); });
  const mn = new Map<string, string>();
  await src.each('RenderModel', undefined, (f, j) => { mn.set(f.slice(0, 36), typeof j.debugName === 'string' ? j.debugName : '?'); });
  log(`сущности: имён шаблонов ${tn.size}, моделей ${mn.size}`);
  const cache = new Map<string, number>(); // имя -> класс (0..n-1, PROP_CLASS, -1 — не нужно)
  const classOf = (name: string): number => {
    let c = cache.get(name);
    if (c === undefined) {
      c = VEG.findIndex((v) => v.re.test(name));
      if (c < 0 && PROPS.test(name)) c = PROP_CLASS;
      cache.set(name, c);
    }
    return c;
  };
  const xs: number[] = [], zs: number[] = [], ks: number[] = [], ss: number[] = [], pxs: number[] = [], pzs: number[] = [];
  // подземное: сущность ниже рельефа более чем на 10 м (рельеф — 16 бит, 1/16 м, клетки по 8 м, строка 0 = север)
  const add = (name: string, x: number, z: number, y: number, scale: number) => {
    const c = classOf(name);
    if (c < 0) return;
    const col = Math.min(C - 1, Math.max(0, Math.floor(x / 8))), row = Math.min(C - 1, Math.max(0, Math.floor((W - z) / 8)));
    if (!(y > heights[row * C + col]! / 16 - 10)) return;
    if (c === PROP_CLASS) { pxs.push(x); pzs.push(z); return; }
    xs.push(x); zs.push(z); ks.push(c); ss.push(Math.min(1.6, Math.max(0.6, scale)));
  };
  await src.each('SceneEntityChunkResource', WORLD_PREFIX, (_f, j) => {
    const names: string[] = (j.templates as string[]).map((g) => 'E:' + (tn.get(g) ?? '?'));
    const want = names.map((n) => classOf(n) >= 0);
    for (const e of j.entities) {
      if (!want[e.templateIndex]) continue;
      const t = e.transform;
      add(names[e.templateIndex]!, t.positionX1 + t.positionX0 / 65536, t.positionZ1 + t.positionZ0 / 65536, t.positionY1 + t.positionY0 / 65536, t.scale / 8192);
    }
  });
  await src.each('RenderModelChunkModelResource', WORLD_PREFIX, (_f, j) => {
    if (!j.instances.length) return;
    const ox = j.origin.x / 2 ** 32, oy = j.origin.y / 2 ** 32, oz = j.origin.z / 2 ** 32;
    const names: string[] = (j.modelGuids as string[]).map((g) => 'M:' + (mn.get(g) ?? '?'));
    for (const e of j.instances) add(names[e.modelIndex]!, ox + e.position.x, oz + e.position.z, oy + e.position.y, e.scale);
  });
  return {
    x: Float32Array.from(xs), z: Float32Array.from(zs), k: Uint8Array.from(ks), s: Float32Array.from(ss),
    px: Float32Array.from(pxs), pz: Float32Array.from(pzs),
  };
}
