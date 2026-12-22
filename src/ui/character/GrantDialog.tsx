import { pairText } from '../../core/data/game-text';
// Сводка «Добавить N очков»: что включится и какие достижения Steam будут выданы. Предупреждение показано всегда.
import type { Catalog } from '../../core/data/catalog';
import type { GrantPlan } from '../../core/rules/skill-points';
import { t, type Lang } from '../../i18n';
import { ConfirmDialog } from '../kit';

const ROMAN = ['', 'I', 'II', 'III', 'IV', 'V', 'VI', 'VII'];

export const regionName = (cat: Catalog, id: number, lang: Lang): string => {
  const r = cat.knowledge.regions.find((x) => x.id === id);
  return `${ROMAN[id] ?? id} ${r ? pairText({ ru: r.nameRu, en: r.nameEn }, lang) : ''}`.trim();
};

/** Подпись достижения Steam (регион или «первый Колодец»). */
export function achievementLabel(a: string, cat: Catalog, lang: Lang): string {
  const r = cat.knowledge.regions.find((x) => x.achievementId === a);
  return r ? t('points.dialog.achRegion', lang, { name: regionName(cat, r.id, lang) }) : t('points.dialog.achFirstWell', lang);
}

export function GrantDialog({ open, plan, wanted, cat, lang, onConfirm, onCancel }: {
  open: boolean; plan: GrantPlan; wanted: number; cat: Catalog; lang: Lang; onConfirm: () => void; onCancel: () => void;
}) {
  const flagById = new Map(cat.knowledge.skillPointFlags.map((f) => [f.id, f]));
  const regions = [...new Set(plan.ids.map((id) => flagById.get(id)?.region).filter((r): r is number => r != null))].sort((a, b) => a - b);
  const items = [t('points.dialog.added', lang, { n: plan.added })];
  if (plan.added < wanted) items.push(t('points.dialog.partial', lang, { want: wanted }));
  items.push(t('points.dialog.flags', lang, { n: plan.ids.length }));
  if (regions.length) items.push(t('points.dialog.regions', lang, { list: regions.map((r) => regionName(cat, r, lang)).join(', ') }));
  if (plan.achievements.length) {
    items.push(t('points.dialog.achievements', lang));
    for (const a of plan.achievements) items.push(achievementLabel(a, cat, lang));
  }
  items.push(t('points.warning', lang));
  return (
    <ConfirmDialog
      open={open}
      title={t('points.dialog.title', lang)}
      items={items}
      confirmLabel={t('points.dialog.confirm', lang)}
      cancelLabel={t('points.dialog.cancel', lang)}
      danger={plan.achievements.length > 0}
      lang={lang}
      onConfirm={onConfirm}
      onCancel={onCancel}
    />
  );
}
