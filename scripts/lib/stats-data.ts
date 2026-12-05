// Данные для экрана «Характеристики» (stats.json) из выгрузки игры. Только чтение выгрузки.
//
import { guidTextKey } from './fnv';
import type { DumpSource } from './dump-source';
import type { SkillNodeDef, StatItemDef, StatPerk, StatsData, StatsPreset } from '../../src/core/data/types';

/** configId прямой прибавки предмета (ItemInfo.impactValues.simple) -> ключ показателя. Только то, что есть на экране. */
const DIRECT: Record<number, string> = {
  2641674432: 'health', 3455776933: 'mana', 1875624270: 'stamina',
  3259943867: 'hpReg', 3023359791: 'hpDelay', 1309883202: 'manaReg', 2132012863: 'manaDelay',
  2720833905: 'staminaReg', 3389955020: 'staminaDelay',
  3715673289: 'wet', 1112467868: 'frost', 3608996659: 'oxygen', 3157616608: 'fogSec',
  4227397732: 'critDamage', 3649726969: 'critChance', 2048038854: 'critMelee', 2860414514: 'critRanged', 2090410214: 'critMagic',
  3462153303: 'backstab', 278558224: 'merciless', 3112721188: 'skillShot',
  1161616711: 'healing', 23638692: 'reviveDelay', 1155749581: 'reviveHeal',
  258033760: 'meleeDmg', 3235280220: 'rangedDmg', 1274037133: 'magicDmg',
  2886134951: 'wOneHand', 2074193685: 'wTwoHand', 2267746158: 'wGreatsword', 2077321813: 'wStaff', 3076634100: 'wWand',
  2667341796: 'wBow', 744108921: 'wDagger', 2724902781: 'wThrowable', 275231484: 'wUnarmed',
  3424337886: 'vsMage', 1295295697: 'vsMelee', 433602855: 'vsRanged', 2041694093: 'vsFlying',
  4049849548: 'vsUndead', 3621344423: 'vsDrak', 1908814107: 'vsFell', 3238450052: 'vsFell',
  4025188410: 'vsScavenger', 2310157827: 'vsVukah', 4056994299: 'vsVukah', 2325120255: 'vsWildlife',
  3859393887: 'dmgFire', 655527033: 'dmgFire', 597857258: 'dmgIce', 2894862768: 'dmgLightning', 264244471: 'dmgFog',
  1446272869: 'resCut', 2872567356: 'resPierce', 998369991: 'resBlunt', 3421954296: 'resPhysical', 940244219: 'resMagical',
  917318463: 'resFire', 3837844678: 'resIce', 3436602704: 'resLightning', 1707807859: 'resFog', 2502181850: 'resPoison',
  1935654120: 'parry', 3952449257: 'block',
};

/** Имя атрибута (AttributeContainerResource) -> ключ показателя; общее для перков предметов и эффектов навыков. */
const ATTR: Record<string, string> = {
  Health_Max_Adder: 'health', Mana_Max_Adder: 'mana', Stamina_Max_Adder: 'stamina',
  Health_Recharge: 'hpReg', Mana_Recharge: 'manaReg', Stamina_Recharge: 'staminaReg',
  CritChance_Adder: 'critChance', CritChance_Adder_Melee: 'critMelee', CritChance_Adder_Ranged: 'critRanged', CritChance_Adder_Magic: 'critMagic',
  CritDamageMod_Adder: 'critDamage', DamageModBackstab_Adder: 'backstab', DamageModMerciless_Adder: 'merciless',
  DamageModSneak_Adder: 'sneak', DamageModSkillShot_Adder: 'skillShot',
  DamageModAgainst_Ranged: 'vsRanged', DamageModAgainst_Melee: 'vsMelee', DamageModAgainst_Mage: 'vsMage', DamageModAgainst_Flying: 'vsFlying',
  DamageModAgainst_Faction_Skeleton: 'vsUndead', DamageModAgainst_Faction_Drak: 'vsDrak', DamageModAgainst_Faction_Fogger: 'vsFell',
  DamageModAgainst_Faction_Vukah: 'vsVukah', DamageModAgainst_Faction_Scavenger: 'vsScavenger', DamageModAgainst_Faction_Wildlife_Wildbeast: 'vsWildlife',
  DamageSusceptibility_Cut: 'resCut', DamageSusceptibility_Pierce: 'resPierce', DamageSusceptibility_Blunt: 'resBlunt',
  DamageSusceptibility_Fire: 'resFire', DamageSusceptibility_Ice: 'resIce', DamageSusceptibility_Lightning: 'resLightning',
  DamageSusceptibility_Fog: 'resFog', DamageSusceptibility_Poison: 'resPoison',
  Revive_Healing_Percentage: 'reviveHeal', Revive_Delay_Base: 'reviveDelay', HealingMod_Adder: 'healing',
  FogResistance_MaxAdder: 'fogSec',
  WeaponCategoryDamageMod_Single: 'wOneHand', WeaponCategoryDamageMod_TwoHand: 'wTwoHand', WeaponCategoryDamageMod_GreatSword: 'wGreatsword',
  WeaponCategoryDamageMod_Staff: 'wStaff', WeaponCategoryDamageMod_Wand: 'wWand', WeaponCategoryDamageMod_Bow: 'wBow',
  WeaponCategoryDamageMod_Dagger: 'wDagger', WeaponCategoryDamageMod_Throwable: 'wThrowable', WeaponCategoryDamageMod_Unarmed: 'wUnarmed',
};

