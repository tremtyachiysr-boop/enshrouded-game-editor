// Расчёт экрана «Характеристики» персонажа. Формулы сняты с кода и данных игры (сборка 26430625),
// выведение и проверка по эталону.
// Округление игры везде одно: trunc(x + 0.5); вычисления в float32 там, где так в коде игры (Math.fround).
import type { Catalog } from '../data/catalog';
import type { StatsData } from '../data/types';
import type { CharacterData, ItemEntry } from '../save/character-view';
import { knowledgeValue, returnedEntries, type KnowledgeBlock } from '../save/knowledge-view';
import { itemArmor } from './item-info';

export type StatsPresetId = 'Default' | 'Relaxed' | 'Hard' | 'Survival';

export type StatsOptions = {
  /** Пресет сложности мира (из world_metadata; в сейве персонажа его нет). */
  preset: StatsPresetId;
  /** Активен бафф «Отдых». */
  rested: boolean;
  /** Сила источника тепла рядом (FreezingResistance_Heat_Source): 0 — нет, факел 1, костёр 2, большой костёр 4. */
  heatSource: number;
  /** Слот быстрого доступа (character.main) с оружием в руке; null — без оружия. */
  weaponSlot: number | null;
};

/** Слоты снаряжения, дающие прибавки: 5..12 (шлем..щит; слоты 0–4 — внешний вид). */
export const GEAR_SLOTS = { min: 5, max: 12 } as const;
export const SHIELD_SLOT = 12;

export type StatsResult = {
  /** Левая колонка экрана. */
  summary: {
    level: number;
    xp: number;
    /** null — в данных игры нет нужных чисел. */
    xpNeed: number | null;
    flameLevel: number;
    attrBonusFromFlame: number;
    health: number;
    mana: number;
    stamina: number;
    meleeDmgPct: number;
    rangedDmgPct: number;
    magicDmgPct: number;
    oxygen: number;
    fogResistanceLevel: number;
    fogSeconds: number;
  };
  /** Вкладка «Основы». */
  basics: {
    attributes: { constitution: number; spirit: number; endurance: number; strength: number; dexterity: number; intelligence: number };
    regen: {
      health: number; healthDelaySec: number;
      mana: number; manaDelaySec: number;
      stamina: number; staminaDelaySec: number;
    };
    misc: {
      healingPct: number;
      reviveSeconds: number;
      reviveHealPct: number;
      /** «Скопление мороза» — текущее состояние персонажа, в расчёт не входит (всегда 0). */
      freezeBuildupPct: number;
      frostResistance: number;
      frostResistSeconds: number;
      wetSeconds: number;
    };
  };
  /** Вкладка «Повреждения». */
  damage: {
    critDamagePct: number;
    critChancePct: number;
    critMeleePct: number;
    critMagicPct: number;
    critRangedPct: number;
    sneakPct: number;
    mercilessPct: number;
    backstabPct: number;
    skillShotPct: number;
    vsEnemyPct: { magical: number; melee: number; ranged: number; flying: number; undead: number; drak: number; fell: number; scavenger: number; vukah: number; wildlife: number };
    weaponPct: { oneHand: number; twoHand: number; greatsword: number; staff: number; wand: number; bow: number; dagger: number; throwable: number; unarmed: number };
    typePct: { blunt: number; cut: number; pierce: number; fire: number; ice: number; lightning: number; fog: number };
  };
  /** Вкладка «Защита». */
  defense: {
    /** null — щита нет, расчёт блока и парирования невозможен. */
    block: number | null;
    parry: number | null;
    armorPhysical: { total: number; cut: number; pierce: number; blunt: number };
    armorMagical: { total: number; fire: number; ice: number; lightning: number; fog: number };
    resistPct: { physical: number; cut: number; pierce: number; blunt: number; magical: number; fire: number; ice: number; lightning: number; fog: number; poison: number };
    /** Вклад каждой надетой вещи в броню (до множителей навыков), в порядке слотов. */
    byItem: ItemArmor[];
  };
};

