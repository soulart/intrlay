export class Cursor {
    public end: number;

    private readonly _destination?: Uint8Array;

    public constructor(end: number, destination?: Uint8Array) {
        this.end = end;
        this._destination = destination;
    }

    public reserve(bytes: number, alignment: number, clearPayload = true): number {
        const previous = this.end;
        const start = Math.ceil(this.end / alignment) * alignment;
        this.end = start + bytes;
        if (!Number.isSafeInteger(this.end) || this.end > 0xffffffff || bytes < 0) {
            throw new RangeError("Intrlay buffer exceeds u32 capacity");
        }
        const destination = this._destination;
        if (destination !== undefined) {
            if (this.end > destination.byteLength) {
                throw new RangeError("buffer capacity");
            }
            const limit = clearPayload ? this.end : start;
            if (limit !== previous) destination.fill(0, previous, limit);
        }
        return start;
    }

    /** Rejects a source whose payload size changed between measurement and writing. */
    public finish(byteLength: number): void {
        if (this.end !== byteLength) {
            throw new RangeError("Intrlay layout changed during construction");
        }
    }
}

export function count(value: number | ArrayLike<unknown>): number {
    const length = typeof value === "number" ? value : value.length;
    if (!Number.isInteger(length) || length < 0 || length > 0xffffffff) {
        throw new RangeError("Intrlay element count exceeds u32 capacity");
    }
    return length;
}
