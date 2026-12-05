// Сборка каталогов редактора (src/data/*.json) из выгрузки игры. Чистая функция над DumpSource: работает и в Node, и в окне программы.
import { guidTextKey } from './fnv';
import type { DumpSource } from './dump-source';
import { buildStats, PLAYER_TEMPLATE_GUID } from './stats-data';
import { buildItemInfo } from './item-info-data';
import { buildItemShape, FUEL_PIDE } from './item-shape-data';
import { buildItemFamilies } from './item-family-data';
import { buildRecipes } from './recipe-data';
import type { ItemDef, SkillNodeDef, KnowledgeDef, SkillTreeUi, UiColor, UiLinkConfig, UiLinkPart, UiNodeConfig } from '../../src/core/data/types';

/** Версия игры, на которой сейвы редактора проверены в игре (вручную). */
export const VERIFIED_BUILD = 1317040;

/** Типы ресурсов, которые сборщики читают целиком (через `all`): их программа выгружает из игры заранее. */
export const REQUIRED_TYPES: string[] = [
  'ItemInfo', 'ImpactProgram', 'SkillTreeResource', 'GameKnowledgeResource', 'AchievementDefinitionResource',
  'GameKnowledgeQueryResourceDb', 'GameKnowledgeQueryTriggerResource', 'Perk', 'FbUiBundle', 'BalancingTable',
  'ItemRegistryResource', 'RecipeRegistryResource', 'BuffTypeCollectionResource', 'WorkshopRegistryResource',
  'GameSettingsPresetsResource', 'AttributeContainerResource',
];
/** Отдельные ресурсы больших типов, которые читаются через `text` (тип целиком не нужен). */
export const REQUIRED_TEXTS: { type: string; guids: string[] }[] = [
  { type: 'TemplateResource', guids: [...FUEL_PIDE, PLAYER_TEMPLATE_GUID] },
];

