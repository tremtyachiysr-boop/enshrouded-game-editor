// Вкладка «Характеристики»: слева сводка (уровень, Пламя, основные показатели, Пелена), справа подвкладки
// «Основные / Урон / Защита». Всё считается только из сейва персонажа.
import { useMemo, useState, type CSSProperties, type ReactNode } from 'react';
import type { Catalog } from '../../core/data/catalog';
import { computeStats, SHIELD_SLOT, type StatsOptions, type StatsResult } from '../../core/rules/character-stats';
import { t, type Lang } from '../../i18n';
import statsUi from '../../data/stats-ui.json';
import { Panel, SectionTitle, Tabs } from '../kit';
import type { EditorState } from '../state/document-store';
import { itemName } from '../character/item-view';
import '../character/character.css';
import { DASH, fmtClock, fmtNum, fmtPct } from './format';
import './stats.css';

type UiId = keyof typeof statsUi;
type SubTab = 'basics' | 'damage' | 'defense';

/** Подпись из официальной локализации игры (FbUiBundle.locatags.rpgTerms.attributes). */
export const statLabel = (cat: Catalog, id: UiId, lang: Lang): string => (cat.text(statsUi[id], lang) ?? id).trim();

/**
 * Условия, которых нет в сейве персонажа (сложность мира, «Отдых», огонь рядом, оружие в руке), не задаются:
 * решение пользователя (28.11) — показывать только то, что берётся из сейва. Числа — без временных эффектов.
 */
const SAVE_ONLY: StatsOptions = { preset: 'Default', rested: false, heatSource: 0, weaponSlot: null };

export function StatsTab({ state, cat, lang }: { state: EditorState; cat: Catalog; lang: Lang }) {
  const doc = state.doc;
  const [sub, setSub] = useState<SubTab>('basics');
  // Пересчёт при смене персонажа (уровень, узлы, экипировка) или знаний
  const stats = useMemo(
    () => doc && computeStats(doc.character, doc.knowledge, cat, SAVE_ONLY),
    [doc?.character, doc?.knowledge, cat], // eslint-disable-line react-hooks/exhaustive-deps
  );
  if (!doc || !stats) return null;
  const L = (id: UiId) => statLabel(cat, id, lang);
  const shield = doc.character.equipment.find((e) => e.slot === SHIELD_SLOT && e.itemId !== 0 && e.count > 0);

  return (
    <div className="stats-tab">
      <div className="stats-body">
        <aside className="stats-pane stats-left">
          <Panel>
            <Summary s={stats.summary} cat={cat} lang={lang} />
          </Panel>
        </aside>
        <div className="stats-pane stats-right">
          <Panel>
          <div className="stats-right__tabs">
            <Tabs
              tabs={[
                { id: 'basics', label: L('groupPrimary') },
                { id: 'damage', label: L('tabDamage') },
                { id: 'defense', label: L('groupProtection') },
              ]}
              active={sub} onChange={(id) => setSub(id as SubTab)}
            />
          </div>
          {sub === 'basics' && <Basics s={stats} cat={cat} lang={lang} />}
          {sub === 'damage' && <Damage s={stats} cat={cat} lang={lang} />}
          {sub === 'defense' && <Defense s={stats} cat={cat} lang={lang} shieldName={shield ? itemName(cat, shield.itemId, lang) : null} />}
          </Panel>
        </div>
      </div>
    </div>
  );
}

// ---------- Мелкие части ----------

function Row({ name, value, sub }: { name: string; value: string; sub?: boolean }) {
  return (
    <div className={`kit-row kit-line${sub ? ' kit-row--sub' : ''}`}>
      <dt>{name}</dt>
      <dd>{value}</dd>
    </div>
  );
}

function Group({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className="stats-group">
      <SectionTitle>{title}</SectionTitle>
      <dl className="kit-rows">{children}</dl>
    </section>
  );
}

// ---------- Левая колонка ----------

