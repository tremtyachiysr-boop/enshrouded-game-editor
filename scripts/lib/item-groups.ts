// Группа и подраздел каждого предмета окна выбора (структура 29.11).
// Правила идут поверх «старого» семейства предмета (меню крафта/метки/слот/категория оружия из item-family-data.ts)
// и прежней группы; порядок групп и подразделов — явной таблицей SUB_TABLE (порядок строк = порядок показа).

/** food — тип пищи (ru-имя баффа слота Food: «Мясо», «Фрукт»…). */
export type ItemFacts = { dn: string; category: string; ammoType: string; fam: string; food?: string };
export type LabelRef = { ru: string; en: string; loca?: number };
/** key — внутреннее имя подраздела (то, что возвращает mapItem); ru/en/loca — показываемое имя (loca — строка игры, приоритетнее); parent — блок над подразделом. */
export type Sub = { group: string; key: string; ru?: string; en?: string; loca?: number; parent?: LabelRef };

const last = (f: string) => (f.includes(' > ') ? f.split(' > ')[1]! : f);

/** Прежнее имя подраздела → [группа, подраздел]; null — предмет не для окна (внешность, валюта…). legacy — прежняя группа окна. */
export function mapItem(r: ItemFacts & { legacy: string }): [string, string] | null {
  const { legacy: g, fam: f, dn } = r;
  const s = last(f);
  // Еда — по типу пищи игры (решение пользователя 29.11): и блюда, и съедобное сырое, всё, что даёт бафф типа.
  // В «Ингредиентах» остаётся то, что едят не само по себе: сырая рыба, сырые шашлыки, Масло, продукты с «Пищевым отравлением».
  if (r.food && (g === 'Consumables' || g === 'Materials')) return ['Supplies', r.food];
  switch (g) {
    case 'Weapons': return s === 'Одноручное оружие' ? ['Misc', 'Исследование'] : ['Weapons', s]; // факелы
    case 'Throwable': return /Snowball/i.test(dn) ? ['Misc', 'Веселье'] : ['Weapons', 'Метательные предметы'];
    case 'WeaponGem': return ['Weapons', 'Самоцветы'];
    case 'Equipment': return ['Equipment', s];
    case 'Ammunition':
      if (/Fireworks/i.test(dn)) return ['Misc', 'Веселье'];
      // «Снаряды» — два подраздела без деления внутри (решение пользователя 29.11): стрелы и заклинания
      return ['Ammunition', /Arrow/i.test(dn) || /стрел/i.test(s) ? 'Стрелы' : 'Заклинания'];
    case 'Potions': return ['Supplies', s === 'Припасы' ? 'Прочие зелья' : s];
    case 'Consumables':
      if (/Butter/i.test(dn)) return ['Supplies', 'Ингредиенты'];
      if (/Bandage/i.test(dn)) return ['Supplies', 'Бинты'];
      if (s === 'Припасы' || s === 'Полезные объекты') return ['Supplies', 'Полезные объекты'];
      if (/рыба$/.test(s)) return ['Supplies', 'Рыба'];
      return ['Supplies', s];
    case 'Materials':
      if (/Trophy/i.test(dn)) return ['Materials', 'Трофеи'];
      if (/^Key_/i.test(dn)) return ['Misc', 'Ключи и отмычки'];
      if (s === 'Дорожные блокировки') return ['Building', 'Дорожные блокировки'];
      if (s === 'Почва') return ['Farm', 'Почва и грядки'];
      if (/raw_dish/i.test(dn)) return ['Supplies', 'Ингредиенты'];
      if (/^Prop_Component/i.test(dn)) return ['Building', 'Инструменты и компоненты'];
      if (/^Build_TerrainMaterial/i.test(dn)) return ['Materials', 'Материал ландшафта'];
      if (s === 'Рыбные материалы') return ['Materials', s];
      return ['Materials', 'Ресурсы'];
    case 'AnimalFood': return ['Farm', s === 'Приманки' ? 'Приманки' : 'Корм'];
    case 'Bait': return ['Misc', 'Наживка'];
    case 'FishingRod': return ['Misc', 'Удочки'];
    // Грабли и лейка — общий подраздел «Садовые инструменты» (решение пользователя 27.12.2026)
    case 'Tools': return ['Tools', s === 'Грабли' ? 'Садовые инструменты' : s];
    case 'Instrument': return ['Misc', 'Музыкальные инструменты'];
    case 'Collectibles': {
      const m: [RegExp, string][] = [[/fossils/i, 'Окаменелости'], [/Meteorites/i, 'Метеориты'], [/skeletons/i, 'Реликвии умертвий'], [/mosaics/i, 'Мозаика Пламени'],
        [/DrakRelief/i, 'Барельефы дракков'], [/Worldmap/i, 'Миниатюры'], [/Planetarium/i, 'Планетарий'], [/bard_song/i, 'Песни'], [/mapPiece|TreasureMap/i, 'Карты']];
      return ['Collections', m.find(([re]) => re.test(dn))?.[1] ?? 'Фрагменты'];
    }
    case 'Misc':
      // строительные инструменты — в «Инструментах» (решение пользователя 27.12.2026: искал их там)
      if (/Hammer|Tool_Building_/i.test(dn)) return ['Tools', 'Строительные инструменты'];
      if (/^Key_|Lockpick/i.test(dn)) return ['Misc', 'Ключи и отмычки'];
      if (/Glider/i.test(dn)) return ['Equipment', 'Планеры'];
      if (/Grappling/i.test(dn)) return ['Equipment', 'Крюк'];
      if (/FishingBait/i.test(dn)) return ['Misc', 'Наживка'];
      return ['Misc', 'Исследование'];
    case 'BuildTools': return mapBuild(f, s, dn);
  }
  return null;
}

