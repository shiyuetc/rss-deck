import { invoke } from '@tauri-apps/api/core';
import type { Deck } from '../types/deck';

export function listDecks() {
  return invoke<Deck[]>('list_decks');
}

export function createDeck(name: string) {
  return invoke<void>('create_deck', { name });
}