function Summary({ s, cat, lang }: { s: StatsResult['summary']; cat: Catalog; lang: Lang }) {
  const L = (id: UiId) => statLabel(cat, id, lang);
  const sec = (n: number) => t('stats.sec', lang, { n: fmtNum(n, lang) });
  const fill = s.xpNeed ? Math.min(1, s.xp / s.xpNeed) : 0;
  return (
    <>
      <section className="stats-group">
        <SectionTitle>{t('stats.level.title', lang)}</SectionTitle>
        <div className="stats-medal">
          <div className="char-medal">
            <span className="char-medal__ornament" aria-hidden="true" />
            <span className="char-medal__badge" aria-hidden="true" />
            <span className="stats-medal__num" data-testid="stats-level">{s.level}</span>
          </div>
          <div className="stats-xp">
            <div className="char-budget__bar" style={{ '--fill': fill } as CSSProperties} aria-hidden="true"><span /></div>
            <p className="stats-xp__text" data-testid="stats-xp">
              <span>{t('stats.xp', lang)}</span>
              <b>{s.xpNeed === null ? s.xp : `${s.xp} / ${s.xpNeed}`}</b>
            </p>
          </div>
        </div>
        <dl className="kit-rows">
          <div className="kit-row kit-line kit-row--flame">
            <dt>{t('stats.flame.title', lang)}</dt>
            <dd data-testid="stats-flame">{s.flameLevel}</dd>
          </div>
        </dl>
      </section>
      <Group title={L('groupMain')}>
        <Row name={L('health')} value={fmtNum(s.health, lang)} />
        <Row name={L('mana')} value={fmtNum(s.mana, lang)} />
        <Row name={L('stamina')} value={fmtNum(s.stamina, lang)} />
        <Row name={L('damageMelee')} value={fmtPct(s.meleeDmgPct, lang)} />
        <Row name={L('damageRanged')} value={fmtPct(s.rangedDmgPct, lang)} />
        <Row name={L('damageSpell')} value={fmtPct(s.magicDmgPct, lang)} />
        <Row name={L('oxygen')} value={sec(s.oxygen)} />
      </Group>
      <Group title={L('groupFogSurvival')}>
        <Row name={L('fogResistance')} value={fmtNum(s.fogResistanceLevel, lang)} />
        <Row name={L('fogResistanceDuration')} value={fmtClock(s.fogSeconds)} />
      </Group>
    </>
  );
}

// ---------- Основы ----------

function Basics({ s, cat, lang }: { s: StatsResult; cat: Catalog; lang: Lang }) {
  const L = (id: UiId) => statLabel(cat, id, lang);
  const n = (v: number | null) => fmtNum(v, lang);
  const sec = (v: number) => t('stats.sec', lang, { n: n(v) });
  const { attributes: a, regen: r, misc: m } = s.basics;
  return (
    <div className="stats-groups">
      <div className="stats-col">
      <Group title={L('groupPrimary')}>
        <Row name={L('constitution')} value={n(a.constitution)} />
        <Row name={L('spirit')} value={n(a.spirit)} />
        <Row name={L('endurance')} value={n(a.endurance)} />
        <Row name={L('strength')} value={n(a.strength)} />
        <Row name={L('dexterity')} value={n(a.dexterity)} />
        <Row name={L('intelligence')} value={n(a.intelligence)} />
      </Group>
      <Group title={L('groupMisc')}>
        <Row name={L('healing')} value={fmtPct(m.healingPct, lang)} />
        <Row name={L('reviveDuration')} value={sec(m.reviveSeconds)} />
        <Row name={L('reviveHealth')} value={fmtPct(m.reviveHealPct, lang)} />
        <Row name={L('freezeBuildUp')} value={fmtPct(m.freezeBuildupPct, lang)} />
        <Row name={L('freezeResistance')} value={n(m.frostResistance)} />
        <Row name={L('freezeResistRemainingDuration')} value={fmtClock(m.frostResistSeconds)} />
        <Row name={t('stats.wet', lang)} value={fmtClock(m.wetSeconds)} />
      </Group>
      </div>
      <div className="stats-col">
      <Group title={L('groupRegeneration')}>
        <Row name={L('healthRegeneration')} value={n(r.health)} />
        <Row name={L('healthRegenerationDelay')} value={sec(r.healthDelaySec)} />
        <Row name={L('manaRegeneration')} value={n(r.mana)} />
        <Row name={L('manaRegenerationDelay')} value={sec(r.manaDelaySec)} />
        <Row name={L('staminaRegeneration')} value={n(r.stamina)} />
        <Row name={L('staminaRegenerationDelay')} value={sec(r.staminaDelaySec)} />
      </Group>
      </div>
    </div>
  );
}

