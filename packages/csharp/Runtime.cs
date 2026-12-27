using System;
using System.Buffers.Binary;
using System.Runtime.CompilerServices;
using System.Text;

namespace Intrlay;

public readonly struct Optional<T>
{
    public bool HasValue { get; }
    public T Value { get; }

    public Optional(T value)
    {
        HasValue = true;
        Value = value;
    }

    public static implicit operator Optional<T>(T value) => new(value);
}

// Only explicit source Box<T> edges allocate a reference. Ordinary records and
// enum payloads remain values, including when stored in arrays.
public sealed class Box<T>
{
    public T Value { get; }

    public Box(T value)
    {
        Value = value;
    }
}

public struct Cursor
{
    public int End;
    private readonly bool _initialize;

    /// <summary>Begin an in-place write, leaving unused capacity untouched.</summary>
    public Cursor(Span<byte> buffer, int headerSize, bool initialize)
    {
        var header = buffer.Slice(0, headerSize);
        if (initialize) header.Clear();
        End = headerSize;
        _initialize = initialize;
    }

    public Cursor(int end)
    {
        End = end;
    }

    public int Reserve(int size, int alignment)
    {
        int start = checked(End + alignment - 1) & -alignment;
        End = checked(start + size);
        if (size < 0)
        {
            throw new ArgumentOutOfRangeException(nameof(size));
        }
        return start;
    }

    /// <summary>Reserve before storing any data, including padding and inactive fields.</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public int Reserve(Span<byte> buffer, int size, int alignment, bool clearPayload)
    {
        int previous = End;
        int start = Reserve(size, alignment);
        if ((uint)End > (uint)buffer.Length)
            throw new ArgumentOutOfRangeException(nameof(buffer));
        if (_initialize)
        {
            int limit = clearPayload ? End : start;
            if (limit != previous) buffer.Slice(previous, limit - previous).Clear();
        }
        return start;
    }

    /// <summary>Checks that construction wrote the previously measured extent.</summary>
    public readonly void Finish(int byteLength)
    {
        if (End != byteLength)
        {
            throw new InvalidOperationException("Input changed size between measurement and writing.");
        }
    }
}
