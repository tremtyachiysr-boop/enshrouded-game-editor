// Окно первого запуска сборки «ресурсы из игры»: поиск игры, чтение данных игры, запуск редактора.
// Кэш готов — окно первого запуска не показывается (окно программы скрыто, пока не откроется редактор);
// показываем его, только если надо читать игру или что-то не получилось.
import { useCallback, useEffect, useRef, useState } from 'react';
import { open } from '@tauri-apps/plugin-dialog';
import { loadLang, t, type Lang, type MessageKey } from '../i18n';
import { Button } from '../ui/kit/Button';
import { revealWindow } from '../ui/shell/reveal';
import { ExtractError, errorText, extract, forgetCache, gameDataStatus, loadData, logFailure, setGameDir, type Status } from './loader';
import './first-run.css';

type Step = 'find' | 'read' | 'load';
type View =
  | { kind: 'busy'; step: Step; part: number; status: Status | null }
  | { kind: 'problem'; message: MessageKey; vars?: Record<string, string | number>; status: Status | null; retry: boolean;
      /** Точная причина сбоя и файл журнала, куда она записана. */
      detail?: string; log?: string | null };

const STEPS: Step[] = ['find', 'read', 'load'];

function problemOf(st: Status): MessageKey {
  if (st.state === 'no-game') return 'boot.noGame';
  if (st.problem === 'no-exe') return 'boot.badGame.noExe';
  if (st.problem === 'no-kfc') return 'boot.badGame.noKfc';
  return 'boot.badGame.noVersion';
}

export function FirstRun({ onReady }: { onReady: () => void }) {
  const [lang] = useState<Lang>(loadLang);
  const [view, setView] = useState<View>({ kind: 'busy', step: 'find', part: 0, status: null });
  const running = useRef(false);

  const finish = useCallback(async (build: number, status: Status | null) => {
    setView({ kind: 'busy', step: 'load', part: 1, status });
    try {
      await loadData(build);
      onReady();
    } catch (e) {
      const log = await logFailure('загрузка сохранённых данных', e, build);
      // Сохранённые данные не открылись (повреждены): забываем их — «Повторить» прочитает игру заново.
      await forgetCache(build).catch(() => {});
      setView({ kind: 'problem', message: 'boot.fail.load', status, retry: true, detail: errorText(e), log });
    }
  }, [onReady]);

  const run = useCallback(async (given?: Status) => {
    if (running.current) return;
    running.current = true;
    try {
      setView({ kind: 'busy', step: 'find', part: 0, status: given ?? null });
      const st = given ?? (await gameDataStatus());
      if (st.state === 'ready' && st.game) return void (await finish(st.game.build, st));
      if (st.state !== 'extract' || !st.game) {
        return setView({ kind: 'problem', message: problemOf(st), vars: { dir: st.dir ?? '' }, status: st, retry: false });
      }
      setView({ kind: 'busy', step: 'read', part: 0, status: st });
      try {
        const build = await extract((part) => setView({ kind: 'busy', step: 'read', part, status: st }));
        await finish(build, st);
      } catch (e) {
        const stage = e instanceof ExtractError ? e.stage : 'read';
        // «unsupported|…» при записи — картинка игры не получилась: это версия игры, а не диск.
        const disk = stage === 'save' && !String((e as Error)?.message ?? e).includes('unsupported|');
        const log = await logFailure('чтение данных игры', e, st.game.build);
        setView({ kind: 'problem', message: disk ? 'boot.fail.save' : 'boot.fail.read', status: st, retry: true, detail: errorText(e), log });
      }
    } catch (e) {
      const log = await logFailure('первый запуск', e);
      setView({ kind: 'problem', message: 'boot.fail.load', status: null, retry: true, detail: errorText(e), log });
    } finally {
      running.current = false;
    }
  }, [finish]);

  useEffect(() => { void run(); }, [run]);
  // Чтение игры (долго) или ошибка — окну есть что показать.
  const visible = view.kind === 'problem' || view.step === 'read';
  useEffect(() => { if (visible) revealWindow(); }, [visible]);

  /** Папка выбрана вручную (`dir`) или снова искать игру в Steam (`null`). */
  const chooseDir = async (dir: string | null) => {
    let st: Status;
    try {
      st = await setGameDir(dir);
    } catch (e) {
      const log = await logFailure('выбор папки игры', e);
      return setView({ kind: 'problem', message: 'boot.fail.save', status: view.status, retry: true, detail: errorText(e), log });
    }
    void run(st);
  };
  const pickDir = async () => {
    const dir = await open({ directory: true, multiple: false, title: t('boot.pickTitle', lang) });
    if (typeof dir === 'string') await chooseDir(dir);
  };

  const status = view.status;
  const stepIndex = view.kind === 'busy' ? STEPS.indexOf(view.step) : -1;
  return (
    <div className="first-run">
      <div className="first-run__box">
        <h1 className="first-run__title">{t('boot.title', lang)}</h1>
        <p className="first-run__intro">{t('boot.intro', lang)}</p>
        {status?.game && (
          <p className="first-run__game">
            {t('boot.game', lang, { dir: status.game.dir })}<br />
            {t('boot.version', lang, { v: status.game.build })}
          </p>
        )}
        <ol className="first-run__steps">
          {STEPS.map((s, i) => (
            <li key={s} className={i < stepIndex ? 'is-done' : i === stepIndex ? 'is-active' : ''}>
              {t(`boot.step.${s}` as MessageKey, lang)}
              {view.kind === 'busy' && view.step === s && s === 'read' && ` — ${Math.round(view.part * 100)}%`}
            </li>
          ))}
        </ol>
        {view.kind === 'busy' && (
          <div className="first-run__bar" aria-hidden="true"><i style={{ width: `${Math.round(view.part * 100)}%` }} /></div>
        )}
        {view.kind === 'problem' && (
          <>
            <p className="first-run__problem" role="alert">{t(view.message, lang, view.vars)}</p>
            {view.detail && <p className="first-run__detail">{t('boot.detail', lang, { text: view.detail })}</p>}
            {view.log && <p className="first-run__hint">{t('boot.logged', lang, { path: view.log })}</p>}
            {view.status?.fallback != null && (
              <p className="first-run__hint">{t('boot.useOldHint', lang, { v: view.status.fallback })}</p>
            )}
            <div className="first-run__actions">
              {view.retry && <Button variant="primary" onClick={() => void run()}>{t('boot.retry', lang)}</Button>}
              <Button onClick={() => void pickDir()}>{t('boot.pickDir', lang)}</Button>
              {view.status?.manual && <Button onClick={() => void chooseDir(null)}>{t('boot.findSteam', lang)}</Button>}
              {view.status?.fallback != null && (
                <Button onClick={() => void finish(view.status!.fallback!, view.status)}>{t('boot.useOld', lang)}</Button>
              )}
            </div>
          </>
        )}
      </div>
    </div>
  );
}