const FURNITURE = new Set(['Кровати', 'Столы', 'Стулья', 'Скамьи', 'Буфеты', 'Полки', 'Ванная комната', 'Ковры', 'Подушки', 'Освещение', 'Очаги']);
const STRUCTURE = new Set(['Двери', 'Потайные двери', 'Ложные потайные двери', 'Окна', 'Ограды', 'Перегородки', 'Колонны и арки', 'Строительные леса',
  'Хранение', 'Водные инструменты', 'Место производства', 'Кровельные блоки']);

function mapBuild(f: string, s: string, dn: string): [string, string] {
  if (/^Collection_paintings/i.test(dn)) return ['Collections', 'Картины'];
  if (/^Prop_DLC_/i.test(dn)) return ['Furnishing', 'Разное'];
  // Зимний набор «Зимний очаг» (WinterSeason01): у всех одни метки «Мебель для уюта; Ковры», рецептов в меню нет — раскладка по назначению (01.12)
  if (/^Props?_Decoration_WinterSeason01_/i.test(dn)) {
    if (/_Carpet_/i.test(dn)) return ['Furnishing', 'Ковры'];
    if (/_Table/i.test(dn)) return ['Furnishing', 'Столы'];
    if (/_Chair_/i.test(dn)) return ['Furnishing', 'Стулья'];
    if (/_Sofa/i.test(dn)) return ['Furnishing', 'Скамьи'];
    if (/_Illumination_/i.test(dn)) return ['Furnishing', 'Освещение'];
    if (/_Platter_|_Deco_(Bowl_|Chalice|TeaCup|TeaPot|ServingPlatter|Foodcloche)/i.test(dn)) return ['Furnishing', 'Столовая посуда'];
    if (/_Deco_Vase/i.test(dn)) return ['Furnishing', 'Всячина'];
    return ['Furnishing', 'Празднества'];
  }
  if (/^Animal_Pet_(Feeder|Housing)/i.test(dn)) return ['Farm', 'Животноводство'];
  if (s === 'Указатели-надписи') return ['Furnishing', 'Знаки'];
  if (/Fireworks/i.test(dn)) return ['Misc', 'Веселье'];
  if (/WateringCan/i.test(dn)) return ['Tools', 'Садовые инструменты'];
  if (/GoldSieve/i.test(dn)) return ['Misc', 'Исследование'];
  if (/Farmbed|Seedbed/i.test(dn)) return ['Farm', 'Почва и грядки'];
  if (/^Tool_/i.test(dn)) return ['Tools', 'Строительные инструменты'];
  if (/Overgrowth/i.test(dn)) return ['Building', 'Материал для зарослей'];
  if (/^Prop_Logic_/i.test(dn)) return ['Building', 'Система искры'];
  if (/^Craftingstation_|GemForge|FlameAltar/i.test(dn)) return ['Building', 'Мастерские'];
  if (!/^Base_/i.test(dn) && /JumpPad|GrappleHook_Anchor|Ladder|Stair/i.test(dn)) return ['Building', 'Лестницы и подъём'];
  if (/Boardwalk|_Support_/i.test(dn)) return ['Building', 'Настилы'];
  if (/Lizard_(Gate|Wall)/i.test(dn)) return ['Building', 'Перегородки'];
  if (/WaterDrain/i.test(dn)) return ['Building', 'Водные инструменты'];
  if (/^Prop_Sign/i.test(dn)) return ['Furnishing', 'Знаки'];
  if (/wigHead/i.test(dn)) return ['Furnishing', 'Цирюльня'];
  if (/ExplosiveBarrel|Bucket_Wood|Umbrella/i.test(dn)) return ['Furnishing', 'Разное'];
  if (f.startsWith('Блоки')) return ['Building', 'Блоки: ' + s];
  if (f.startsWith('Проростки')) return ['Farm', 'Проростки: ' + s];
  if (f.startsWith('Животноводство')) return ['Farm', s];
  if (s === 'Базовый комфорт') {
    const m: [RegExp, string][] = [[/_Bed/i, 'Кровати'], [/_Table/i, 'Столы'], [/Chair/i, 'Стулья'], [/Bench/i, 'Скамьи'], [/Hearth/i, 'Очаги']];
    const hit = m.find(([re]) => re.test(dn));
    return hit ? ['Furnishing', hit[1]] : ['Furnishing', 'Базовый комфорт'];
  }
  if (s === 'Инструменты и компоненты') return ['Building', s];
  if (STRUCTURE.has(s)) return ['Building', s];
  if (FURNITURE.has(s)) return ['Furnishing', s];
  if (/горшки/i.test(s)) return ['Furnishing', 'Горшки для растений'];
  if (s === 'Коллекции') return ['Furnishing', 'Витрины'];
  if (s === 'Декор') return ['Furnishing', 'Разное'];
  if (s === 'Настенные украшения') return ['Furnishing', /Boss_Trophy/i.test(dn) ? 'Настенные трофеи' : 'Настенные украшения'];
  return ['Furnishing', s];
}