/** Только для эффектов навыков (у перков таких атрибутов нет). */
const NODE_ATTR: Record<string, string> = {
  ...ATTR,
  MagicDamageMod: 'magicDmg',
  MagicDamageMod_Magical_Fire: 'dmgFire', MagicDamageMod_Magical_Ice: 'dmgIce',
  MagicDamageMod_Magical_Lightning: 'dmgLightning', MagicDamageMod_Magical_Fog: 'dmgFog',
  MeleeDamageMod_Physical_Cut: 'dmgCut', MeleeDamageMod_Physical_Blunt: 'dmgBlunt', MeleeDamageMod_Physical_Pierce: 'dmgPierce',
  ParryProficiency_Multiplier: 'parryMult', Armor_Physical_Mod: 'armorPhysMod', Armor_Magical_Mod: 'armorMagMod',
};

/** Перки без AttributeReference: имя перка -> ключ показателя (Float — доля). */
const PERK_BY_NAME: [RegExp, string][] = [
  [/^Perk_DamageMod_Fire_All/, 'dmgFire'], [/^Perk_DamageMod_Ice_All/, 'dmgIce'], [/^Perk_DamageMod_Lightning_All/, 'dmgLightning'],
  [/^Perk_DamageMod_Fog_All/, 'dmgFog'], [/^Perk_DamageMod_Blunt_All/, 'dmgBlunt'], [/^Perk_DamageMod_Cut_All/, 'dmgCut'],
  [/^Perk_DamageMod_Pierce_All/, 'dmgPierce'],
];

/** Слоты предметов, которые вообще могут влиять на экран. */
const GEAR_SLOT = /^(Armour_|Shield$)/;
const WEAPON_SLOT = /^(MeleeWeapon|RangeWeapon|MidRangeWeapon)$/;

/** ref (configId «Attribute») -> configId его значения на узле дерева (Attribute↔float, Attribute2↔Value2, Attribute3↔Value3). */
const NODE_PAIR: Record<number, number> = { 921759303: 168593383, 4261284165: 1106870070, 3850722170: 2678326661 };

const BALANCING_FIELDS = [
  'playerBaseHealth', 'playerHealthPerAP', 'playerBaseMana', 'playerManaPerAP', 'playerBaseStamina', 'playerStaminaPerAP',
  'damageScalePerAttributePoint', 'apPerFlameLevel', 'playerBaseOxygen', 'playerBaseFogResistance', 'playerFogResistancePerFlameLevel',
  'freezeDurationFactor', 'freezeDurationOffset', 'experienceNeedPerLevel', 'killToLevelUPStart', 'killToLevelUPEnd',
  'xpSeedEnemy', 'xpNeededFromKnowledge', 'playerLevelMax', 'playerLevelCap', 'flameLevelMax',
  'htkStartEvp', 'htkEndEvp', 'htkStartPve', 'htkEndPve', 'expectedBaseDamageFactor', 'genericWeaponSeed', 'powerCreepWeapon',
  'baseCritChance', 'critBonus', 'epicWeaponBonus', 'parryToDepletion',
];