/** Броня одной вещи: физ./маг. и бонусы по типам урона (перки по уровню своего улучшения). */
export type ItemArmor = {
  slot: number; itemId: number; level: number;
  physical: number; magical: number;
  cut: number; pierce: number; blunt: number; fire: number; ice: number; lightning: number; fog: number;
};

const fr = Math.fround;
/** Округление игры: trunc(x ± 0.5). */
const rnd = (x: number): number => Math.trunc(x + (x >= 0 ? 0.5 : -0.5));
/** Доля -> проценты с точностью до сотых (шум float32 убираем); без «-0». */
const pct = (x: number): number => {
  const v = Math.round(x * 10000) / 100;
  return v === 0 ? 0 : v;
};

const num = (st: StatsData, k: string): number => {
  const v = st.balancing[k];
  if (typeof v !== 'number') throw new Error(`stats.balancing.${k}: нет числа`);
  return v;
};

/** Опыт до следующего уровня (код игры 0x140E976E0); null — в данных игры нет нужных чисел (например, после патча). */
export function xpNeed(level: number, cat: Catalog): number | null {
  try {
    const v = xpNeedOf(level, cat);
    return Number.isFinite(v) ? v : null;
  } catch {
    return null;
  }
}

/** L ≤ 5 — таблица, дальше round(1.5 × xpSeedEnemy × kills(L) + xpNeededFromKnowledge). */
function xpNeedOf(level: number, cat: Catalog): number {
  const st = cat.stats;
  const L = Math.max(1, Math.trunc(level));
  const table = st.balancing.experienceNeedPerLevel as number[];
  if (L <= 5) return table[L - 1]!;
  const s = num(st, 'killToLevelUPStart'), e = num(st, 'killToLevelUPEnd');
  const kills = fr(fr(Math.abs(e - s) * fr(L / num(st, 'playerLevelMax'))) + Math.min(s, e));
  const x = fr(kills * num(st, 'xpSeedEnemy'));
  return rnd(fr(fr(fr(x * 0.5) + x) + num(st, 'xpNeededFromKnowledge')));
}

/** Блок щита качества quality и уровня L (код 0x140E77A00). */
export function itemBlock(quality: number, L: number, cat: Catalog): number {
  const st = cat.stats;
  const hp = fr(fr(fr(fr(fr(L * 3) * num(st, 'playerHealthPerAP')) * num(st, 'flameLevelMax')) / num(st, 'playerLevelMax')) + num(st, 'playerBaseHealth'));
  const htkS = num(st, 'htkStartEvp'), htkE = num(st, 'htkEndEvp');
  const htk = fr(htkS - fr((htkS - htkE) * fr(L / num(st, 'playerLevelMax'))));
  const dmg = Math.trunc(Math.abs(fr(fr(hp / htk) * num(st, 'expectedBaseDamageFactor'))));
  return rnd(fr(fr(num(st, 'playerStaminaPerAP') / num(st, 'playerHealthPerAP')) * fr(dmg * quality)));
}

/** Сила парирования при силе парирования proficiency и уровне щита L (код 0x140E77B20). */
export function parryPower(proficiency: number, L: number, enemyStaminaFactor: number, cat: Catalog): number {
  const st = cat.stats;
  const seed = num(st, 'genericWeaponSeed');
  const wd = Math.trunc(fr(fr(fr(seed * num(st, 'powerCreepWeapon')) * L) + seed));
  const g = fr(fr(L * fr(0.01)) + 1);
  let x = fr(fr(fr(num(st, 'baseCritChance') * num(st, 'critBonus')) + 1) * wd);
  for (let i = 0; i < 4; i++) x = fr(x * g);
  x = fr(x * num(st, 'epicWeaponBonus'));
  const htkS = num(st, 'htkStartPve'), htkE = num(st, 'htkEndPve');
  const htk = fr(fr(fr(L / num(st, 'playerLevelMax')) * (htkE - htkS)) + htkS);
  const enemyHp = Math.max(1, Math.trunc(fr(x * htk)));
  const enemyStamina = rnd(fr(fr(fr(num(st, 'playerStaminaPerAP') / num(st, 'playerHealthPerAP')) * enemyHp) * enemyStaminaFactor));
  return rnd(fr(fr(enemyStamina * proficiency) * num(st, 'parryToDepletion')));
}

