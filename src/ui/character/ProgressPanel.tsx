// Прогресс: медальон уровня (он же поле «Уровень» с −/+), опыт, плитки «Доступно» (со значком очка навыка) и «Потрачено»,
// компактные «Снять лишние навыки» и «Сбросить все навыки», сводка атрибутов.
import { useMemo, useState, type CSSProperties, type Dispatch } from 'react';
import type { Catalog } from '../../core/data/catalog';
import { MAX_PLAYER_LEVEL } from '../../core/save/document';
import { xpNeed } from '../../core/rules/character-stats';
import { t, type Lang } from '../../i18n';
import { Button, ConfirmDialog, Marquee, Panel, SectionTitle } from '../kit';
import { attributeTotals } from '../tree/tree-ui';
import { budget, treeBaseLevel, type Action, type EditorState } from '../state/document-store';
import { itemIcon } from './item-view';
import { LevelMedal } from './LevelMedal';
import './character.css';

// Значок очка навыка — иконка предмета игры Token_SkillPoint (текстура Token_SkillPoint_icon).
// В конфиге FbUiBundle menu.skilltree отдельной текстуры для счётчика очков нет.
const skillPointIcon = () => itemIcon(4071457557); // лениво: в публичной сборке картинки появляются после AssetsGate

export function ProgressPanel({ state, dispatch, cat, lang }: {
  state: EditorState; dispatch: Dispatch<Action>; cat: Catalog; lang: Lang;
}) {
  const [confirmRefund, setConfirmRefund] = useState(false);
  const attrs = useMemo(() => attributeTotals(state, cat), [state.doc?.character.skills, cat]); // eslint-disable-line react-hooks/exhaustive-deps
  if (!state.doc) return null;
  const b = budget(state, cat);
  const over = Math.max(0, -b.free);
  const level = state.doc.character.level;
  const xp = state.doc.character.xp;
  const need = xpNeed(level, cat);
  const xpFill = need ? Math.min(1, xp / need) : 0;
  // Полоса: доля потраченного от заработанного; при перерасходе — полная и красная
  // «Заработано» не показываем: сначала свободные очки, затем потраченные
  const tiles = [
    { key: 'free', label: t('progress.free', lang), value: b.free },
    { key: 'spent', label: t('progress.spent', lang), value: b.spent },
  ] as const;
  return (
    <Panel>
      <div className={`char-progress${over > 0 ? ' char-progress--over' : ''}`}>
        <SectionTitle>{t('progress.title', lang)}</SectionTitle>
        <LevelMedal
          label={t('progress.level', lang)} lang={lang}
          value={level} min={1} max={Math.max(MAX_PLAYER_LEVEL, treeBaseLevel(state.doc))}
          onChange={(l) => dispatch({ type: 'level', level: l })}
        />
        {/* Опыт как на вкладке «Характеристики»: полоса до порога следующего уровня (xpNeed — формула игры) */}
        <div className="char-progress__xpbox">
          {level < MAX_PLAYER_LEVEL && (
            <div className="char-budget__bar char-progress__xpbar" style={{ '--fill': xpFill } as CSSProperties} aria-hidden="true"><span /></div>
          )}
          <p className="char-progress__xp" data-testid="xp">
            <span>{t('stats.xp', lang)}</span>
            <b>{level >= MAX_PLAYER_LEVEL ? t('progress.xpMax', lang) : need === null ? `${xp}` : `${xp} / ${need}`}</b>
          </p>
        </div>
        <div className="char-budget" data-testid="budget" role="group" aria-label={t('progress.points', lang)}>
          {tiles.map((x) => (
            <div key={x.key} className={`char-budget__tile char-budget__tile--${x.key}`}>
              <span className="kit-label">
                {skillPointIcon() && <img className="char-budget__icon" src={skillPointIcon()!} alt="" draggable={false} />}
                {x.label}
              </span>
              <b className="char-budget__value" data-testid={`budget-${x.key}`}>{x.value}</b>
            </div>
          ))}
        </div>
        {over > 0 && (
          <p className="char-progress__over kit-badge kit-badge--danger" data-testid="overspend" role="alert">{t('progress.overspend', lang, { n: over })}</p>
        )}
        {/* перерасход уже был в файле (например, из-за мода): дерево остаётся как есть, запись разрешена */}
        {over > 0 && !b.issues.length && (
          <p className="char-progress__hint" data-testid="overspend-kept">{t('progress.overspend.kept', lang)}</p>
        )}
        <div className="char-progress__actions">
          <div className="char-progress__act">
            <Button size="row" variant={b.issues.length ? 'primary' : 'secondary'} onClick={() => dispatch({ type: 'resetToLegal' })}>
              {t('progress.resetLegal', lang)}
            </Button>
            <p className="char-progress__hint">{t('progress.resetLegal.hint', lang)}</p>
          </div>
          <div className="char-progress__act">
            <Button size="row" onClick={() => setConfirmRefund(true)}>{t('progress.refundAll', lang)}</Button>
            <p className="char-progress__hint">{t('progress.refundAll.hint', lang)}</p>
          </div>
          <div className="char-progress__act">
            <Button size="row" disabled={!state.history.length} onClick={() => dispatch({ type: 'undo' })}>
              {t('progress.undo', lang)}
            </Button>
            <p className="char-progress__hint">{t('progress.undo.hint', lang)}</p>
          </div>
        </div>
        <ul className="kit-sep char-attrs" aria-label={t('tree.attributes', lang)}>
          {attrs.map((a) => (
            <li key={a.guid}>
              <Marquee>{cat.text(a.nameKey, lang)}</Marquee>
              <b>{a.value}</b>
            </li>
          ))}
        </ul>
      </div>
      <ConfirmDialog
        open={confirmRefund}
        title={t('progress.refundAll.title', lang)}
        items={[t('progress.refundAll.item', lang)]}
        confirmLabel={t('progress.refundAll.confirm', lang)}
        cancelLabel={t('progress.cancel', lang)}
        lang={lang}
        onCancel={() => setConfirmRefund(false)}
        onConfirm={() => { setConfirmRefund(false); dispatch({ type: 'refundAll' }); }}
      />
    </Panel>
  );
}
