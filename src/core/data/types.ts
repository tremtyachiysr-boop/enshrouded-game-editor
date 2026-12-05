/** Пять слотов брони (голова, тело, руки, ноги, ступни) — в этом порядке. */
export const ARMOR_SLOTS = ['Armour_Head', 'Armour_UpperBody', 'Armour_Arms', 'Armour_LowerBody', 'Armour_Feet'] as const;

export type ItemDef = {
  id: number;
  guid: string;
  debugName: string;
  category: string;
  rarity: string;
  maxStack: number;
  /** Слот предмета из ItemInfo.slot (например Armour_Head); по нему отличают снаряжение от рюкзака. */
  slot?: string;
  levelMin?: number;
  levelMax?: number;
  nameKey?: number;
  descKey?: number;
  /**
   * Форма записи экземпляра (research.md 29.11): шаблон pidEntity. Нет поля — у записи нет полей (складываемое, ключи,
   * планеры, рюкзаки). base — без прочности (броня, кольца, часть оружия), dur — с прочностью, fuel — жидкость.
   */
  tpl?: 'base' | 'dur' | 'fuel';
  /** fuel: ёмкость жидкости, maxFuelCharges × waterChargeAmount. */
  liquidMax?: number;
  /** dur: множитель прочности K = A × B (impactValues 1753095300 × durabilityMod категории оружия); нет — 1. */
  durMul?: number;
  /** generateRarity: редкость экземпляра — любая, кроме noRarity; иначе только каталожная. */
  genRarity?: 1;
  /** Запрещённые редкости (индексы 0 Common … 4 Legendary), disableRarityGeneration. */
  noRarity?: number[];
  /** Биты по индексу редкости: у предмета есть перк на этой позиции (perkReferences[i]). */
  perkMask?: number;
  /** gemSlotOverride.isSet: у оружия всегда есть гнездо камня. */
  gemOverride?: 1;
  /** Игра даёт красить: itemColorCombinationSetup.isSet и нет флага IsNonTintable (иначе «Этот предмет нельзя окрасить»). */
  paint?: 1;
};

/** Семейство предметов окна выбора (подраздел группы: «Голова», «Кровати», «Здоровье»); parent* — вкладка меню крафта над подразделом. */
export type FamilyDef = { group: string; ru: string; en: string; parentRu?: string; parentEn?: string };

/** Числа игры для правил предмета (item-rules.json; BalancingTable). */
export type ItemRules = {
  durabilityStart: number;
  durabilityGrowth: number;
  /** Множитель прочности по редкости, Common … Legendary. */
  rarityDurabilityMod: number[];
  waterChargeAmount: number;
  itemLevelCap: number;
};

export type SkillNodeDef = {
  id: number;
  type: 'Root' | 'Attribute' | 'PassiveSkill' | 'ActiveSkill';
  x: number;
  y: number;
  cost: number;
  maxLevel: number;
  nameKey: number;
  descKey: number;
  perLevelKey?: number;
  /**
   * Числа для %k в описании: [значение, прирост за ранг, формат (0 число, 1 доля, 2 секунды), метки (1 метры, 2 не читает программа узла)].
   * У узлов типа Attribute нет: там число — прибавка за очко из BalancingTable.
   */
  k?: number[][];
  /** GUID текстур иконки (iconActive/iconInactive.image из выгрузки); только у активных навыков. */
  icon?: { active: string; inactive: string };
  classAlignment: string;
  /** GUID атрибута, который даёт узел типа Attribute (за +1 к Телосложению, Духу и т.д.). */
  attribute?: string;
  /** Соседи по links[] без учёта направления. */
  links: number[];
};

/** Источник очков навыка: Корень Мглы (1 очко) или Колодец эликсира (3 очка). */
export type PointFlagDef = {
  id: number;
  points: 1 | 3;
  kind: 'root' | 'well';
  /** Регион 1..7 (I..VII), чьё достижение «все Корни/Колодцы» требует этот флаг; null — ни в одном. */
  region: number | null;
  /** dbgName достижения «первый Колодец» (только у одного флага). */
  achievement?: string;
};
/** Достижение региона: срабатывает, когда выставлены все requiredFlags. */
export type RegionDef = {
  id: number;
  nameRu: string;
  nameEn: string;
  achievementId: string;
  requiredFlags: number[];
};
export type KnowledgeDef = { skillPointFlags: PointFlagDef[]; regions: RegionDef[] };

