// Данные подсказки предмета (item-info.json) из выгрузки игры: строки характеристик (ItemInfo.uiValues — то,
// что игра сама пишет в подсказке), перки по позициям (название, строки, доли урона) и распределение урона оружия.
// Броня/блок/прибавки для расчёта лежат в stats.json (stats-data.ts) — здесь только то, что нужно показать.
import { guidTextKey } from './fnv';
import type { DumpSource } from './dump-source';
import type { ItemInfoData, InfoPerk, InfoRow } from '../../src/core/data/types';

const NULL_GUID = '00000000-0000-0000-0000-000000000000';
/** Строка «Уровень предмета» — игра пишет её в шапке, а не среди характеристик (значение — номинальный уровень). */
const ITEM_LEVEL_LOCA = 2298204525;
const FORMAT: Record<string, number> = { Normal: 0, Percentage: 1, Duration: 2, DurationMilliseconds: 3, Float: 4 };
const DMG_TYPES = [
  'physicalCutDamage', 'physicalPierceDamage', 'physicalBluntDamage', 'magicalFireDamage', 'magicalIceDamage',
  'magicalLightningDamage', 'magicalFogDamage', 'poisonDamage', 'healing',
] as const;
/** Ключи локализации названий типов урона (FbUi/Perk — тексты «Режущий урон», «Урон от магии огня»…). */
const DMG_TYPE_LOCA: Record<string, number> = {
  physicalCutDamage: 689173187, physicalPierceDamage: 707223511, physicalBluntDamage: 2340694788,
  magicalFireDamage: 2573850299, magicalIceDamage: 932831472, magicalLightningDamage: 2126050682,
  magicalFogDamage: 3077512877, poisonDamage: 4210637611, healing: 1548161553,
};
const WEAPON_SLOT = /^(MeleeWeapon|RangeWeapon|MidRangeWeapon)$/;
/** Строка игры «Тип» — подпись типа пищи в подсказке. */
const FOOD_TYPE_LABEL = 3349863862;

const r4 = (x: number): number => Math.round(x * 10000) / 10000;

function rows(uiValues: any[] | undefined, skipLevel: boolean): InfoRow[] {
  const out: InfoRow[] = [];
  for (const u of uiValues ?? []) {
    if (u.isScaled) continue; // значение зависит от уровня оружия (камни) — формула не выведена, не показываем
    const loca = u.locaId?.value;
    if (typeof loca !== 'number' || (skipLevel && loca === ITEM_LEVEL_LOCA)) continue;
    const fmt = FORMAT[u.valueFormat];
    if (fmt === undefined) throw new Error(`ItemInfo.uiValues: формат ${u.valueFormat}`);
    out.push([loca, r4(u.value), fmt, u.isSigned ? 1 : 0]);
  }
  return out;
}

function dist(d: Record<string, number> | undefined): Record<string, number> | undefined {
  const out: Record<string, number> = {};
  for (const k of DMG_TYPES) if (d && d[k] > 0) out[k] = r4(d[k]);
  return Object.keys(out).length ? out : undefined;
}

