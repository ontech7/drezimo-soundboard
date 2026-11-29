import { type KeyboardEvent, type ReactNode, useId, useRef } from "react";

/** A row of tabs over one panel, moved through with the arrow keys as the WAI-ARIA tabs pattern does */
export function Tabs<T extends string>(props: {
  label: string;
  tabs: T[];
  names: Record<T, string>;
  tab: T;
  onTab: (tab: T) => void;
  /** A small number by a tab's name, as the new things in it */
  counts?: Partial<Record<T, number>>;
  children: ReactNode;
}) {
  const { tabs, tab, onTab } = props;
  const id = useId();
  const buttons = useRef<(HTMLButtonElement | null)[]>([]);

  const keys = (event: KeyboardEvent) => {
    const at = tabs.indexOf(tab);
    const next = { ArrowRight: at + 1, ArrowLeft: at - 1, Home: 0, End: tabs.length - 1 }[event.key];
    if (next === undefined) return;
    event.preventDefault();
    const moved = (next + tabs.length) % tabs.length;
    onTab(tabs[moved]);
    buttons.current[moved]?.focus();
  };

  return (
    <>
      <div className="tabs" role="tablist" aria-label={props.label} onKeyDown={keys}>
        {tabs.map((name, index) => (
          <button
            key={name}
            ref={(button) => {
              buttons.current[index] = button;
            }}
            type="button"
            role="tab"
            id={`${id}-${name}`}
            aria-selected={tab === name}
            aria-controls={tab === name ? `${id}-${name}-panel` : undefined}
            tabIndex={tab === name ? 0 : -1}
            className={tab === name ? "tab on" : "tab"}
            onClick={() => onTab(name)}
          >
            {props.names[name]}
            {!!props.counts?.[name] && <span className="tab-count">{props.counts[name]}</span>}
          </button>
        ))}
      </div>
      <div className="tab-panel" role="tabpanel" id={`${id}-${tab}-panel`} aria-labelledby={`${id}-${tab}`}>
        {props.children}
      </div>
    </>
  );
}