export function buildEditorData(
  src: DumpSource,
  meta: { build: number; steamBuild: number; verifiedBuild: number },
  log: (m: string) => void = () => {},
): Record<string, unknown> {
  const NULL_GUID = '00000000-0000-0000-0000-000000000000';

  const shape = buildItemShape(src);
  const items: ItemDef[] = [];
  for (const j of src.all('ItemInfo')) {
    const it: ItemDef = {
      id: j.itemId.value,
      guid: j.$guid,
      debugName: j.debugName ?? '',
      category: j.category ?? '',
      rarity: j.rarity ?? '',
      maxStack: j.maxStackSize ?? 0,
    };
    const slot = j.equipment?.slot; // слот лежит во вложенном объекте equipment
    if (slot && slot !== 'Invalid') it.slot = slot;
    if (j.itemLevelRange) {
      it.levelMin = j.itemLevelRange.minLevel;
      it.levelMax = j.itemLevelRange.maxLevel;
    }
    if (j.name && j.name !== NULL_GUID) it.nameKey = guidTextKey(j.name);
    if (j.description && j.description !== NULL_GUID) it.descKey = guidTextKey(j.description);
    shape.apply(j, it);
    items.push(it);
  }
  items.sort((a, b) => a.id - b.id);

  /** configId «радиуса в метрах» (одинаков у всех навыков с «%k м.»): в описании его место определяет текст, а не порядок. */
  const CFG_METERS = 1815063917;
  const K_FORMAT: Record<string, number> = { Normal: 0, Percentage: 1, Duration: 2 };
  const r6 = (x: number): number => Math.round(x * 1e6) / 1e6;
  /** configId, которые читает программа эффекта узла (ImpactProgram.dataLayout); остальные значения узла — только для подсказки. */
  // Последняя по порядку имён часть с этим guid побеждает.
  const programFiles = new Map<string, any>([...src.all('ImpactProgram')].map((p: any) => [String(p.$guid), p]));
  function programConfigs(guid: string): Set<number> {
    const used = new Set<number>();
    const p = programFiles.get(guid);
    if (!p) return used;
    for (const d of p.dataLayout ?? []) if (d.configId?.value) used.add(d.configId.value);
    return used;
  }
  /**
   * Числа для %k описания узла (без ссылок на атрибуты/шаблоны и без значений «от корня»): простые — по порядку массива,
   * затем масштабируемые по рангу. Запись: [значение, прирост за ранг, формат (0 число, 1 доля, 2 секунды), метки (1 метры, 2 не читает программа)].
   */
  function nodeValues(n: any): number[][] {
    const used = n.impactReference ? programConfigs(n.impactReference) : new Set<number>();
    const out: number[][] = [];
    const add = (c: any, scaled: boolean) => {
      const v = c.$value;
      if (/AttributeReferenceConfig$|TemplateImpactConfig$|AttackCategoryMaskConfig$/.test(c.$type)) return;
      if (scaled && v.source?.sourceEntity !== 'Self') return;
      if (scaled && v.function !== 'Linear') throw new Error(`Узел ${n.id.value}: функция ${v.function}`);
      const fmt = K_FORMAT[v.valueFormat];
      if (fmt === undefined) throw new Error(`Узел ${n.id.value}: формат ${v.valueFormat}`);
      const cfg = v.configId.value;
      out.push([scaled ? 0 : r6(v.value), scaled ? r6(v.scaleFactor) : 0, fmt, (cfg === CFG_METERS ? 1 : 0) | (used.has(cfg) ? 0 : 2)]);
    };
    for (const c of n.configValues?.simple ?? []) add(c, false);
    for (const c of n.configValues?.scaled ?? []) add(c, true);
    return out;
  }

  const nodes: SkillNodeDef[] = [];
  for (const j of src.all('SkillTreeResource')) {
    const adj = new Map<number, Set<number>>();
    const add = (a: number, b: number) => {
      if (!adj.has(a)) adj.set(a, new Set());
      adj.get(a)!.add(b);
    };
    for (const l of j.links) {
      add(l.sourceNode.value, l.targetNode.value);
      add(l.targetNode.value, l.sourceNode.value);
    }
    for (const n of j.nodes) {
      const def: SkillNodeDef = {
        id: n.id.value,
        type: n.type,
        x: n.uiPosition.x,
        y: n.uiPosition.y,
        cost: n.costs,
        maxLevel: n.maxLevel,
        nameKey: n.name.value,
        descKey: n.description.value,
        classAlignment: n.classAlignment,
        links: [...(adj.get(n.id.value) ?? [])].sort((a, b) => a - b),
      };
      if (n.type === 'Attribute') {
        const ref = (n.configValues?.simple ?? []).find((c: any) => String(c.$type).endsWith('AttributeReferenceConfig'));
        if (ref) def.attribute = ref.$value.value;
      }
      if (n.perLevelEffectDescription?.value) def.perLevelKey = n.perLevelEffectDescription.value;
      if (n.type !== 'Attribute') {
        const k = nodeValues(n);
        if (k.length) def.k = k;
      }
      const ia = n.iconActive?.image;
      const ii = n.iconInactive?.image;
      if (ia && ii) def.icon = { active: ia, inactive: ii };
      nodes.push(def);
    }
  }
  nodes.sort((a, b) => a.id - b.id);

  const flags: KnowledgeDef['skillPointFlags'] = [];
  const achievementMap = new Map<number, number>(); // achievementId (число) -> knowledgeId
  for (const j of src.all('GameKnowledgeResource')) {
    for (const v of j.playerKnowledge.values) {
      const p = v.unlockedSkillPoints;
      if (p > 0) {
        if (p !== 1 && p !== 3) throw new Error(`Неожиданное число очков: ${p}`);
        flags.push({ id: v.id.id.value, points: p, kind: p === 1 ? 'root' : 'well', region: null });
      }
    }
    for (const a of j.achievements ?? []) achievementMap.set(a.achievementId.value, a.knowledgeId.id.value);
  }
  flags.sort((a, b) => a.id - b.id);

  // Достижения: числовой id -> dbgName.
  const achievementNames = new Map<number, string>();
  for (const j of src.all('AchievementDefinitionResource')) {
    for (const a of j.achievements ?? []) achievementNames.set(a.id.value, a.dbgName);
  }

  // Запросы знаний: queryId -> запрос.
  const queries = new Map<number, any>();
  for (const j of src.all('GameKnowledgeQueryResourceDb')) {
    for (const q of j.queries) queries.set(q.queryId.id.value, q);
  }

  /**
   * Разворачивает запрос в множество знаний, которые должны быть выставлены.
   * Поддержан только AND из SimpleBool (Equals 1) без инверсий и вложенных запросов;
   * всё остальное — ошибка (чтобы не угадывать при смене структуры игры).
   */
  function requiredKnowledge(queryId: number): number[] {
    const q = queries.get(queryId);
    if (!q) throw new Error(`Запрос ${queryId} не найден`);
    if (q.type !== 'AND' || q.invertResult) throw new Error(`Запрос ${queryId}: ожидался AND без инверсии (${q.type})`);
    const out: number[] = [];
    for (const a of q.actions) {
      const c = a.query;
      if (a.type !== 'Knowledge' || c.type !== 'SimpleBool' || c.compareOperator !== 'Equals' || c.compareValue !== 1 || a.invertResult) {
        throw new Error(`Запрос ${queryId}: неподдерживаемое условие ${a.name}`);
      }
      const id = c.knowledgeOrQueryId.value;
      if (queries.has(id)) throw new Error(`Запрос ${queryId}: вложенный запрос ${id}`);
      out.push(id);
    }
    return out;
  }

  // Регионы I..VII: достижение -> знание региона -> запрос в GameKnowledgeQueryTriggerResource.
  const REGION_META = [
    { id: 1, biome: '01', nameRu: 'Земли источников', nameEn: 'Springlands' },
    { id: 2, biome: '02', nameRu: 'Разгульный лес', nameEn: 'Revelwood' },
    { id: 3, biome: '03', nameRu: 'Нагорья кочевника', nameEn: 'Nomad Highlands' },
    { id: 4, biome: '04', nameRu: 'Хворостовые пустоши', nameEn: 'Kindlewastes' },
    { id: 5, biome: '05', nameRu: 'Альбаневские вершины', nameEn: 'Albaneve Summits' },
    { id: 6, biome: '06', nameRu: 'Бухта дымчатых вод', nameEn: 'Veilwater Basin' },
    { id: 7, biome: '07', nameRu: 'Колыбель Пламени', nameEn: "Cinder's Cradle" },
  ];
  // знание региона -> id запроса (триггер: unlockKnowledge региона при выполнении query).
  const regionQueryByKnowledge = new Map<number, number>();
  for (const j of src.all('GameKnowledgeQueryTriggerResource')) {
    for (const w of [...(j.worldQueries ?? []), ...(j.playerQueries ?? [])]) {
      for (const u of w.unlockKnowledge ?? []) regionQueryByKnowledge.set(u.knowledgeId.id.value, w.query.knowledgeOrQueryId.value);
    }
  }
  const achievementByName = new Map([...achievementNames].map(([id, n]) => [n, id]));
  const flagById = new Map(flags.map((f) => [f.id, f]));
  const regions: KnowledgeDef['regions'] = [];
  for (const m of REGION_META) {
    const achName = `Achievement_Wells_defeated_all_Shroudroots_Biome${m.biome}`;
    const achNum = achievementByName.get(achName);
    if (achNum === undefined) throw new Error(`Нет достижения ${achName}`);
    const knowledgeId = achievementMap.get(achNum);
    if (knowledgeId === undefined) throw new Error(`Нет знания для ${achName}`);
    const queryId = regionQueryByKnowledge.get(knowledgeId);
    if (queryId === undefined) throw new Error(`Нет триггера для знания ${knowledgeId}`);
    const required = requiredKnowledge(queryId).filter((id) => flagById.has(id));
    for (const id of required) {
      const f = flagById.get(id)!;
      if (f.region !== null) throw new Error(`Флаг ${id} уже в регионе ${f.region}`);
      f.region = m.id;
    }
    regions.push({ id: m.id, nameRu: m.nameRu, nameEn: m.nameEn, achievementId: achName, requiredFlags: required });
  }
  // «Первый Колодец»: достижение с одним флагом-Колодцем.
  {
    const name = 'Achievement_Wells_defeated_1st_Well_Shroudroot';
    const kid = achievementMap.get(achievementByName.get(name)!);
    const f = kid === undefined ? undefined : flagById.get(kid);
    if (!f || f.kind !== 'well') throw new Error('Не найден флаг достижения первого Колодца');
    f.achievement = name;
  }
  const knowledge: KnowledgeDef = { skillPointFlags: flags, regions };

  // Бонус к рангам узлов от снаряжения: ItemInfo.perkReferences[] -> Perk_Skill_Level_* (SkillIdConfig = узел, Sint32 = уровни).
  // Повтор перка у предмета складывается.
  const skillLevelPerk = new Map<string, [number, number]>();
  for (const j of src.all('Perk')) {
    if (!String(j.debugName ?? '').startsWith('Perk_Skill_Level')) continue;
    const simple: any[] = j.impactValues?.simple ?? [];
    const node = simple.find((c) => String(c.$type).endsWith('SkillIdConfig'))?.$value.value.value;
    const levels = simple.find((c) => String(c.$type).endsWith('Sint32ImpactConfig'))?.$value.value;
    if (typeof node !== 'number' || typeof levels !== 'number') throw new Error(`Перк ${j.debugName}: нет узла или уровней`);
    if (!nodes.some((n) => n.id === node)) throw new Error(`Перк ${j.debugName}: неизвестный узел ${node}`);
    skillLevelPerk.set(j.$guid, [node, levels]);
  }
  const itemSkillBonus: Record<number, [number, number][]> = {};
  for (const j of src.all('ItemInfo')) {
    const sum = new Map<number, number>();
    for (const g of j.perkReferences ?? []) {
      const p = skillLevelPerk.get(g);
      if (p) sum.set(p[0], (sum.get(p[0]) ?? 0) + p[1]);
    }
    if (sum.size) itemSkillBonus[j.itemId.value] = [...sum].sort((a, b) => a[0] - b[0]);
  }

  // Конфиг экрана дерева навыков (FbUiBundle.menu.skilltree): текстуры — по имени из манифеста ассетов.
  const gameTextures = new Map<string, string>(src.textures().map((t) => [t.guid, t.name]));
  const texName = (ref: any): string | null => {
    const g = ref?.image;
    if (!g) return null;
    const name = gameTextures.get(g);
    if (!name) throw new Error(`Нет текстуры ${g} в манифесте ассетов`);
    return name;
  };
  // u32 в порядке ABGR (R — младший байт)
  const color = (c: any): UiColor => {
    const v = c.value >>> 0;
    return { r: v & 255, g: (v >>> 8) & 255, b: (v >>> 16) & 255, a: v >>> 24, intensity: c.intensity };
  };
  let sk: any;
  for (const j of src.all('FbUiBundle')) if (j.menu?.skilltree) sk = j.menu.skilltree;
  if (!sk) throw new Error('Нет menu.skilltree в FbUiBundle');
  const nodeCfg = (c: any): UiNodeConfig => ({
    width: c.nominalWidth,
    glowScale: c.glowScale,
    focusScale: c.focusScale,
    textures: { inreach: texName(c.inReach), outofreach: texName(c.outOfReach), activated: texName(c.activated), muted: texName(c.mutedForEA), glow: texName(c.glow) },
  });
  const linkPart = (c: any, p: 'core' | 'glow'): UiLinkPart => ({
    thickness: [c[`${p}Thickness`].x, c[`${p}Thickness`].y],
    texture: texName(c[`${p}Texture`]),
    tint: color(c[`${p}Tint`]),
    alphaScale: [c[`${p}AlphaScale`].x, c[`${p}AlphaScale`].y],
  });
  const linkCfg = (c: any): UiLinkConfig => ({ core: linkPart(c, 'core'), glow: linkPart(c, 'glow') });
  // Порядок показа атрибутов, как в игре: Телосложение, Дух, Стойкость, Сила, Ловкость, Интеллект.
  const ATTRIBUTE_ORDER = [
    '0b1ceec5-402d-43ff-9a12-43392d53cf26', '0e31beac-22c5-4572-a98a-e39dca2bd1f7', '6bd1a147-1ea7-441e-8c6e-6f8b68dbcbfe',
    '64810163-59a0-4b55-82b9-5bb6290b22d7', '4be83310-d59c-4f6d-89dd-1e61e033db86', '2609852d-a281-4176-804e-b2dc4b8eb8e8',
  ];
  const attributes = ATTRIBUTE_ORDER.map((guid) => {
    const n = nodes.find((x) => x.attribute === guid);
    if (!n) throw new Error(`Нет узла атрибута ${guid}`);
    return { guid, nameKey: n.nameKey };
  });
  const skilltreeUi: SkillTreeUi = {
    backgroundColor: color(sk.backgroundColor),
    bgLayers: sk.bgLayers.map((l: any) => ({ texture: texName(l.texture), size: l.sizeOnCanvas.x, parallax: l.parallaxDistance, tint: color(l.renderTint) })),
    ring: { texture: texName(sk.centerRing), radius: sk.centerRingRadius },
    iconScale: sk.nodes.skillIconScale,
    nodes: {
      root: nodeCfg(sk.nodes.root), attribute: nodeCfg(sk.nodes.simpleAttribute),
      passive: nodeCfg(sk.nodes.passiveSkill), active: nodeCfg(sk.nodes.activeSkill),
    },
    glowColors: Object.fromEntries(
      (['mage', 'warrior', 'ranger', 'neutral'] as const).map((a) => [a, { idle: color(sk.glowColors[a].idle), activated: color(sk.glowColors[a].activated) }]),
    ) as SkillTreeUi['glowColors'],
    links: { active: linkCfg(sk.linkConfigs.active), candidate: linkCfg(sk.linkConfigs.toCandidate), inactive: linkCfg(sk.linkConfigs.inactive) },
    classHints: sk.classHints.map((h: any) => ({
      labelKey: guidTextKey(h.label), isPrimary: h.isPrimary, color: color(h.color), degrees: h.directionDegrees, distance: h.distanceFromRing,
    })),
    attributes,
    baseAttribute: 5,
  };

  // Данные экрана «Характеристики».
  const stats = buildStats(src, nodes, ATTRIBUTE_ORDER);

  // Данные подсказки предмета (строки характеристик игры, перки, урон оружия).
  const { data: itemInfo, locaKeys: itemInfoLoca } = buildItemInfo(src, log);

  // Подписи экрана «Характеристики» (FbUiBundle.locatags.rpgTerms.attributes): имя строки -> ключ текста локализации.
  // Берём заголовки групп/вкладок и displayInfo.label каждого показателя.
  const statsUi: Record<string, number> = {};
  {
    const GUID = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/;
    let attrs: any;
    for (const j of src.all('FbUiBundle')) if (j.locatags?.rpgTerms?.attributes) attrs = j.locatags.rpgTerms.attributes;
    if (!attrs) throw new Error('Нет locatags.rpgTerms.attributes в FbUiBundle');
    for (const [k, v] of Object.entries<any>(attrs)) {
      const g = typeof v === 'string' ? v : v?.displayInfo?.label;
      if (typeof g === 'string' && GUID.test(g) && g !== NULL_GUID) statsUi[k] = guidTextKey(g);
    }
    // Подпись вкладки «Урон» (решение пользователя 29.11: вкладки «Основные / Урон / Защита»): строка игры «Урон»/«Damage».
    // В rpgTerms её нет; «Основные» — это groupPrimary, «Защита» — groupProtection.
    statsUi.tabDamage = 176006952;
  }

  // Локализация: только ключи, на которые ссылаются каталоги.
  const used = new Set<string>();
  for (const k of Object.values(statsUi)) used.add(String(k));
  for (const i of items) {
    if (i.nameKey !== undefined) used.add(String(i.nameKey));
    if (i.descKey !== undefined) used.add(String(i.descKey));
  }
  for (const k of itemInfoLoca) used.add(String(k));
  for (const h of skilltreeUi.classHints) used.add(String(h.labelKey));
  for (const n of nodes) {
    used.add(String(n.nameKey));
    used.add(String(n.descKey));
    if (n.perLevelKey !== undefined) used.add(String(n.perLevelKey));
  }
  const filterLoca = (lang: string) => {
    const l = src.loca(lang);
    const out: Record<string, string> = {};
    for (const k of used) if (k in l) out[k] = l[k]!;
    return out;
  };

  // Версия игры, под которую собраны данные: build — «Версия сборки» главного меню, steamBuild — buildid Steam,
  // verifiedBuild — версия, на которой сейвы проверены в игре.
  return {
    'game-version.json': { build: meta.build, steamBuild: meta.steamBuild, verifiedBuild: meta.verifiedBuild },
    'items.json': items,
    'item-rules.json': shape.rules,
    'skilltree.json': nodes,
    'knowledge.json': knowledge,
    'skilltree-ui.json': skilltreeUi,
    'item-skill-bonus.json': itemSkillBonus,
    'stats.json': stats,
    'stats-ui.json': statsUi,
    'item-info.json': itemInfo,
    'item-families.json': buildItemFamilies(src),
    'recipes.json': buildRecipes(src),
    'loca.ru.json': filterLoca('Ru_Ru'),
    'loca.en.json': filterLoca('En_Us'),
  };
}