export function buildItemInfo(src: DumpSource, log: (m: string) => void = console.log): { data: ItemInfoData; locaKeys: Set<number> } {
  const locaKeys = new Set<number>(Object.values(DMG_TYPE_LOCA));
  const need = (rs: InfoRow[]) => rs.forEach((r) => locaKeys.add(r[0]));

  const perks: Record<number, InfoPerk> = {};
  const perkByGuid = new Map<string, number>();
  for (const P of src.all('Perk')) {
    const id = guidTextKey(P.$guid); // тот же id, что в ItemInfo.perkIds
    const p: InfoPerk = {};
    if (P.name && P.name !== NULL_GUID) { p.n = guidTextKey(P.name); locaKeys.add(p.n); }
    if (P.description && P.description !== NULL_GUID) { p.d = guidTextKey(P.description); locaKeys.add(p.d); }
    const u = rows(P.uiValues, false);
    if (u.length) { p.u = u; need(u); }
    const dm = P.damageModifier?.isSet ? dist(P.damageModifier.distribution) : undefined;
    if (dm) p.dm = dm;
    perkByGuid.set(P.$guid, id);
    if (p.n !== undefined || p.u || p.dm) perks[id] = p;
  }

  // Типы пищи: бафф слота Food с заменой (ReplaceAtEnd) —
  // две еды одного типа не действуют вместе («Тип пищи уже действует»). Название типа — имя баффа (Мясо, Фрукт…).
  // Пищевое отравление и Масляная летаргия (isFoodPoison) — не типы. Предмет → бафф: ItemInfo.equipment.appliedBuff.
  const foodType = new Map<number, number>();
  for (const R of src.all('BuffTypeCollectionResource'))
    for (const b of R.buffs ?? [])
      if (b.slot === 'Food' && b.applyType === 'ReplaceAtEnd' && !b.isFoodPoison && b.name && b.name !== NULL_GUID)
        foodType.set(b.buffTypeId.value, guidTextKey(b.name));
  if (foodType.size !== 12) log(`item-info: типов пищи ${foodType.size} (ожидалось 12) — проверить BuffTypeCollectionResource`);
  for (const k of foodType.values()) locaKeys.add(k);
  locaKeys.add(FOOD_TYPE_LABEL);

  const items: ItemInfoData['items'] = {};
  for (const j of src.all('ItemInfo')) {
    const def: ItemInfoData['items'][number] = {};
    const buff = j.equipment?.appliedBuff;
    const ft = buff && buff !== NULL_GUID ? foodType.get(guidTextKey(buff)) : undefined;
    if (ft) def.f = ft;
    const u = rows(j.uiValues, true);
    if (u.length) { def.u = u; need(u); }
    // Значения для подстановок %k в описании (самоцветы): все uiValues по порядку, включая зависящие от уровня.
    // Масштаб WeaponPowerCreep: value + scaleFactor × powerCreepWeapon × уровень (сверено 28.11: Самоцвет сожжения
    // ур. 55 — 3 с + 0,5 × 8,25 = 7,1 с; 6 + 4,5 × 8,25 = 43). Иные функции масштаба — не выводили, такие предметы пропускаем.
    if ((j.uiValues ?? []).some((u: any) => u.isScaled)) {
      const ks = (j.uiValues as any[]).filter((u) => u.locaId?.value !== ITEM_LEVEL_LOCA).map((u) => {
        const fn = u.isScaled ? u.scaleData?.function : 'None';
        return fn === 'None' || fn === 'WeaponPowerCreep'
          ? [r4(u.value), u.isScaled ? r4(u.scaleData.scaleFactor) : 0, FORMAT[u.valueFormat] ?? 0] as [number, number, number]
          : null;
      });
      if (ks.every((k) => k)) def.k = ks as [number, number, number][];
      else log(`item-info: ${j.debugName} — неизвестная функция масштаба, подстановки не выведены`);
    }
    const ids: number[] = (j.perkReferences ?? []).map((g: string) => (g ? perkByGuid.get(g) ?? 0 : 0));
    while (ids.length && !ids[ids.length - 1]) ids.pop();
    if (ids.some((x) => x && perks[x])) def.p = ids.map((x) => (x && perks[x] ? x : 0));
    // Урон: оружие и боеприпасы (стрелы) — у тех и других damageSetup (dmgMod/speedMod/распределение по типам)
    const isAmmo = j.category === 'Ammunition' && j.damageSetup?.isSet;
    if (isAmmo || (j.category === 'Weapons' && WEAPON_SLOT.test(j.equipment?.slot ?? ''))) {
      // У луков распределение нулевое (урон по типам даёт стрела), но «Сила» лука = та же формула: сохраняем m/s с d = {}
      const d = dist(j.damageSetup?.distribution);
      if (j.damageSetup?.isSet && (d || !isAmmo)) def.w = { m: r4(j.damageSetup.dmgMod), s: r4(j.damageSetup.speedMod), d: d ?? {} };
    }
    if (Object.keys(def).length) items[j.itemId.value] = def;
  }

  // Единый порядок строк: в данных игры он у похожих предметов разный (у «Целебного зелья +» здоровье первым,
  // у «Совершенного +» — вторым). Сортируем все списки по общему рангу: чаще встречающаяся характеристика выше,
  // при равенстве — по средней позиции в данных, затем по ключу. Решение пользователя 28.11.
  const lists = [...Object.values(items).map((d) => d.u), ...Object.values(perks).map((p) => p.u)].filter((u): u is InfoRow[] => !!u);
  const freq = new Map<number, number>();
  const pos = new Map<number, number>();
  for (const u of lists) u.forEach((r, i) => {
    freq.set(r[0], (freq.get(r[0]) ?? 0) + 1);
    pos.set(r[0], (pos.get(r[0]) ?? 0) + (u.length > 1 ? i / (u.length - 1) : 0));
  });
  const rank = (k: number) => [-(freq.get(k) ?? 0), (pos.get(k) ?? 0) / (freq.get(k) ?? 1), k] as const;
  const cmp = (a: InfoRow, b: InfoRow) => {
    const x = rank(a[0]), y = rank(b[0]);
    return x[0] - y[0] || x[1] - y[1] || x[2] - y[2];
  };
  for (const u of lists) u.sort(cmp);

  log(`item-info: предметов ${Object.keys(items).length}, перков ${Object.keys(perks).length}, текстов ${locaKeys.size}`);
  return { data: { dmgTypes: DMG_TYPE_LOCA, foodTypeLabel: FOOD_TYPE_LABEL, perks, items }, locaKeys };
}