// ── блоки-родители (строки игры; ru/en — запасные)
const MELEE: LabelRef = { ru: 'Оружие ближнего боя', en: 'Melee Weapon', loca: 809121498 };
const RANGED: LabelRef = { ru: 'Оружие дальнего боя', en: 'Ranged Weapon', loca: 127559959 };
const MAGIC: LabelRef = { ru: 'Магическое оружие', en: 'Magical Weapons', loca: 2484144829 };
const ARMOR: LabelRef = { ru: 'Броня', en: 'Armor', loca: 96654351 };
const ARROWS: LabelRef = { ru: 'Стрелы', en: 'Arrows', loca: 194695046 };
const SPELLS: LabelRef = { ru: 'Заклинания', en: 'Spells', loca: 1495678280 };
const FOOD: LabelRef = { ru: 'Еда', en: 'Food', loca: 176785944 };
const POTIONS: LabelRef = { ru: 'Зелья', en: 'Potions' };
const BLOCKS: LabelRef = { ru: 'Блоки', en: 'Blocks', loca: 2387877794 };
const COMFORT: LabelRef = { ru: 'Мебель для уюта', en: 'Comfort Furniture', loca: 42238902 };
const DECOR: LabelRef = { ru: 'Декор', en: 'Decorative', loca: 175730818 };
const SEEDLINGS: LabelRef = { ru: 'Проростки', en: 'Seedlings', loca: 2701007043 };
const HUSBANDRY: LabelRef = { ru: 'Животноводство', en: 'Animal Husbandry', loca: 3731270865 };
const FISHING: LabelRef = { ru: 'Рыбалка', en: 'Fishing', loca: 590133869 };

const t = (group: string, rows: [string, Partial<Sub>?][], parent?: LabelRef): Sub[] =>
  rows.map(([key, o]) => ({ group, key, ...(parent ? { parent } : {}), ...o }));

