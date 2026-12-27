export { Storage } from "./storage.js";
export { Cursor, count } from "./cursor.js";
export { encodeString, readString, utf8Length } from "./strings.js";
export { EncodingBuffer, beginWrite, finishWrite, writeStorage } from "./encodingBuffer.js";
export { zeroed, type Zeroed, type ZeroedSequence } from "./zeroed.js";

/** Presence wrapper for an optional whose payload can itself be null. */
export interface Some<T> { readonly value: T; }
