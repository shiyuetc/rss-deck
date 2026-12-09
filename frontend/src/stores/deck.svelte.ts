import { createDeck, listDecks } from '../services/deckService';
import type { Deck } from '../types/deck';

export type DeckLoadResult = { ok: true } | { ok: false; reason: unknown };

let decks = $state.raw<readonly Deck[]>([]);
let additionRequested = $state(false);

async function loadDecks(): Promise<DeckLoadResult> {
  try {
    decks = await listDecks();
    return { ok: true };
  } catch (reason) {
    return { ok: false, reason };
  }
}

export const deckStore = {
  get decks() { return decks; },
  get additionRequested() { return additionRequested; },
  requestAddition() { additionRequested = true; },
  clearAdditionRequest() { additionRequested = false; },
  loadDecks,
  async addDeck(name: string) {
    await createDeck(name);
    // 一覧の取得に失敗しても、作成済みのデックは再送信しない。
    return loadDecks();
  },
};