/** Цвет из конфига интерфейса игры: каналы 0..255, a — прозрачность 0..255, intensity — множитель яркости. */
export type UiColor = { r: number; g: number; b: number; a: number; intensity: number };
export type UiNodeKind = 'root' | 'attribute' | 'passive' | 'active';
export type UiNodeConfig = {
  /** Номинальная ширина узла в единицах дерева. */
  width: number;
  glowScale: number;
  focusScale: number;
  /** Имена текстур (ключи manifest.ui); null — текстуры нет. */
  textures: { inreach: string | null; outofreach: string | null; activated: string | null; muted: string | null; glow: string | null };
};
export type UiLinkPart = { thickness: [number, number]; texture: string | null; tint: UiColor; alphaScale: [number, number] };
export type UiLinkConfig = { core: UiLinkPart; glow: UiLinkPart };
export type UiAlignment = 'mage' | 'warrior' | 'ranger' | 'neutral';
export type UiClassHint = { labelKey: number; isPrimary: boolean; color: UiColor; degrees: number; distance: number };
/** Часть конфига экрана дерева навыков из FbUiBundle (menu.skilltree). */
export type SkillTreeUi = {
  backgroundColor: UiColor;
  bgLayers: { texture: string | null; size: number; parallax: number; tint: UiColor }[];
  ring: { texture: string | null; radius: number };
  iconScale: number;
  nodes: Record<UiNodeKind, UiNodeConfig>;
  glowColors: Record<UiAlignment, { idle: UiColor; activated: UiColor }>;
  links: { active: UiLinkConfig; candidate: UiLinkConfig; inactive: UiLinkConfig };
  classHints: UiClassHint[];
  /** Атрибуты в порядке показа в игре; nameKey — ключ имени. */
  attributes: { guid: string; nameKey: number }[];
  /** Базовое значение каждого атрибута у персонажа без узлов. */
  baseAttribute: number;
};

/** Перк предмета на своей позиции (перк i открывается улучшением i+1). */
export type StatPerk =
  | { s: string; v: number } // прибавка к показателю экрана (ключ — см. STAT_KEYS в scripts/build-data.ts)
  | { arm: Record<string, number> } // доли брони перка (cut/pierce/blunt/fog/fire/ice/lightning)
  | { n: number; v: number }; // +v к рангу узла дерева (Perk_Skill_Level_*)

/** Данные предмета для экрана «Характеристики» (только то, что учитывает расчёт). */
export type StatItemDef = {
  /** Прямые прибавки impactValues: ключ показателя -> сумма. */
  d?: Record<string, number>;
  /** armorSetup.distribution (если isSet), только ненулевые доли. */
  arm?: Record<string, number>;
  /** blockSetup.quality щита. */
  q?: number;
  /** Перки по позициям; null — перк без влияния на экран. */
  p?: (StatPerk | null)[];
};

export type StatsPreset = {
  playerDivingTimeFactor: number;
  playerBodyHeatFactor: number;
  enemyStaminaFactor: number;
  playerHealthFactor: number;
  playerManaFactor: number;
  playerStaminaFactor: number;
  shroudTimeFactor: number;
};

/** Данные для расчёта экрана «Характеристики» (stats.json). */
export type StatsData = {
  /** Поля BalancingTable (числа и experienceNeedPerLevel), armorSetup — отдельно. */
  balancing: Record<string, number | number[]>;
  armorSetup: { offset: number; gradient: number };
  /** Начальные значения узлов атрибутов из шаблона игрока (1_Player). */
  playerTemplate: Record<string, number>;
  presets: Record<'Default' | 'Relaxed' | 'Hard' | 'Survival', StatsPreset>;
  /** id знаний Flame_Level_N_to_N+1_* по порядку; уровень Пламени = 1 + число флагов со значением 2. */
  flameFlags: number[];
  /** Бафф «Отдых» (ImpactProgram 91715e7c). */
  rested: { staminaMaxIncrease: number; staminaRechargeIncrease: number; base: number; levelDivisor: number };
  /** guid атрибута узла дерева -> первичный атрибут. */
  attributeGuids: Record<'constitution' | 'spirit' | 'endurance' | 'strength' | 'dexterity' | 'intelligence', string>;
  items: Record<number, StatItemDef>;
  /** Простые эффекты навыков: id узла -> [[ключ показателя, прибавка за ранг]]. */
  nodeEffects: Record<number, [string, number][]>;
};

