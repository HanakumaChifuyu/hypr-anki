import type { components } from './schema';

export type ApiSchemas = components['schemas'];

export type ApiErrorBody = ApiSchemas['ErrorResponse'];

export type Deck = ApiSchemas['Deck'];
export type CreateDeck = ApiSchemas['CreateDeck'];
export type UpdateDeck = ApiSchemas['UpdateDeck'];
export type RenameDeck = ApiSchemas['RenameDeck'];
export type MoveDeck = ApiSchemas['MoveDeck'];

export type Card = ApiSchemas['Card'];
export type CardDetails = ApiSchemas['CardDetails'];
export type CardPage = ApiSchemas['CardPage'];
export type CardReview = ApiSchemas['CardReview'];
export type CreateCardInput = ApiSchemas['CreateCardInput'];
export type ReviewAnswer = ApiSchemas['ReviewAnswer'];
export type ReviewResult = ApiSchemas['ReviewResult'];
export type StoredMemoryState = ApiSchemas['StoredMemoryState'];

export type Field = ApiSchemas['Field'];
export type FieldType = ApiSchemas['FieldType'];
export type NoteType = ApiSchemas['NoteType'];
export type CreateNoteType = ApiSchemas['CreateNoteType'];
export type UpdateNoteType = ApiSchemas['UpdateNoteType'];