// ---------- Повреждения ----------

function Damage({ s, cat, lang }: { s: StatsResult; cat: Catalog; lang: Lang }) {
  const L = (id: UiId) => statLabel(cat, id, lang);
  const p = (v: number | null) => fmtPct(v, lang);
  const d = s.damage;
  const enemies: [UiId, number][] = [
    ['foeMagicalDamage', d.vsEnemyPct.magical], ['foeMeleeDamage', d.vsEnemyPct.melee], ['foeRangedDamage', d.vsEnemyPct.ranged],
    ['foeFlyingDamage', d.vsEnemyPct.flying], ['foeSkeletonDamage', d.vsEnemyPct.undead], ['foeDrakDamage', d.vsEnemyPct.drak],
    ['foeFellDamage', d.vsEnemyPct.fell], ['foeScavengerDamage', d.vsEnemyPct.scavenger], ['foeVukahDamage', d.vsEnemyPct.vukah],
    ['foeWildlifeDamage', d.vsEnemyPct.wildlife],
  ];
  const weapons: [UiId, number][] = [
    ['oneHandDamage', d.weaponPct.oneHand], ['twoHandDamage', d.weaponPct.twoHand], ['twoHandedGreatswordDamage', d.weaponPct.greatsword],
    ['staffDamage', d.weaponPct.staff], ['wandDamage', d.weaponPct.wand], ['bowDamage', d.weaponPct.bow],
    ['daggerDamage', d.weaponPct.dagger], ['throwableDamage', d.weaponPct.throwable], ['unarmedDamage', d.weaponPct.unarmed],
    ['magicDamageBlunt', d.typePct.blunt], ['magicDamageCut', d.typePct.cut], ['magicDamagePierce', d.typePct.pierce],
    ['magicDamageFire', d.typePct.fire], ['magicDamageIce', d.typePct.ice], ['magicDamageLightning', d.typePct.lightning],
    ['magicDamageFog', d.typePct.fog],
  ];
  return (
    <div className="stats-groups">
      <div className="stats-col">
      <Group title={L('groupDamage')}>
        <Row name={L('offenseCritical')} value={p(d.critDamagePct)} />
        <Row name={L('offenseCritChance')} value={p(d.critChancePct)} />
        <Row name={L('critChanceMelee')} value={p(d.critMeleePct)} />
        <Row name={L('critChanceMagical')} value={p(d.critMagicPct)} />
        <Row name={L('critChanceRanged')} value={p(d.critRangedPct)} />
        <Row name={L('sneakAttack')} value={p(d.sneakPct)} />
        <Row name={L('mercilessAttack')} value={p(d.mercilessPct)} />
        <Row name={L('offenseBackstab')} value={p(d.backstabPct)} />
        <Row name={L('skillShotDamage')} value={p(d.skillShotPct)} />
      </Group>
      <Group title={L('groupEnemyDamage')}>
        {enemies.map(([id, v]) => <Row key={id} name={L(id)} value={p(v)} />)}
      </Group>
      </div>
      <div className="stats-col">
      <Group title={L('groupWeaponDamage')}>
        {weapons.map(([id, v]) => <Row key={id} name={L(id)} value={p(v)} />)}
      </Group>
      </div>
    </div>
  );
}

// ---------- Защита ----------

