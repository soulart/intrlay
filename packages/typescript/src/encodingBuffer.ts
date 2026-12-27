import { Cursor } from "./cursor.js";
import { Storage } from "./storage.js";

/** Pin the byte range without copying, even when the source tracks buffer growth. */
function fixedByteRange(bytes: Uint8Array, length = bytes.byteLength): Uint8Array {
    if (length === bytes.byteLength) {
        const buffer = bytes.buffer;
        const canResize = ("resizable" in buffer && buffer.resizable)
            || ("growable" in buffer && buffer.growable);
        if (!canResize) return bytes;
    }
    return bytes.subarray(0, length);
}

/**
 * Reuses the cursor and numeric views over the original byte range.
 * Construct a new EncodingBuffer to use a resized range.
 * Previous views still reference this storage and observe subsequent writes.
 */
export class EncodingBuffer {
    public readonly bytes: Uint8Array;
    public readonly cursor: Cursor;
    public readonly storage: Storage;
    private _storage: Storage | undefined;

    public constructor(bytes: Uint8Array) {
        this.bytes = fixedByteRange(bytes);
        this.storage = new Storage(this.bytes);
        this.cursor = new Cursor(0, this.bytes);
    }

    /** Reuse the last result without narrowing the next write's capacity. */
    public prefix(size: number): Storage {
        if (size === this.bytes.byteLength) return this.storage;
        return this._storage?.bytes.byteLength === size
            ? this._storage
            : (this._storage = new Storage(this.bytes.subarray(0, size)));
    }
}

/** Check the fixed header before writing. A cursor initializes subsequent reservations. */
export function writeStorage(
    target: Uint8Array | EncodingBuffer,
    headerSize: number,
    alignment: number,
    clearHeader = true
): Storage {
    const raw = ArrayBuffer.isView(target);
    const bytes = raw ? target : target.bytes;
    if (bytes.byteLength < headerSize || bytes.byteOffset % alignment !== 0) {
        throw new RangeError("buffer capacity or alignment");
    }
    if (clearHeader) bytes.fill(0, 0, headerSize);
    return raw ? new Storage(bytes) : target.storage;
}

/** A fixed-size writer never needs a cursor. */
export function beginWrite(target: Uint8Array | EncodingBuffer, headerSize: number): Cursor {
    if (ArrayBuffer.isView(target)) return new Cursor(headerSize, target);
    target.cursor.end = headerSize;
    return target.cursor;
}

/** Expose only bytes occupied by the completed message. */
export function finishWrite(target: Uint8Array | EncodingBuffer, storage: Storage, end: number): Storage {
    if (!ArrayBuffer.isView(target)) return target.prefix(end);
    const range = fixedByteRange(target, end);
    return range === target ? storage : new Storage(range);
}
