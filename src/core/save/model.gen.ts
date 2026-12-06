// Создано из модели ens-save (crates/ens-save/src/model.rs); руками не править.
// Обновить: cargo test -p ens-save --features ts --test ts_export (с ENS_TS_WRITE=1).

export type SaveFile = { 
/**
 * Заголовок файла, 48 байт. Менять можно только счётчик (28..32) и время (32..36);
 * размер файла, смещение таблицы и число блоков при сборке вычисляются заново.
 */
header: string, blocks: Array<Block>, };

export type Block = { name: string, 
/**
 * Заголовок блока (первые 14 байт `raw`). Только для чтения.
 */
head: string, 
/**
 * Блок целиком, как лежит в файле (заголовок и тело, возможно сжатое). Только для чтения.
 */
raw: string, body: Body, };

export type Body = { "kind": "opaque", } | { "kind": "character" } & Character | { "kind": "knowledge" } & Knowledge | { "kind": "characterData" } & CharacterData | { "kind": "voiceover" } & Voiceover;

export type Character = { 
/**
 * Байт 0: 0 или 1, смысл не установлен.
 */
variant: number, appearance: Appearance, 
/**
 * Байт 37 (в известных файлах 1).
 */
marker: number, 
/**
 * Пять чисел f32 внешности, 20 байт как есть.
 */
sliders: string, level: number, xp: number, skills: Array<SkillNode>, effects: Array<Effect>, 
/**
 * Маска экипировки: младшие 16 бит — ячейки куклы, по взведённому биту на запись
 * экипировки (k-я запись — в ячейке k-го взведённого бита); старшие — оружие в руках.
 */
equipMask: number, equipment: Array<Item>, 
/**
 * Каталог контейнеров; `None` — каталога нет (новый персонаж).
 */
directory: Directory | null, 
/**
 * Контейнер A (основной инвентарь).
 */
main: Array<Item>, 
/**
 * Контейнер B.
 */
extra: Array<Item>, 
/**
 * Хвост блока: при наличии каталога 22 байта (версия 5) или 30 байт (версия 6),
 * иначе нули до конца блока.
 */
tail: string, 
/**
 * Часть блока после списка навыков, которую нельзя менять: разобрать её не удалось или
 * разбор держится на подобранной длине. `None` — блок разобран полностью.
 */
frozen: Frozen | null, };

export type Appearance = { voicePackId: number, presetId: number, hair: number, beard: number, hairColorPresetId: number, beardColorPresetId: number, skinColorPresetId: number, eyeBrowColorPresetId: number, eyeColorPresetId: number, };

export type SkillNode = { id: number, rank: number, };

export type Effect = { id: number, 
/**
 * Два 64-битных значения, 16 байт как есть.
 */
span: string, 
/**
 * Вид записи — маска полей; задаёт длину `rest`: 0x0C — 5, 0x0D — 6, 0x0E — 9, 0x10 — 8 байт.
 */
kind: number, rest: string, };

export type Frozen = { rest: string, 
/**
 * Почему остаток не разобран (для журнала, не для интерфейса).
 */
why: string, };

export type Directory = { "kind": "short" } | { "kind": "long", t: number, x: number, tag: number, } | { "kind": "wide", refs: Array<number>, tag: number, };

export type Item = { "kind": "known" } & KnownItem | { "kind": "unknown", raw: string, };

export type KnownItem = { slot: number, id: number, count: number, 
/**
 * Признак 0x01.
 */
level: number | null, 
/**
 * Признак 0x02.
 */
durability: Durability | null, 
/**
 * Признак 0x04: два числа, смысл не установлен.
 */
pair: [number, number] | null, 
/**
 * Признак 0x08: краска, id предмета палитры (`ColorPalette_*`).
 */
color: number | null, 
/**
 * Признак 0x10.
 */
upgrades: Upgrades | null, 
/**
 * Признак 0x20.
 */
gem: Gem | null, 
/**
 * Байты записи после известных полей. Сейчас всегда пусто.
 */
rest: string, };

export type Durability = { current: number, max: number, };

export type Upgrades = { slots: number, used: number, };

export type Gem = { id: number, level: number, };

export type Knowledge = { version: number, entries: Array<KnowledgeEntry>, };

export type KnowledgeEntry = { key: number, value: number, };

export type CharacterData = { 
/**
 * Байт 0: 0 или 1, смысл не установлен.
 */
variant: number, k1: number, name: string, 
/**
 * GUID персонажа, 16 байт; равен идентификатору слота в заголовке файла.
 */
guid: string, 
/**
 * 24 байта после GUID (в известных файлах нули).
 */
reserved: string, 
/**
 * Время записи, unix-секунды.
 */
time: number, flagA: number, flagB: number, 
/**
 * Секция бита 0 маски целиком (33 байта, байт длины, строка), как есть.
 */
place: string | null, 
/**
 * Списки id для битов 1, 2, 3 маски.
 */
list1: Array<number> | null, list2: Array<number> | null, list3: Array<number> | null, 
/**
 * Завершающее число.
 */
last: number, 
/**
 * Байты после завершающего числа: в версии 3 их нет, в версии 4 — один байт
 * (в известных файлах 0). Менять нельзя.
 */
extra: string, };

export type Voiceover = { records: Array<VoiceRecord>, };

export type VoiceRecord = { id: number, value: number, 
/**
 * 16 байт, смысл не установлен.
 */
rest: string, };

export type SaveModel = SaveFile;
