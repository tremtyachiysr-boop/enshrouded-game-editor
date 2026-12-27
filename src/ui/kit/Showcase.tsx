import { useState, type ReactNode } from 'react';
import { t, type Lang, type MessageKey } from '../../i18n';
import '../fonts.css';
import '../theme.css';
import { Button, ConfirmDialog, LangSelect, Modal, NumberField, Panel, Tabs, Toggle, Tooltip } from './index';
import { RefusalDialog } from '../shell/RefusalDialog';

const row = { display: 'flex', flexWrap: 'wrap', gap: 20, alignItems: 'center' } as const;

function Block({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section style={{ marginBottom: 36 }}>
      <h2 style={{ margin: '0 0 14px', fontSize: 13, letterSpacing: '.14em', textTransform: 'uppercase', color: 'var(--color-text-dim)' }}>{title}</h2>
      <div style={row}>{children}</div>
    </section>
  );
}

/** Страница `?kit=1`: все компоненты дизайн-системы во всех состояниях. */
export function Showcase() {
  const [lang, setLang] = useState<Lang>('ru');
  const [tab, setTab] = useState('char');
  const [on, setOn] = useState(true);
  const [level, setLevel] = useState(9);
  const [modal, setModal] = useState(false);
  const [refusal, setRefusal] = useState<string | null>(null);
  const [confirm, setConfirm] = useState(false);
  const [dangerConfirm, setDangerConfirm] = useState(false);
  const [log, setLog] = useState('—');
  const T = (k: MessageKey) => t(k, lang);

  return (
    <div style={{ minHeight: '100%', padding: '24px 40px 80px', background: 'radial-gradient(ellipse at top, #251f45 0%, var(--color-bg) 60%)' }}>
      <div style={{ ...row, justifyContent: 'space-between', marginBottom: 24 }}>
        <h1 style={{ margin: 0, fontFamily: 'var(--font-logo)', fontSize: 30, letterSpacing: '.06em', color: 'var(--color-gold-bright)' }}>Design Kit</h1>
        <LangSelect lang={lang} onLang={setLang} label={T('app.language')} />
      </div>

      <Block title="Tabs">
        <div style={{ width: '100%' }}>
          <Tabs active={tab} onChange={setTab} tabs={[
            { id: 'char', label: T('demo.tab.char') },
            { id: 'recipes', label: T('demo.tab.recipes') },
            { id: 'base', label: T('demo.tab.base'), disabled: true },
          ]} />
        </div>
      </Block>

      <Block title="Button: primary / secondary / danger / disabled">
        <Button variant="primary" onClick={() => setLog('primary')}>{T('demo.btn.save')}</Button>
        <Button variant="secondary" onClick={() => setLog('secondary')}>{T('demo.btn.backups')}</Button>
        <Button variant="danger" onClick={() => setLog('danger')}>{T('demo.btn.refund')}</Button>
        <Button variant="primary" disabled>{T('demo.btn.disabled')}</Button>
        <Button variant="secondary" disabled>{T('demo.btn.disabled')}</Button>
        <span style={{ color: 'var(--color-text-dim)' }}>{t('demo.clicked', lang, { v: log })}</span>
      </Block>

      <Block title="Toggle: on / off / disabled">
        <Toggle checked={on} onChange={setOn} label={T('demo.toggle.root')} />
        <Toggle checked={!on} onChange={(v) => setOn(!v)} label={T('demo.toggle.well')} />
        <Toggle checked disabled onChange={() => {}} label={T('demo.toggle.disabledOn')} />
        <Toggle checked={false} disabled onChange={() => {}} label={T('demo.toggle.disabledOff')} />
      </Block>

      <Block title="NumberField (1..50)">
        <NumberField lang={lang} label={T('demo.level')} value={level} min={1} max={50} onChange={setLevel} />
        <NumberField lang={lang} label="Min" value={1} min={1} max={50} onChange={() => {}} />
        <NumberField lang={lang} label="Max" value={50} min={1} max={50} onChange={() => {}} />
      </Block>

      <Block title="Panel: full / simple / minimal">
        <div style={{ width: 300 }}><Panel title={T('demo.panel.fullTitle')} variant="full">{T('demo.panel.fullBody')}</Panel></div>
        <div style={{ width: 300 }}><Panel title={T('demo.panel.simpleTitle')} variant="simple">{T('demo.panel.simpleBody')}</Panel></div>
        <div style={{ width: 300 }}><Panel variant="minimal">{T('demo.panel.minimalBody')}</Panel></div>
      </Block>

      <Block title="Tooltip">
        <Tooltip text={T('demo.tip.hoverText')}><Button variant="secondary">{T('demo.tip.hoverBtn')}</Button></Tooltip>
        <div style={{ paddingTop: 56 }}>
          <Tooltip open text={T('demo.tip.openText')}><Button variant="secondary">{T('demo.tip.openBtn')}</Button></Tooltip>
        </div>
      </Block>

      <Block title="Modal / ConfirmDialog">
        <Button variant="secondary" onClick={() => setModal(true)}>Modal</Button>
        <Button variant="primary" onClick={() => setConfirm(true)}>ConfirmDialog</Button>
        <Button variant="danger" onClick={() => setDangerConfirm(true)}>ConfirmDialog danger</Button>
      </Block>

      <Block title="RefusalDialog (отказ записи)">
        {['disk-full|os error 112', 'build-failed|player_character: skill repeated', 'pair-broken|world: write failed', 'name-invalid'].map((code) => (
          <Button key={code} variant="secondary" onClick={() => setRefusal(code)}>{code.split('|')[0]}</Button>
        ))}
      </Block>
      <RefusalDialog lang={lang} error={refusal === null ? null : new Error(refusal)} report={refusal ?? ''} onClose={() => setRefusal(null)} />

      <Modal lang={lang} open={modal} onClose={() => setModal(false)} title={T('demo.modal.title')}>
        {T('demo.modal.body')}
      </Modal>
      <ConfirmDialog
        lang={lang}
        open={confirm}
        title={T('demo.confirm.title')}
        items={[T('demo.confirm.item1'), T('demo.confirm.item2')]}
        confirmLabel={T('demo.confirm.ok')}
        cancelLabel={T('demo.cancel')}
        onConfirm={() => setConfirm(false)}
        onCancel={() => setConfirm(false)}
      />
      <ConfirmDialog
        lang={lang}
        danger
        open={dangerConfirm}
        title={T('demo.danger.title')}
        items={[T('demo.danger.item1'), T('demo.danger.item2')]}
        confirmLabel={T('demo.danger.ok')}
        cancelLabel={T('demo.cancel')}
        onConfirm={() => setDangerConfirm(false)}
        onCancel={() => setDangerConfirm(false)}
      />
    </div>
  );
}
