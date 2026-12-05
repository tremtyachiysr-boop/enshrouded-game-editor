// Тонкий провайдер состояния документа: useReducer + каталог.
import { createContext, useContext, useMemo, useReducer, type Dispatch, type ReactNode } from 'react';
import type { Catalog } from '../../core/data/catalog';
import { initialState, reducer, type Action, type EditorState } from './document-store';

type Ctx = { state: EditorState; dispatch: Dispatch<Action>; cat: Catalog };
const DocumentCtx = createContext<Ctx | null>(null);

export function DocumentProvider({ cat, children }: { cat: Catalog; children: ReactNode }) {
  const [state, dispatch] = useReducer((s: EditorState, a: Action) => reducer(s, a, cat), initialState);
  const value = useMemo(() => ({ state, dispatch, cat }), [state, cat]);
  return <DocumentCtx.Provider value={value}>{children}</DocumentCtx.Provider>;
}

export function useDocument(): Ctx {
  const c = useContext(DocumentCtx);
  if (!c) throw new Error('useDocument вне DocumentProvider');
  return c;
}
