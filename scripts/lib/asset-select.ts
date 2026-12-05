// Выбор текстур игры для интерфейса (без побочных эффектов — тестируется отдельно).
export type Texture = { file: string; guid: string; name: string };

/** Имена UI-текстур, которые попадают в приложение. */
export const UI_NAMES = [
  'fancy_box_frame_full', 'fancy_box_frame_simple', 'fancy_box_frame_minimal', 'fancy_box_background_pattern',
  'basic_widget_background', 'basic_widget_header',
  'fancy_button_standalone_base', 'fancy_button_standalone_ornament', 'fancy_button_standalone_backglow',
  'fancy_button_standalone_destructive', 'fancy_button_toggle_on', 'fancy_button_toggle_off',
  'fancy_button_toggle_backglow', 'fancy_scrollbar', 'fancy_slider_knob',
  ...['attribute', 'passiveskill', 'activeskill'].flatMap((t) =>
    ['activated', 'inreach', 'outofreach', 'muted'].map((s) => `skillnode_${t}_${s}`)),
  'skillnode_starting', 'skillnode_glow', 'skillnode_activeskill_glow', 'skillnode_connection', 'skillnode_connection_glow', 'skillnode_connection_inactive',
  'skilltree_bg_layer_01', 'skilltree_starter_ring', 'skilltree_cursor_highlight', 'mainmenu_logo',
  // Task 8: инвентарь
  ...['head', 'upperbody', 'arms', 'legs', 'feet', 'ring', 'shield', 'hookshot', 'glider', 'backpack', 'vanity'].map((n) => `equipmentslot_${n}`),
  'itemslot_backpack', 'itemslot_backpack_outline', 'itemslot_backpack_subtle', 'actionbar_page_active', 'actionbar_page_inactive', 'basic_widget_rarity_stripe',
  // Редизайн: значок уровня, разделители, свечение вкладки и заголовков, орнамент прогресса, полоса бюджета
  'character_level_badge_background', 'separator_line_horizontal', 'headline_background', 'tab_highlight',
  'levelup_ornament', 'loadingBarFancy_Background', 'loadingBarFancy_Bar_bright', 'basic_widget_background_faded',
];

/** Ключ в manifest.fonts -> файл в выгрузке шрифтов. */
export const FONTS: Record<string, string> = {
  'NotoSerif-Regular': '10.ttf',
  'NotoSerif-Bold': '26.ttf',
  'NotoSerif-Italic': '15.ttf',
  'NotoSerif-BoldItalic': '27.ttf',
  'Harmonique-Regular': '0.otf',
  'Harmonique-Bold': '24.otf',
};

/** Текстура по имени; ошибка, если имени нет или оно у нескольких разных GUID. */
export function pickByName(textures: Texture[], name: string): Texture {
  const hits = textures.filter((t) => t.name === name);
  if (hits.length === 0) throw new Error(`Нет текстуры ${name} в выгрузке`);
  if (new Set(hits.map((t) => t.guid)).size > 1) {
    throw new Error(`Имя ${name} неоднозначно: ${hits.map((t) => t.guid).join(', ')}`);
  }
  return hits[0]!;
}

/** Имя файла иконки навыка: имя + начало GUID, чтобы одноимённые текстуры не слипались. */
export function skillFileName(t: Texture): string {
  return `skills/${t.name}_${t.guid.slice(0, 8)}.webp`;
}
