// Правила формы записи предмета (какие поля нужны экземпляру) из выгрузки игры: ItemInfo + TemplateResource (pidEntity),
// BalancingTable, ItemRegistryResource.weaponCategories.
import type { DumpSource } from './dump-source';
import type { ItemDef, ItemRules } from '../../src/core/data/types';

const RARITIES = ['Common', 'Uncommon', 'Rare', 'Epic', 'Legendary'];
/** Шаблоны pidEntity, которые дают поля записи (остальные — рюкзаки: InventorySetup, полей нет). */
const BASE_PIDE = '7de1dfd2-743a-4670-a855-aab3275f17c4';
const DUR_PIDE = 'dfc38033-f76d-4edd-88d9-2d3daf75d2ab';
export const FUEL_PIDE = [
  '39246eb2-1b9f-4881-8c60-e0e4f5d956f8', // фляга
  '814530fb-dd12-48b9-8d8c-fab5d19b5a35', // лейка
  'f307604e-22be-43db-ad73-1b79baa60a09', // водяной шланг
];
/** impactValues.simple[configId]: множитель прочности предмета (щиты, топоры, факелы…). */
const DURABILITY_CONFIG = 1753095300;
const fr = Math.fround;
const p9 = (x: number): number => Number(x.toPrecision(9));

export function buildItemShape(src: DumpSource): {
  rules: ItemRules;
  apply(j: any, def: ItemDef): void;
} {
  const bt = src.all('BalancingTable')[Symbol.iterator]().next().value;
  const rarityMod = RARITIES.map((r) => bt.rarityDurabilityMod[r.toLowerCase()] as number);
  const rules: ItemRules = {
    durabilityStart: bt.durabilityStart,
    durabilityGrowth: bt.durabilityGrowth,
    rarityDurabilityMod: rarityMod.map(p9),
    waterChargeAmount: bt.waterChargeAmount,
    itemLevelCap: bt.itemLevelCap,
  };
  const weaponMod = new Map<string, number>();
  for (const reg of src.all('ItemRegistryResource')) {
    for (const w of reg.weaponCategories ?? []) weaponMod.set(w.guid, w.weaponCategory.durabilityMod);
  }
  if (!weaponMod.size) throw new Error('Нет weaponCategories в ItemRegistryResource');

  const fuelCharges = new Map<string, number>();
  for (const g of FUEL_PIDE) {
    const t = src.text('TemplateResource', g);
    const m = t && /"maxFuelCharges":\s*(\d+)/.exec(t);
    if (!m) throw new Error(`Нет maxFuelCharges у шаблона ${g}`);
    fuelCharges.set(g, Number(m[1]));
  }

  const apply = (j: any, def: ItemDef): void => {
    // краска: своя раскраска и нет явного запрета IsNonTintable («Этот предмет нельзя окрасить»)
    if (j.itemColorCombinationSetup?.isSet && !(j.flags ?? []).includes('IsNonTintable')) def.paint = 1;
    if (!(j.flags ?? []).includes('HasPIDE')) return;
    const g: string = j.pidEntity;
    let tpl: ItemDef['tpl'];
    if (g === BASE_PIDE) tpl = 'base';
    else if (g === DUR_PIDE) tpl = 'dur';
    else if (fuelCharges.has(g)) tpl = 'fuel';
    else if (def.slot === 'Backpack') return; // свои шаблоны рюкзаков: полей нет
    else throw new Error(`${j.debugName}: неизвестный шаблон pidEntity ${g}`);
    def.tpl = tpl;
    if (tpl === 'fuel') def.liquidMax = fuelCharges.get(g)! * rules.waterChargeAmount;
    if (tpl === 'dur') {
      const a = (j.impactValues?.simple ?? []).find((s: any) => s.$value?.configId?.value === DURABILITY_CONFIG)?.$value.value;
      const b = j.weaponCategoryReference ? weaponMod.get(j.weaponCategoryReference) : undefined;
      if (j.weaponCategoryReference && b === undefined) throw new Error(`${j.debugName}: нет категории оружия ${j.weaponCategoryReference}`);
      const k = fr(fr(a ?? 1) * fr(b ?? 1));
      if (k !== 1) def.durMul = p9(k);
    }
    if (j.generateRarity) {
      def.genRarity = 1;
      const off = ((j.disableRarityGeneration ?? []) as string[]).map((r) => RARITIES.indexOf(r));
      if (off.some((i) => i < 0)) throw new Error(`${j.debugName}: неизвестная редкость в disableRarityGeneration`);
      if (off.length) def.noRarity = off.sort();
    }
    let mask = 0;
    (j.perkReferences ?? []).forEach((p: string | null, i: number) => { if (p) mask |= 1 << i; });
    if (mask) def.perkMask = mask;
    if (j.gemSlotOverride?.isSet) def.gemOverride = 1;
  };
  return { rules, apply };
}