/** Порядок строк = порядок показа внутри группы (порядок групп — GROUP_ORDER). */
export const SUB_TABLE: Sub[] = [
  // Оружие
  ...t('Weapons', [['Одноручный меч'], ['Одноручный топор'], ['Одноручная дубина'], ['Двуручный меч'], ['Двуручный топор'], ['Двуручный молот'], ['Двуручная дубина'], ['Кинжалы']], MELEE),
  ...t('Weapons', [['Лук']], RANGED),
  ...t('Weapons', [['Жезл'], ['Посох']], MAGIC),
  ...t('Weapons', [['Метательные предметы', { loca: 1275500579 }], ['Самоцветы', { loca: 3678934821 }]]),
  // Снаряжение
  ...t('Equipment', [['Голова'], ['Верхняя часть тела'], ['Руки'], ['Нижняя часть тела'], ['Ступни']], ARMOR),
  ...t('Equipment', [['Кольцо'], ['Щиты'], ['Обереги'], ['Заплечный мешок'], ['Планеры'], ['Крюк']]),
  // Снаряды
  ...t('Ammunition', [['Стрелы', { ...ARROWS }], ['Заклинания', { ...SPELLS }]]),
  // Припасы
  // Еда — типы пищи (имена баффов игры); порядок — как эффекты в меню готовки (здоровье, выносливость, урон, мана, особые)
  ...t('Supplies', [['Мясо', { loca: 210364347, en: 'Meat' }], ['Фрукт', { loca: 1974974969, en: 'Fruit' }], ['Жидкость', { loca: 2356502831, en: 'Liquid' }],
    ['Сладость', { loca: 2137712534, en: 'Sweet' }], ['Зерновой продукт', { loca: 2611803759, en: 'Grain Product' }], ['Гриб', { loca: 1620778313, en: 'Mushroom' }],
    ['Овощ', { loca: 3433111205, en: 'Vegetable' }], ['Трава', { loca: 1823735378, en: 'Herb' }], ['Яйцо', { loca: 2568815983, en: 'Egg' }],
    ['Ночное растение', { loca: 1505733516, en: 'Night Plant' }], ['Рыба', { loca: 1560363786, en: 'Fish' }], ['Прилив сил', { loca: 2168656722, en: 'Invigorated' }]], FOOD),
  ...t('Supplies', [['Целебные зелья'], ['Улучшенные зелья здоровья'], ['Зелья маны'], ['Улучшенные зелья маны'], ['Противоядия'], ['Средство для выживания в Пелене'],
    ['Прочие зелья', { en: 'Other Potions' }]], POTIONS),
  ...t('Supplies', [['Бинты', { loca: 3071200117 }], ['Свитки'], ['Полезные объекты', { loca: 3789773617 }], ['Ингредиенты']]),
  // Инструмент
  // «Строительные инструменты» — строка игры (Construction Tools): переведена на все языки игры
  ...t('Tools', [['Топоры лесорубов'], ['Кирки'], ['Садовые инструменты', { en: 'Garden Tools' }], ['Строительные инструменты', { loca: 769381700 }]]),
  // Материалы
  ...t('Materials', [['Ресурсы'], ['Рыбные материалы', { loca: 2917124340 }], ['Трофеи', { en: 'Trophies' }], ['Материал ландшафта', { loca: 1371087116 }]]),
  // Строительство
  ...t('Building', [['Материал для зарослей', { loca: 1218685684 }]]),
  ...t('Building', [['Блоки: Камень', { ru: 'Камень', en: 'Stone' }], ['Блоки: Дерево', { ru: 'Дерево', en: 'Wood' }], ['Блоки: Свет', { ru: 'Свет', en: 'Luminescent' }],
    ['Блоки: Другое', { ru: 'Другое', en: 'Other' }], ['Блоки: Особ.', { ru: 'Особые', en: 'Special' }], ['Кровельные блоки'], ['Дорожные блокировки', { loca: 487624723 }]], BLOCKS),
  ...t('Building', [['Двери'], ['Потайные двери'], ['Ложные потайные двери'], ['Окна'], ['Лестницы и подъём', { loca: 2441210796 }], ['Настилы', { en: 'Boardwalks' }],
    ['Ограды'], ['Перегородки'], ['Колонны и арки'], ['Строительные леса'], ['Мастерские', { loca: 183111499 }], ['Место производства', { loca: 1362301338 }],
    ['Инструменты и компоненты', { loca: 1041384293 }], ['Хранение', { loca: 2348197509 }], ['Водные инструменты', { loca: 3625790570 }], ['Система искры', { loca: 4265178298 }]]),
  // Мебель и декор: сначала мебель, затем декор
  ...t('Furnishing', [['Кровати'], ['Столы'], ['Стулья'], ['Скамьи'], ['Буфеты'], ['Полки'], ['Ванная комната'], ['Ковры'], ['Подушки'], ['Освещение'], ['Очаги'],
    ['Базовый комфорт']], COMFORT),
  ...t('Furnishing', [['Настенные трофеи', { en: 'Wall Trophies' }], ['Настенные украшения', { loca: 3177858669 }], ['Знамена'], ['Знаки', { loca: 1642311137 }],
    ['Горшки для растений', { loca: 684136996 }], ['Садовые гномы'], ['Столовая посуда'], ['Всячина', { loca: 2144967521 }], ['Книги'], ['Цирюльня'],
    ['Витрины', { en: 'Display Cases' }], ['Крепления для оружия'], ['Манекен'], ['Статуи'], ['Кладбище'], ['Украшения Древних'], ['Празднества'], ['День умертвий'],
    ['Разное', { loca: 2646196771 }]], DECOR),
  // Ферма
  ...t('Farm', [['Проростки: Фрукты', { ru: 'Фрукты', en: 'Fruits' }], ['Проростки: Овощи', { ru: 'Овощи', en: 'Vegetables' }], ['Проростки: Грибы', { ru: 'Грибы', en: 'Fungi' }],
    ['Проростки: Злаки', { ru: 'Злаки', en: 'Grains' }], ['Проростки: Травы', { ru: 'Травы', en: 'Herbs' }], ['Проростки: Чай', { ru: 'Чай', en: 'Tea' }],
    ['Проростки: Дикие растения', { ru: 'Дикие растения', en: 'Wild Plants' }], ['Проростки: Сладости', { ru: 'Сладости', en: 'Sweets' }],
    ['Проростки: Деревья', { ru: 'Деревья', en: 'Trees' }]], SEEDLINGS),
  ...t('Farm', [['Почва и грядки', { en: 'Soil & Beds' }], ['Животноводство', { loca: 3731270865 }]]),
  ...t('Farm', [['Питомцы'], ['Корм', { en: 'Feed' }], ['Приманки', { loca: 496436189 }]], HUSBANDRY),
  // Коллекции
  ...t('Collections', [['Окаменелости', { loca: 3016811362 }], ['Метеориты', { loca: 2000295501 }], ['Реликвии умертвий', { en: 'Hollow Relics' }], ['Мозаика Пламени', { en: 'Flame Mosaics' }],
    ['Барельефы дракков', { en: 'Drak Reliefs' }], ['Миниатюры', { en: 'Miniatures' }], ['Планетарий', { en: 'Planetarium' }], ['Фрагменты', { en: 'Fragments' }],
    ['Картины', { loca: 3712463701 }], ['Песни', { loca: 2096943965 }], ['Карты', { loca: 510283203 }]]),
  // Разное
  ...t('Misc', [['Удочки', { en: 'Fishing Rods' }], ['Наживка', { en: 'Bait' }]], FISHING),
  ...t('Misc', [['Музыкальные инструменты', { en: 'Instruments' }], ['Ключи и отмычки', { en: 'Keys & Lockpicks' }], ['Исследование', { loca: 800655078 }], ['Веселье', { loca: 3143526923 }]]),
];

/** Показываемое имя подраздела: строка игры (loca) → ru/en из таблицы → старое имя из меню/меток (oldEn: ru → en). */
export function subLabel(sub: Sub, label: (id: number) => { ru: string; en: string } | null, oldEn: Map<string, string>): { ru: string; en: string } {
  const g = sub.loca ? label(sub.loca) : null;
  if (g) return g;
  const ru = sub.ru ?? sub.key;
  const en = sub.en ?? oldEn.get(ru);
  if (!en) throw new Error(`нет английского названия для «${ru}» (${sub.group})`);
  return { ru, en };
}