/** Узлы шаблона игрока, нужные расчёту. */
const TEMPLATE_NODES = [
  'Mana_Recharge', 'Mana_RechargeTimeout', 'Stamina_Recharge', 'Stamina_RechargeTimeout', 'Health_Recharge', 'Health_RechargeTimeout',
  'CritChance_Base', 'CritChance_Multiplier', 'CritChance_Adder', 'CritChance_Max', 'CritDamageMod_Base', 'CritDamageMod_Multiplier', 'CritDamageMod_Adder',
  'DamageModSneak_Base', 'DamageModSneak_Multiplier', 'DamageModSneak_Adder',
  'DamageModMerciless_Base', 'DamageModMerciless_Multiplier', 'DamageModMerciless_Adder',
  'DamageModBackstab_Base', 'DamageModBackstab_Multiplier', 'DamageModBackstab_Adder',
  'DamageModSkillShot_Base', 'DamageModSkillShot_Multiplier', 'DamageModSkillShot_Adder',
  'Revive_Delay_Base', 'Revive_Delay_Mod', 'Revive_Delay_Min', 'Revive_Healing_Percentage',
  'ParryProficiency_Base', 'ParryProficiency_Multiplier', 'ParryProficiency_Adder',
  'HealingMod_Base', 'HealingMod_Multiplier',
];

const PRESET_FIELDS: (keyof StatsPreset)[] = [
  'playerDivingTimeFactor', 'playerBodyHeatFactor', 'enemyStaminaFactor', 'playerHealthFactor', 'playerManaFactor',
  'playerStaminaFactor', 'shroudTimeFactor',
];

const one = (src: DumpSource, folder: string, guidPrefix?: string): any => {
  for (const j of src.all(folder)) if (!guidPrefix || String(j.$guid).startsWith(guidPrefix)) return j;
  throw new Error(`Нет ${folder}/${guidPrefix ?? ''}`);
};

/** Шаблон игрока (TemplateResource): читаем отдельным файлом, весь тип не грузим. */
export const PLAYER_TEMPLATE_GUID = 'c3db66d6-89a5-4a6c-a8e3-d9a1f6009812';

const f32 = (x: number): number => Math.fround(x);
const impactNumber = (s: any): number | undefined => {
  const v = s.$value?.value;
  const n = typeof v === 'object' && v !== null ? v.value : v;
  return typeof n === 'number' ? n : undefined;
};

