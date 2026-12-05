// Корни Пелены (+1) и Колодцы эликсиров (+3): два переключателя «все / как было в сейве» с описанием.
import { useMemo, type Dispatch } from 'react';
import type { Catalog } from '../../core/data/catalog';
import { listPointSources } from '../../core/rules/skill-points';
import { t, type Lang } from '../../i18n';
import { Button, Panel, SectionTitle, Toggle } from '../kit';
import type { Action, EditorState } from '../state/document-store';
import './character.css';

const KINDS = ['root', 'well'] as const;

export function PointSourcesPanel({ state, dispatch, cat, lang }: {
  state: EditorState; dispatch: Dispatch<Action>; cat: Catalog; lang: Lang;
}) {
  const knowledge = state.doc?.knowledge;
  const sources = useMemo(() => (knowledge ? listPointSources(knowledge, cat) : []), [knowledge, cat]);
  if (!state.doc || !knowledge) return null;
  const refusal = state.lastRefusal?.kind === 'sources' ? state.lastRefusal : null;

  return (
    <Panel>
      <div className="char-points">
        <SectionTitle>{t('points.title', lang)}</SectionTitle>
        {KINDS.map((kind) => {
          const all = sources.filter((s) => s.kind === kind);
          const found = all.filter((s) => s.found);
          const per = all[0]?.points ?? 0;
          const missing = all.filter((s) => !s.found).reduce((sum, s) => sum + s.points, 0);
          const total = all.reduce((sum, s) => sum + s.points, 0);
          const vars = { per, total, n: all.length, x: found.length, add: missing };
          return (
            <div key={kind} className="char-points__kind" data-testid={`all-${kind}`}>
              <Toggle
                checked={found.length === all.length}
                label={t(kind === 'root' ? 'points.allRoots' : 'points.allWells', lang)}
                onChange={(on) => dispatch({ type: 'sourcesAll', which: kind, on })}
              />
              <p className="char-points__hint" data-testid={`found-${kind}s`}>
                {t(kind === 'root' ? 'points.hint.root' : 'points.hint.well', lang, vars)}{' '}
                {missing > 0 ? t('points.hint.add', lang, vars) : t('points.hint.all', lang, vars)}
              </p>
              {refusal?.which === kind && (
                <>
                  <span role="alert" className="char-points__refusal">{t('refusal.source.wouldOverspend', lang)}</span>
                  <Button onClick={() => dispatch({ type: 'resetToLegal' })}>{t('points.refusal.offerReset', lang)}</Button>
                  <p className="char-points__hint">{t('progress.resetLegal.hint', lang)}</p>
                </>
              )}
            </div>
          );
        })}
        <p className="char-points__warning">{t('points.warning', lang)}</p>
      </div>
    </Panel>
  );
}
