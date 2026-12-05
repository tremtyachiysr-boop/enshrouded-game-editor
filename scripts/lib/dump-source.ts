/** Источник выгрузки игры: папка `ens dump` (Node) или данные от программы (окно). Порядок ресурсов — по имени файла `<guid>_<хеш>_<часть>.json`. */
export interface DumpSource {
  /** Все ресурсы типа (короткое имя типа = имя папки выгрузки), по порядку имён файлов. */
  all(type: string): Iterable<any>;
  /** Текст JSON первого (по порядку имён) ресурса типа, чьё имя файла начинается с guid; нет — undefined. Для больших типов (TemplateResource), которые целиком не читаем. */
  text(type: string, guid: string): string | undefined;
  /** Строки языка игры: 'Ru_Ru' | 'En_Us' (содержимое `<Язык>.json` из `ens assets loca`). */
  loca(lang: string): Record<string, string>;
  /** Имена текстур интерфейса: поле `textures` из manifest.json `ens assets ui`. */
  textures(): { guid: string; name: string }[];
}

/** Источник в памяти (для окна программы): типы целиком, тексты отдельных ресурсов по `${type}/${guid}`. */
export function memorySource(d: {
  types: Record<string, any[]>;
  texts: Record<string, string>;
  loca: Record<string, Record<string, string>>;
  textures: { guid: string; name: string }[];
}): DumpSource {
  return {
    all(type) {
      const list = d.types[type];
      if (!list) throw new Error(`В данных игры нет типа ресурсов «${type}»`);
      return list;
    },
    text: (type, guid) => d.texts[`${type}/${guid}`],
    loca(lang) {
      const l = d.loca[lang];
      if (!l) throw new Error(`В данных игры нет строк языка «${lang}»`);
      return l;
    },
    textures: () => d.textures,
  };
}