function Defense({ s, cat, lang, shieldName }: { s: StatsResult; cat: Catalog; lang: Lang; shieldName: string | null }) {
  const L = (id: UiId) => statLabel(cat, id, lang);
  const n = (v: number | null) => fmtNum(v, lang);
  const { block, parry, armorPhysical: ap, armorMagical: am, resistPct: rp } = s.defense;
  const parryName = shieldName && parry !== null
    ? t('stats.parryShield', lang, { label: L('parryAttribute'), shield: shieldName })
    : L('parryAttribute');
  const rows: { name: string; armor: string; res: string; sub?: boolean }[] = [
    { name: L('protectionPhysical'), armor: n(ap.total), res: fmtPct(rp.physical, lang) },
    { name: L('resistancePhysicalCut'), armor: n(ap.cut), res: fmtPct(rp.cut, lang), sub: true },
    { name: L('resistancePhysicalPierce'), armor: n(ap.pierce), res: fmtPct(rp.pierce, lang), sub: true },
    { name: L('resistancePhysicalBlunt'), armor: n(ap.blunt), res: fmtPct(rp.blunt, lang), sub: true },
    { name: L('protectionMagical'), armor: n(am.total), res: fmtPct(rp.magical, lang) },
    { name: L('resistanceMagicalFire'), armor: n(am.fire), res: fmtPct(rp.fire, lang), sub: true },
    { name: L('resistanceMagicalIce'), armor: n(am.ice), res: fmtPct(rp.ice, lang), sub: true },
    { name: L('resistanceMagicalLightning'), armor: n(am.lightning), res: fmtPct(rp.lightning, lang), sub: true },
    { name: L('resistanceMagicalFog'), armor: n(am.fog), res: fmtPct(rp.fog, lang), sub: true },
    { name: L('poisonSusceptibility'), armor: DASH, res: rp.poison === 0 ? DASH : fmtPct(rp.poison, lang) },
  ];
  const cols = ['physical', 'magical', 'cut', 'pierce', 'blunt', 'fire', 'ice', 'lightning', 'fog'] as const;
  return (
    <div className="stats-groups">
      <div className="stats-col">
        <section className="stats-group">
          <SectionTitle>{L('groupProtection')}</SectionTitle>
          <div className="stats-cards">
            <div className="kit-card">
              <span className="kit-card__value">{n(block)}</span>
              <span className="kit-card__label">{L('blockAttribute')}</span>
            </div>
            <div className="kit-card">
              <span className="kit-card__value">{n(parry)}</span>
              <span className="kit-card__label">{parryName}</span>
            </div>
          </div>
        </section>
      </div>
      <section className="stats-group">
        <table className="stats-table">
          <thead>
            <tr><th scope="col" /><th scope="col">{L('headerArmor')}</th><th scope="col">{L('headerResistance')}</th></tr>
          </thead>
          <tbody>
            {rows.map((r) => (
              <tr key={r.name} className={r.sub ? 'stats-table__sub' : undefined}>
                <td>{r.name}</td><td>{r.armor}</td><td>{r.res}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </section>
      {s.defense.byItem.length > 0 && (
        <section className="stats-group stats-group--wide">
          <SectionTitle>{t('stats.byItem.title', lang)}</SectionTitle>
          <table className="stats-table stats-table--items">
            <thead>
              <tr>
                <th scope="col" />
                <th scope="col">{t('stats.byItem.level', lang)}</th>
                {cols.map((c) => <th key={c} scope="col">{t(`stats.byItem.${c}`, lang)}</th>)}
              </tr>
            </thead>
            <tbody>
              {s.defense.byItem.map((it) => (
                <tr key={it.slot}>
                  <td>{itemName(cat, it.itemId, lang)}</td>
                  <td>{it.level}</td>
                  {cols.map((c) => <td key={c} className={it[c] === 0 ? 'stats-table__zero' : undefined}>{it[c] === 0 ? DASH : n(it[c])}</td>)}
                </tr>
              ))}
            </tbody>
          </table>
        </section>
      )}
    </div>
  );
}