/** Время морозоустойчивости, с, при сопротивлении морозу FR (код 0x140E90870). */
export function freezeSeconds(FR: number, bodyHeatFactor: number, cat: Catalog): number {
  const st = cat.stats;
  return (num(st, 'freezeDurationFactor') * (FR + 1) - num(st, 'freezeDurationOffset')) * bodyHeatFactor;
}

/** Наибольший уровень Пламени: все ступени Flame_Level_* выполнены. */
export const maxFlameLevel = (cat: Catalog): number => cat.stats.flameFlags.length + 1;

/**
 * Знания игрока с уровнем Пламени `level`: первые level − 1 ступеней — «выполнено» (значение 2, как ставит игра),
 * остальные выполненные ступени снимаются (запись убирается, как до улучшения у алтаря). Другие записи не трогаются.
 * `file` — знания файла: ступень, которая в файле лежала с другим значением (не «выполнено»), при снятии
 * возвращается к нему, а не убирается. Тот же блок, если менять нечего.
 */
export function withFlameLevel(k: KnowledgeBlock, cat: Catalog, level: number, file: KnowledgeBlock | null = null): KnowledgeBlock {
  const flags = cat.stats.flameFlags;
  const n = Math.max(0, Math.min(flags.length, Math.floor(level) - 1));
  const on = new Set(flags.slice(0, n));
  const off = new Set(flags.slice(n));
  let changed = false;
  // ступень, выполненная в файле, возвращается как в файле: все её копии с их значениями (повтор ключа — мод;
  // «−» мог оставить копию с другим значением)
  const fromFile = new Set([...on].filter((id) => file && knowledgeValue(file, id) === 2 && knowledgeValue(k, id) !== 2));
  for (const id of fromFile) on.delete(id);
  const entries: KnowledgeBlock['entries'] = [];
  for (const e of k.entries) {
    if (fromFile.has(e.id)) { changed = true; continue; }
    if (off.has(e.id) && e.value === 2) {
      changed = true;
      const was = file ? knowledgeValue(file, e.id) : 0;
      if (was !== 0 && was !== 2) entries.push({ id: e.id, value: was });
      continue;
    }
    if (on.has(e.id)) {
      on.delete(e.id);
      if (e.value !== 2) { changed = true; entries.push({ id: e.id, value: 2 }); continue; }
    }
    entries.push(e);
  }
  for (const id of fromFile) { entries.push(...file!.entries.filter((e) => e.id === id).map((e) => ({ ...e }))); changed = true; }
  // возвращённая ступень — всеми копиями, что были в файле (повтор ключа — мод), каждая выполнена (2)
  for (const id of on) { entries.push(...returnedEntries(file, id, () => 2)); changed = true; }
  return changed ? { ...k, entries } : k;
}

/** Уровень Пламени = 1 + число выполненных (значение 2) флагов Flame_Level_* в player_knowledge. */
export function flameLevelOf(knowledge: KnowledgeBlock, cat: Catalog): number {
  return 1 + cat.stats.flameFlags.filter((id) => knowledgeValue(knowledge, id) === 2).length;
}

const hasItem = (e: ItemEntry): boolean => e.itemId !== 0 && e.count > 0;

