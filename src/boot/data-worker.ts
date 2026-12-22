// Фоновый поток окна (сборка «ресурсы из игры»): читает ресурсы открытой игры у Rust-части
// (протокол gamedata) и считает данные редактора теми же функциями, что `ens patch` (scripts/lib/editor-data.ts).
import { memorySource } from '../../scripts/lib/dump-source';
import { buildEditorData, REQUIRED_TEXTS, REQUIRED_TYPES, VERIFIED_BUILD } from '../../scripts/lib/editor-data';
import { gameFontJobs, itemIconJobs, uiSkillJobs } from '../../scripts/lib/asset-jobs';
import type { ItemDef, SkillNodeDef } from '../core/data/types';
import { buildMapData } from '../../scripts/lib/map-data';
import { buildFastTravel } from '../../scripts/lib/fast-travel-data';
import type { ImageSink } from '../../scripts/lib/map-source';
import { protocolMapSource } from './map-protocol-source';
import { checkData, type WorkerIn, type WorkerOut } from './protocol';
import { buildLangFile, EXTRA_LANGS, pairTexts } from '../../scripts/lib/lang-data';

const post = (m: WorkerOut) => (self as unknown as Worker).postMessage(m);

async function get(base: string, path: string): Promise<string> {
  const r = await fetch(`${base}/${path}`);
  if (!r.ok) throw new Error(`${path}: ${r.status} ${await r.text()}`);
  return r.text();
}

self.onmessage = async (e: MessageEvent<WorkerIn>) => {
  const { base, build, steamBuild } = e.data;
  try {
    // Карта считается дольше всех данных вместе (около полутора минут) — у неё втрое больше делений полосы.
    const MAP = 3 * (REQUIRED_TYPES.length + 3);
    const total = REQUIRED_TYPES.length + 3 + MAP;
    let done = 0;
    const types: Record<string, any[]> = {};
    for (const t of REQUIRED_TYPES) {
      types[t] = JSON.parse(await get(base, `dump/${t}`));
      post({ kind: 'progress', done: ++done, total });
    }
    const texts: Record<string, string> = {};
    for (const { type, guids } of REQUIRED_TEXTS) {
      for (const g of guids) texts[`${type}/${g}`] = await get(base, `text/${type}/${g}`);
    }
    const loca = { Ru_Ru: JSON.parse(await get(base, 'loca/Ru_Ru')), En_Us: JSON.parse(await get(base, 'loca/En_Us')) };
    const textures = JSON.parse(await get(base, 'textures')).textures;
    post({ kind: 'progress', done: ++done, total });
    const data = buildEditorData(memorySource({ types, texts, loca, textures }), { build, steamBuild, verifiedBuild: VERIFIED_BUILD }, () => {});
    // Картинки: список заданий (рисует Rust-часть прямо из игры) и их раскладка для интерфейса.
    const ui = uiSkillJobs(textures, data['skilltree.json'] as SkillNodeDef[]);
    const icons = itemIconJobs(textures, data['items.json'] as ItemDef[]);
    post({ kind: 'progress', done: ++done, total });
    // Карта: те же сборщики, что scripts/build-map.ts и build-fast-travel.ts; картинки — в главный поток.
    const sink: ImageSink = (rel, px, quality, alphaQuality) => {
      // Копия: сборщик может пользоваться своим буфером дальше; копию передаём без второго копирования.
      const data = px.data.slice();
      (self as unknown as Worker).postMessage(
        { kind: 'image', rel, data, width: px.width, height: px.height, channels: px.channels, quality, alphaQuality } satisfies WorkerOut,
        [data.buffer],
      );
    };
    // Каждый шаг сборщика — знак жизни для сторожа главного потока и полоса хода (шагов заранее не знаем:
    // доля растёт к следующему делению, не доходя до него).
    let steps = 0;
    const alive = () => post({ kind: 'progress', done: done + (MAP * ++steps) / (steps + 150), total });
    const src = protocolMapSource(base, alive);
    const mapIn = { ...(data['knowledge.json'] as object), items: data['items.json'] } as Parameters<typeof buildMapData>[1];
    const map = await buildMapData(src, mapIn, sink, alive);
    const fastTravel = await buildFastTravel(src, map, steamBuild, alive);
    done += MAP;
    post({ kind: 'progress', done, total });
    const all: Record<string, unknown> = {
      ...data,
      'assets.json': { ui: ui.ui, skills: ui.skills, items: icons.index },
      'map.json': map,
      'fast-travel.json': fastTravel,
    };
    // Названия на остальных языках игры: по языку за раз, чтобы не держать все локализации в памяти.
    const pairs = pairTexts(all), keys = Object.keys(data['loca.en.json'] as object);
    for (const l of EXTRA_LANGS) all[l.file] = buildLangFile(loca.En_Us, JSON.parse(await get(base, `loca/${l.game}`)), keys, pairs);
    checkData(all);
    const files: Record<string, string> = {};
    for (const [name, value] of Object.entries(all)) files[name] = JSON.stringify(value);
    post({ kind: 'progress', done: ++done, total });
    post({ kind: 'done', files, images: [...ui.jobs, ...icons.jobs], fonts: gameFontJobs() });
  } catch (err) {
    post({ kind: 'error', message: err instanceof Error ? err.message : String(err) });
  }
};
