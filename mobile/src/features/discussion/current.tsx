import { createContext, type ReactNode, useContext, useMemo, useState } from 'react';

type CurrentConversation = {
  /** The conversation shown in the Discussion tab. None: the page that asks the question. */
  id: string | null;
  open: (id: string | null) => void;
};

const Context = createContext<CurrentConversation | null>(null);

/** Shared by the Discussion tab and the history, which opens a conversation in it. */
export function CurrentConversationProvider({ children }: { children: ReactNode }) {
  const [id, open] = useState<string | null>(null);
  const value = useMemo(() => ({ id, open }), [id]);
  return <Context.Provider value={value}>{children}</Context.Provider>;
}

export function useCurrentConversation(): CurrentConversation {
  const value = useContext(Context);
  if (!value) throw new Error('useCurrentConversation must be used inside CurrentConversationProvider');
  return value;
}