/** Строка характеристики из ItemInfo.uiValues / Perk.uiValues: [ключ подписи, значение, формат, со знаком]. Формат: 0 число, 1 проценты, 2 длительность (мс), 3 миллисекунды, 4 дробное. */
export type InfoRow = [loca: number, value: number, fmt: number, signed: 0 | 1];

/** Перк предмета для подсказки (по id из ItemInfo.perkIds). */
export type InfoPerk = {
  /** Ключ названия и описания. */
  n?: number;
  d?: number;
  /** Строки характеристик перка (без зависящих от уровня). */
  u?: InfoRow[];
  /** Доли базового урона оружия по типам (Perk.damageModifier). */
  dm?: Record<string, number>;
};

/** Данные подсказки предмета (item-info.json). */
export type ItemInfoData = {
  /** Тип урона -> ключ названия. */
  dmgTypes: Record<string, number>;
  /** Ключ строки «Тип» (подпись типа пищи). */
  foodTypeLabel: number;
  perks: Record<number, InfoPerk>;
  items: Record<number, {
    /** Строки характеристик (без «Уровня предмета»). */
    u?: InfoRow[];
    /** id перков по позициям (0 — перка нет). */
    p?: number[];
    /** Оружие: множители урона (dmgMod, speedMod) и распределение по типам урона. */
    w?: { m: number; s: number; d: Record<string, number> };
    /** Подстановки %k в описании (самоцветы): [значение, множитель WeaponPowerCreep (0 — не масштабируется), формат]. */
    k?: [value: number, factor: number, fmt: number][];
    /** Тип пищи: ключ названия («Мясо», «Фрукт»…); две еды одного типа не действуют вместе. */
    f?: number;
  }>;
};

/** Ингредиент рецепта: конкретный предмет или «любой из категории» (inputCategories реестра). */
export type RecipeInput = { item: number; count: number; category?: undefined } | { category: number; count: number; item?: undefined };

/** Рецепт для вкладки «Рецепты» (src/data/recipes.json, scripts/lib/recipe-data.ts). */
export type RecipeDef = {
  id: number;
  /** debugName рецепта в выгрузке (для поиска и отладки). */
  name: string;
  /** workshopId; 0 — ремесло в инвентаре. */
  station: number;
  out: { item: number; count: number }[];
  input: RecipeInput[];
  /** Индексы в RecipeData.flags: флаги знаний, которые нужны, чтобы игра показала рецепт. */
  flags: number[];
  /** Внешние условия, которые редактор не меняет: уровень Пламени, число/уровень алтарей, уровень игрока, NPC, инвентарь. */
  flame?: number;
  /** Рецепт виден, только пока уровень Пламени не выше этого (ступени заклинаний ручного крафта). */
  flameMax?: number;
  altars?: number;
  altarLevel?: number;
  playerLevel?: number;
  npc?: boolean;
  inventory?: boolean;
  /** Рецепт события (Лунный Новый год, Хэллоуин, годовщина…): в обычной игре открывается только через событие. */
  event?: boolean;
  cooking?: boolean;
  upgrade?: boolean;
};

export type RecipeStation = { id: number; ru: string; en: string; item?: number; npc?: boolean };

export type RecipeData = {
  /** [id флага, маска битов, где лежит: 1 — знания игрока, 2 — знания мира, 3 — оба]. */
  flags: [number, number, number][];
  stations: RecipeStation[];
  /** id категории ингредиента -> предметы, любой из которых подходит. */
  categories: Record<number, number[]>;
  recipes: RecipeDef[];
};
