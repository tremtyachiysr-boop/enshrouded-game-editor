export type TabDef = { id: string; label: string; disabled?: boolean };

/** Вкладки с капителью; недоступные (disabled) не переключаются. */
export function Tabs({ tabs, active, onChange }: {
  tabs: TabDef[];
  active: string;
  onChange: (id: string) => void;
}) {
  return (
    <div role="tablist" className="kit-tabs">
      {tabs.map((tab) => (
        <button
          key={tab.id}
          type="button"
          role="tab"
          aria-selected={tab.id === active}
          disabled={tab.disabled}
          className={`kit-tab${tab.id === active ? ' kit-tab--active' : ''}`}
          onClick={() => { if (!tab.disabled) onChange(tab.id); }}
        >
          {tab.label}
        </button>
      ))}
    </div>
  );
}
