import { Fragment, type ReactNode } from 'react';

/**
 * Разметка текстов игры (локализация): <b>…</b> — жирный, переносы строк сохраняются,
 * прочие теги (<npc>, <i> и т. п.) убираются, текст внутри остаётся.
 */
export function parseGameText(text: string): ReactNode[] {
  const out: ReactNode[] = [];
  let bold = false;
  let key = 0;
  for (const part of text.split(/(<\/?[a-zA-Z][^>]*>)/)) {
    if (!part) continue;
    const tag = /^<(\/?)([a-zA-Z]+)[^>]*>$/.exec(part);
    if (tag) {
      if (tag[2].toLowerCase() === 'b') bold = tag[1] !== '/';
      continue;
    }
    const lines = part.split('\n');
    lines.forEach((line, i) => {
      if (i > 0) out.push(<br key={key++} />);
      if (line) out.push(bold ? <strong key={key++}>{line}</strong> : <Fragment key={key++}>{line}</Fragment>);
    });
  }
  return out;
}

export function GameText({ text }: { text: string }) {
  return <>{parseGameText(text)}</>;
}