export function computeStats(character: CharacterData, knowledge: KnowledgeBlock, cat: Catalog, opts: StatsOptions): StatsResult {
  const st = cat.stats;
  const tpl = (k: string): number => st.playerTemplate[k] ?? 0;
  const preset = st.presets[opts.preset];
  const level = character.level;
  const flame = flameLevelOf(knowledge, cat);

  // --- Ранги узлов дерева и атрибуты от узлов ---
  const rank = new Map<number, number>();
  const nodeAttr: Record<string, number> = {};
  for (const s of character.skills) {
    if (s.rank <= 0) continue;
    rank.set(s.id, s.rank);
    const g = cat.skillNodes.get(s.id)?.attribute;
    if (g) nodeAttr[g] = (nodeAttr[g] ?? 0) + 1;
  }
  const attrPoints = (guid: string): number => (flame - 1) * num(st, 'apPerFlameLevel') + (nodeAttr[guid] ?? 0);
  const attributes = {
    constitution: attrPoints(st.attributeGuids.constitution),
    spirit: attrPoints(st.attributeGuids.spirit),
    endurance: attrPoints(st.attributeGuids.endurance),
    strength: attrPoints(st.attributeGuids.strength),
    dexterity: attrPoints(st.attributeGuids.dexterity),
    intelligence: attrPoints(st.attributeGuids.intelligence),
  };

  // --- Предметы: прямые прибавки, перки по позициям, броня ---
  const t: Record<string, number> = {};
  const add = (k: string, v: number) => { t[k] = (t[k] ?? 0) + v; };
  const perkRank = new Map<number, number>();
  const typeArmor: Record<string, number> = { cut: 0, pierce: 0, blunt: 0, fog: 0, fire: 0, ice: 0, lightning: 0 };
  let armorPhysical = 0, armorMagical = 0;
  let shield: ItemEntry | null = null;
  const byItem: ItemArmor[] = [];

  const gear = character.equipment.filter((e) => e.slot >= GEAR_SLOTS.min && e.slot <= GEAR_SLOTS.max && hasItem(e));
  const weapon = opts.weaponSlot === null ? null : character.main.find((e) => e.slot === opts.weaponSlot && hasItem(e)) ?? null;

  for (const e of [...gear, ...(weapon ? [weapon] : [])]) {
    const si = st.items[e.itemId];
    if (!si) continue;
    const isGear = e !== weapon;
    const L = e.level ?? 0;
    const own: ItemArmor = { slot: e.slot, itemId: e.itemId, level: L, physical: 0, magical: 0, cut: 0, pierce: 0, blunt: 0, fire: 0, ice: 0, lightning: 0, fog: 0 };
    const addArmor = (k: string, a: number) => {
      if (k === 'physical') armorPhysical += a;
      else if (k === 'magical') armorMagical += a;
      else if (k in typeArmor) typeArmor[k]! += a;
      else return;
      (own as Record<string, number>)[k] = ((own as Record<string, number>)[k] ?? 0) + a;
    };
    if (isGear) {
      for (const [k, v] of Object.entries(si.d ?? {})) add(k, v);
      // Броня вещи (своя + перки брони на открытых позициях) — общий расчёт с подсказкой предмета (item-info.ts).
      for (const [k, a] of Object.entries(itemArmor(si, L, e.upgradesApplied ?? 0, st))) addArmor(k, a);
      if (e.slot === SHIELD_SLOT && si.q !== undefined) shield = e;
    }
    // Перк на позиции i открывается улучшением i+1; перки сверх применённых улучшений не действуют.
    const up = e.upgradesApplied ?? 0;
    si.p?.forEach((p, i) => {
      if (!p || i >= up) return;
      if ('s' in p) add(p.s, p.v);
      else if ('n' in p) perkRank.set(p.n, (perkRank.get(p.n) ?? 0) + p.v);
      // Перк брони ('arm') учтён в itemArmor.
    });
    if (isGear && Object.entries(own).some(([k, v]) => !['slot', 'itemId', 'level'].includes(k) && v !== 0)) byItem.push(own);
  }

  // --- Эффекты навыков: k × ранг; ранг от предметов прибавляется только к купленному узлу (rank > 0) ---
  for (const [nodeId, effs] of Object.entries(st.nodeEffects)) {
    const r0 = rank.get(Number(nodeId)) ?? 0;
    if (r0 <= 0) continue;
    const r = r0 + (perkRank.get(Number(nodeId)) ?? 0);
    for (const [k, per] of effs) add(k, per * r);
  }

  // --- Левая колонка ---
  const restedMax = opts.rested
    ? st.rested.staminaMaxIncrease * (st.rested.base + Math.trunc(level / st.rested.levelDivisor))
    : 0;
  const restedRegen = opts.rested ? st.rested.staminaRechargeIncrease * level : 0;
  const health = rnd(num(st, 'playerBaseHealth') * preset.playerHealthFactor + num(st, 'playerHealthPerAP') * attributes.constitution + (t.health ?? 0));
  const mana = rnd(num(st, 'playerBaseMana') * preset.playerManaFactor + num(st, 'playerManaPerAP') * attributes.spirit + (t.mana ?? 0));
  const stamina = rnd(num(st, 'playerBaseStamina') * preset.playerStaminaFactor + num(st, 'playerStaminaPerAP') * attributes.endurance + (t.stamina ?? 0) + restedMax);
  const dmgScale = num(st, 'damageScalePerAttributePoint');
  const oxygen = rnd(num(st, 'playerBaseOxygen') * preset.playerDivingTimeFactor) + rnd(t.oxygen ?? 0);
  const fogSeconds = rnd((num(st, 'playerBaseFogResistance') + num(st, 'playerFogResistancePerFlameLevel') * flame) * preset.shroudTimeFactor) + rnd(t.fogSec ?? 0);

  // --- Мороз ---
  const frost = rnd(t.frost ?? 0) + opts.heatSource;

  // --- Повреждения ---
  const critChance = Math.min(
    (tpl('CritChance_Base') + (t.critChance ?? 0)) * tpl('CritChance_Multiplier') + tpl('CritChance_Adder'),
    tpl('CritChance_Max') || Infinity,
  );
  const critDamage = (tpl('CritDamageMod_Base') + (t.critDamage ?? 0)) * tpl('CritDamageMod_Multiplier') + tpl('CritDamageMod_Adder');
  // Скрытная/Жестокая/в спину/точный выстрел: Base × Multiplier + Adder − 1; прибавки предметов и навыков — в Adder
  // (у Жестокой предметы пишут в Base).
  const modPct = (name: string, add_: number, toBase = false): number => {
    const b = tpl(`${name}_Base`) + (toBase ? add_ : 0);
    return pct(b * tpl(`${name}_Multiplier`) + tpl(`${name}_Adder`) + (toBase ? 0 : add_) - 1);
  };
  const w = (k: string) => pct(t[k] ?? 0);

  // --- Защита ---
  let block: number | null = null;
  let parry: number | null = null;
  if (shield) {
    const si = st.items[shield.itemId]!;
    const L = shield.level ?? 0;
    block = itemBlock(si.q!, L, cat) + rnd(t.block ?? 0);
    const prof = (tpl('ParryProficiency_Base') + (t.parry ?? 0)) * (tpl('ParryProficiency_Multiplier') + (t.parryMult ?? 0)) + tpl('ParryProficiency_Adder');
    parry = parryPower(prof, L, preset.enemyStaminaFactor, cat);
  }
  const physModded = t.armorPhysMod ? rnd(armorPhysical * (1 + t.armorPhysMod)) : armorPhysical;
  const magModded = t.armorMagMod ? rnd(armorMagical * (1 + t.armorMagMod)) : armorMagical;

  return {
    summary: {
      level,
      xp: character.xp,
      xpNeed: xpNeed(level, cat),
      flameLevel: flame,
      attrBonusFromFlame: (flame - 1) * num(st, 'apPerFlameLevel'),
      health, mana, stamina,
      meleeDmgPct: pct(attributes.strength * dmgScale + (t.meleeDmg ?? 0)),
      rangedDmgPct: pct(attributes.dexterity * dmgScale + (t.rangedDmg ?? 0)),
      magicDmgPct: pct(attributes.intelligence * dmgScale + (t.magicDmg ?? 0)),
      oxygen,
      fogResistanceLevel: flame,
      fogSeconds,
    },
    basics: {
      attributes,
      regen: {
        health: rnd(tpl('Health_Recharge') + (t.hpReg ?? 0)),
        healthDelaySec: Math.max(0, tpl('Health_RechargeTimeout') + (t.hpDelay ?? 0)) / 1000,
        mana: rnd(tpl('Mana_Recharge') + (t.manaReg ?? 0)),
        manaDelaySec: Math.max(0, tpl('Mana_RechargeTimeout') + (t.manaDelay ?? 0)) / 1000,
        stamina: rnd(tpl('Stamina_Recharge') + (t.staminaReg ?? 0) + restedRegen),
        staminaDelaySec: Math.max(0, tpl('Stamina_RechargeTimeout') + (t.staminaDelay ?? 0)) / 1000,
      },
      misc: {
        healingPct: pct(t.healing ?? 0),
        reviveSeconds: Math.max(tpl('Revive_Delay_Min'), (tpl('Revive_Delay_Base') + (t.reviveDelay ?? 0)) * tpl('Revive_Delay_Mod')),
        reviveHealPct: pct(tpl('Revive_Healing_Percentage') + (t.reviveHeal ?? 0)),
        freezeBuildupPct: 0,
        frostResistance: frost,
        frostResistSeconds: rnd(freezeSeconds(frost, preset.playerBodyHeatFactor, cat)),
        wetSeconds: rnd(t.wet ?? 0),
      },
    },
    damage: {
      critDamagePct: pct(critDamage),
      critChancePct: pct(critChance),
      critMeleePct: w('critMelee'),
      critMagicPct: w('critMagic'),
      critRangedPct: w('critRanged'),
      sneakPct: modPct('DamageModSneak', t.sneak ?? 0),
      mercilessPct: modPct('DamageModMerciless', t.merciless ?? 0, true),
      backstabPct: modPct('DamageModBackstab', t.backstab ?? 0),
      skillShotPct: modPct('DamageModSkillShot', t.skillShot ?? 0),
      vsEnemyPct: {
        magical: w('vsMage'), melee: w('vsMelee'), ranged: w('vsRanged'), flying: w('vsFlying'), undead: w('vsUndead'),
        drak: w('vsDrak'), fell: w('vsFell'), scavenger: w('vsScavenger'), vukah: w('vsVukah'), wildlife: w('vsWildlife'),
      },
      weaponPct: {
        oneHand: w('wOneHand'), twoHand: w('wTwoHand'), greatsword: w('wGreatsword'), staff: w('wStaff'), wand: w('wWand'),
        bow: w('wBow'), dagger: w('wDagger'), throwable: w('wThrowable'), unarmed: w('wUnarmed'),
      },
      typePct: {
        blunt: w('dmgBlunt'), cut: w('dmgCut'), pierce: w('dmgPierce'),
        fire: w('dmgFire'), ice: w('dmgIce'), lightning: w('dmgLightning'), fog: w('dmgFog'),
      },
    },
    defense: {
      block,
      parry,
      armorPhysical: { total: physModded, cut: typeArmor.cut!, pierce: typeArmor.pierce!, blunt: typeArmor.blunt! },
      armorMagical: { total: magModded, fire: typeArmor.fire!, ice: typeArmor.ice!, lightning: typeArmor.lightning!, fog: typeArmor.fog! },
      byItem: byItem.sort((a, b) => a.slot - b.slot),
      resistPct: {
        physical: w('resPhysical'), cut: w('resCut'), pierce: w('resPierce'), blunt: w('resBlunt'),
        magical: w('resMagical'), fire: w('resFire'), ice: w('resIce'), lightning: w('resLightning'),
        fog: w('resFog'), poison: w('resPoison'),
      },
    },
  };
}
