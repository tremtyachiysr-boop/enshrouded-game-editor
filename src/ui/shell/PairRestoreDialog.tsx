// Н4: при запуске — прерванная парная запись «персонаж + мир» (метка осталась после обрыва между двумя заменами
// файлов, например при отключении питания). Окно предлагает вернуть оба файла из бэкапа, сделанного перед той
// записью: «ОК» — вернуть, «Не возвращать» — убрать метку, файлы не трогаются; «×» и Esc — спросить в следующий раз.
import { useEffect, useState } from 'react';
import { t, type Lang } from '../../i18n';
import { errorText } from '../../i18n/errors';
import type { PendingPair, Platform } from '../../platform/types';
import { Button, Modal } from '../kit';

const fileName = (p: string) => p.split(/[\\/]/).pop() ?? p;

export function PairRestoreDialog({ platform, lang, onDone }: {
  platform: Platform; lang: Lang;
  /** Итог: ok — файлы возвращены (открытый слот надо перечитать), text — что показать в строке состояния. */
  onDone: (r: { ok: boolean; text: string }) => void;
}) {
  const [list, setList] = useState<PendingPair[]>([]);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    let off = false;
    void platform.pairs?.pending().then((l) => { if (!off) setList(l); }).catch(() => { /* проверка не вышла — окна нет */ });
    return () => { off = true; };
  }, [platform]);
  const cur = list[0];
  if (!cur || !platform.pairs) return null;
  const next = () => setList((l) => l.slice(1));
  const restore = async () => {
    if (busy) return;
    setBusy(true);
    try {
      await platform.pairs!.restore(cur.marker);
      onDone({ ok: true, text: t('pair.restored', lang) });
    } catch (e) {
      onDone({ ok: false, text: errorText(e, lang, 'restore') });
    } finally {
      setBusy(false);
      next();
    }
  };
  const dismiss = () => {
    void platform.pairs!.dismiss(cur.marker).catch(() => { /* метка останется — спросим при следующем запуске */ });
    next();
  };
  // «×» и Esc только закрывают окно: метка остаётся, спросим при следующем запуске. Убирает её лишь «Не возвращать».
  const items = [
    t(cur.changedAfter ? 'pair.item.after' : 'pair.item.torn', lang),
    t('pair.item.files', lang, { files: cur.files.map((f) => fileName(f.path)).join(', ') }),
    t('pair.item.offer', lang, { ok: t('kit.ok', lang) }),
  ];
  return (
    <Modal open onClose={next} title={t('pair.title', lang)} lang={lang}>
      <ul className="kit-confirm__items" data-testid="pair-restore">
        {items.map((it, i) => <li key={i}>{it}</li>)}
      </ul>
      <div className="kit-button-group kit-button-group--row kit-confirm__actions">
        <Button variant="secondary" autoFocus disabled={busy} onClick={dismiss}>{t('pair.keep', lang)}</Button>
        <Button variant="primary" disabled={busy} onClick={() => void restore()}>{t('kit.ok', lang)}</Button>
      </div>
    </Modal>
  );
}