export function buildStats(
  src: DumpSource,
  nodes: SkillNodeDef[],
  attributeOrder: string[],
  log: (m: string) => void = console.log,
): StatsData {
  // --- Баланс ---
  const bal = one(src, 'BalancingTable', '82706b40');
  const balancing: StatsData['balancing'] = {};
  for (const k of BALANCING_FIELDS) {
    if (bal[k] === undefined) throw new Error(`BalancingTable: нет поля ${k}`);
    balancing[k] = bal[k];
  }
  const armorSetup = { offset: bal.armorSetup.offset, gradient: bal.armorSetup.gradient };

  // --- Шаблон игрока: начальные значения узлов атрибутов (dataStorage по индексу debugNames) ---
  const attrRes = one(src, 'AttributeContainerResource');
  const tplText = src.text('TemplateResource', PLAYER_TEMPLATE_GUID);
  if (!tplText) throw new Error(`Нет TemplateResource/${PLAYER_TEMPLATE_GUID}`);
  const tpl = JSON.parse(tplText);
  const tplValue = (node: string): number => {
    const a = attrRes.attributes.find((x: any) => x.debugNames.includes(node));
    if (!a) throw new Error(`Нет узла атрибута ${node}`);
    const c = tpl.components.find((x: any) => x.$type === 'keen::ecs::' + a.debugNames[0]);
    const v = c?.$value?.dataStorage?.[a.debugNames.indexOf(node)];
    if (typeof v !== 'number') throw new Error(`Нет значения шаблона для ${node}`);
    return v;
  };
  const playerTemplate: Record<string, number> = {};
  for (const n of TEMPLATE_NODES) playerTemplate[n] = tplValue(n);

  // --- Пресеты сложности ---
  const presetsRes = one(src, 'GameSettingsPresetsResource');
  const presets = {} as StatsData['presets'];
  for (const id of ['Default', 'Relaxed', 'Hard', 'Survival'] as const) {
    const p = presetsRes.presets.find((x: any) => x.presetId === id);
    if (!p) throw new Error(`Нет пресета ${id}`);
    const out = {} as StatsPreset;
    for (const f of PRESET_FIELDS) {
      if (typeof p.settings[f] !== 'number') throw new Error(`Пресет ${id}: нет ${f}`);
      out[f] = p.settings[f];
    }
    presets[id] = out;
  }

  // --- Флаги уровня Пламени ---
  const flame: { level: number; id: number }[] = [];
  for (const j of src.all('RecipeRegistryResource')) {
    for (const r of j.recipes) {
      const m = /^Flame_Level_(\d+)_to_(\d+)/.exec(r.debugName ?? '');
      if (m) flame.push({ level: Number(m[1]), id: r.recipeId.value });
    }
  }
  flame.sort((a, b) => a.level - b.level);
  flame.forEach((f, i) => { if (f.level !== i + 1) throw new Error('Flame_Level: пропуск в нумерации'); });
  const flameFlags = flame.map((f) => f.id);

  // --- Бафф «Отдых»: ImpactProgram 91715e7c ---
  const rp = one(src, 'ImpactProgram', '91715e7c');
  // без Buffer: этот код работает и в фоновом потоке окна программы (там нет Node)
  const data = new DataView(Uint8Array.from(rp.data as number[]).buffer);
  const rpVal = (name: string): number => {
    const l = rp.dataLayout.find((x: any) => x.dbgName === name + '::value');
    if (!l) throw new Error(`Бафф «Отдых»: нет ${name}`);
    return data.getInt32(l.offsetInBytes, true);
  };
  // Стек программы: Stamina_Max_Adder += Stamina_Max_Increase × (5 + Level div 2); Stamina_Recharge += Stamina_Recharge_Increase × Level.
  const rested = {
    staminaMaxIncrease: rpVal('Stamina_Max_Increase'),
    staminaRechargeIncrease: rpVal('Stamina_Recharge_Increase'),
    base: rpVal('5'),
    levelDivisor: rpVal('2'),
  };

  // --- Атрибуты узлов дерева ---
  const names = ['constitution', 'spirit', 'endurance', 'strength', 'dexterity', 'intelligence'] as const;
  const attributeGuids = {} as StatsData['attributeGuids'];
  names.forEach((n, i) => { attributeGuids[n] = attributeOrder[i]!; });

  // --- Имена атрибутов по хэшу guid ---
  const attrName = new Map<number, string>();
  for (const a of attrRes.attributes) a.ids.forEach((id: any, i: number) => attrName.set(id.value, a.debugNames[i]));
  const nameOfRef = (guid: string): string | undefined => attrName.get(guidTextKey(guid));

  // --- Перки ---
  const skipped = new Map<string, number>();
  const skip = (what: string) => skipped.set(what, (skipped.get(what) ?? 0) + 1);
  const perkConv = new Map<string, StatPerk | null>();
  const nodeIds = new Set(nodes.map((n) => n.id));
  for (const P of src.all('Perk')) {
    const simple: any[] = P.impactValues?.simple ?? [];
    const dn: string = P.debugName ?? '';
    let out: StatPerk | null = null;
    if (P.perkArmorSetup?.isSet) {
      const arm: Record<string, number> = {};
      for (const [k, v] of Object.entries<number>(P.perkArmorSetup.distribution)) if (v) arm[k] = v;
      out = Object.keys(arm).length ? { arm } : null;
    } else if (dn.startsWith('Perk_Skill_Level')) {
      const node = simple.find((c) => String(c.$type).endsWith('SkillIdConfig'))?.$value.value.value;
      const lv = simple.find((c) => String(c.$type).endsWith('Sint32ImpactConfig'))?.$value.value;
      if (typeof node === 'number' && nodeIds.has(node) && typeof lv === 'number') out = { n: node, v: lv };
    } else {
      const ref = simple.find((c) => String(c.$type).endsWith('AttributeReferenceConfig'));
      const val = simple.filter((c) => /(Float|Sint32)ImpactConfig$/.test(String(c.$type))).map(impactNumber).find((x) => x !== undefined);
      if (ref && val !== undefined) {
        const an = nameOfRef(ref.$value.value);
        const key = an ? ATTR[an] : undefined;
        if (key) out = { s: key, v: val };
        else skip(an ? `perk:${an}` : 'perk:?');
      } else if (!ref) {
        const hit = PERK_BY_NAME.find(([re]) => re.test(dn));
        const fv = simple.filter((c) => String(c.$type).endsWith('FloatImpactConfig')).map(impactNumber).find((x) => x !== undefined);
        if (hit && fv !== undefined) out = { s: hit[1], v: fv };
        else if (!/^Perk_Damage_/.test(dn)) skip(`perk:${dn.replace(/_T\d+$/, '')}`);
      }
    }
    perkConv.set(P.$guid, out);
  }

  // --- Предметы ---
  const items: Record<number, StatItemDef> = {};
  const unknownCfg = new Map<number, number>();
  for (const j of src.all('ItemInfo')) {
    const slot: string = j.equipment?.slot ?? '';
    const gear = GEAR_SLOT.test(slot);
    if (!gear && !WEAPON_SLOT.test(slot)) continue;
    const def: StatItemDef = {};
    if (gear) {
      const d: Record<string, number> = {};
      for (const s of j.impactValues?.simple ?? []) {
        if (!/(Float|Sint32|Uint32)ImpactConfig$/.test(String(s.$type))) continue;
        const cfg = s.$value.configId.value as number;
        const key = DIRECT[cfg];
        const n = impactNumber(s);
        if (key && n !== undefined) d[key] = (d[key] ?? 0) + n;
        else if (!key) unknownCfg.set(cfg, (unknownCfg.get(cfg) ?? 0) + 1);
      }
      if (Object.keys(d).length) def.d = d;
      if (j.armorSetup?.isSet) {
        const arm: Record<string, number> = {};
        for (const [k, v] of Object.entries<number>(j.armorSetup.distribution)) if (v) arm[k] = v;
        if (Object.keys(arm).length) def.arm = arm;
      }
      if (j.blockSetup?.isSet) def.q = j.blockSetup.quality;
    }
    const perks: (StatPerk | null)[] = (j.perkReferences ?? []).map((g: string) => (g ? perkConv.get(g) ?? null : null));
    if (perks.some((p) => p)) def.p = perks;
    if (def.d || def.arm || def.q !== undefined || def.p) items[j.itemId.value] = def;
  }

  // --- Эффекты навыков ---
  const nodeEffects: StatsData['nodeEffects'] = {};
  const nodeSkipped: string[] = [];
  const skillTree = one(src, 'SkillTreeResource');
  for (const n of skillTree.nodes) {
    if (n.type === 'Attribute' || n.type === 'Root') continue;
    const refs = (n.configValues?.simple ?? []).filter((s: any) => String(s.$type).endsWith('AttributeReferenceConfig'));
    const eff: [string, number][] = [];
    for (const r of refs) {
      const scaledCfg = NODE_PAIR[r.$value.configId.value];
      const sc = (n.configValues.scaled ?? []).find((s: any) => s.$value.configId.value === scaledCfg);
      const an = nameOfRef(r.$value.value);
      const key = an ? NODE_ATTR[an] : undefined;
      const simpleScaled = sc && sc.$value.function === 'Linear' && sc.$value.source?.sourceEntity === 'Self';
      if (key && simpleScaled) eff.push([key, f32(sc.$value.scaleFactor)]);
      else if (an && !/Mod_Magical|Mod_Physical|Movement|Tool|Stamina|Fishing|Totem|Skeleton|Charge|Aggro|Target|Rested/.test(an)) {
        nodeSkipped.push(`${n.id.value}:${an}`);
      }
    }
    if (eff.length) nodeEffects[n.id.value] = eff;
  }

  log(`stats: предметов ${Object.keys(items).length}, узлов с эффектами ${Object.keys(nodeEffects).length}`);
  log(`stats: пропущенные перки (атрибуты вне экрана): ${[...skipped].map(([k, v]) => `${k}×${v}`).join(', ')}`);
  log(`stats: configId предметов вне списка экрана (число предметов): ${[...unknownCfg].sort((a, b) => b[1] - a[1]).slice(0, 25).map(([k, v]) => `${k}×${v}`).join(', ')}`);
  if (nodeSkipped.length) log(`stats: узлы с эффектом вне экрана/неподдержанным: ${nodeSkipped.join(', ')}`);

  return { balancing, armorSetup, playerTemplate, presets, flameFlags, rested, attributeGuids, items, nodeEffects };
}

