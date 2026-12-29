import { createContext, useContext } from 'react';

// Square cut: scenes still draw on the 1920x1080 canvas, but only x 420..1500 is shown,
// so in square mode every scene keeps its content inside that window, with text >= 48 px.
export const SQ_X0 = 420;
export const SQ_X1 = 1500;
export const Sq = createContext(false);
export const useSq = () => useContext(Sq);
