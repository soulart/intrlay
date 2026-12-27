using System;
using System.Buffers;
using IntrlayGenerated.ConstructionExtents;
using IntrlayGenerated.Regression;
using ExtentStringsViewReadOnly = IntrlayGenerated.ConstructionExtents.SequenceOfStringViewReadOnly;
using ExtentStringsSpanViewReadOnly = IntrlayGenerated.ConstructionExtents.SequenceOfStringSpanViewReadOnly;

internal static class ConstructionExtents
{
    public static void Run()
    {
        Action<ReadOnlyMemory<string>>[] allocating =
        {
            input => ExtentStringsView.Create(input),
            input => ExtentStringsSpanView.Create(input),
            input => ExtentStringsViewReadOnly.Create(input),
            input => ExtentStringsSpanViewReadOnly.Create(input),
        };
        Func<ReadOnlyMemory<string>, byte[], int>[] inPlace =
        {
            (input, bytes) => ExtentStringsView.CreateInPlace(bytes.AsMemory(3, 24), input).Bytes.Length,
            (input, bytes) => ExtentStringsSpanView.CreateInPlace(bytes.AsSpan(3, 24), input).Bytes.Length,
            (input, bytes) => ExtentStringsViewReadOnly.CreateInPlace(bytes.AsMemory(3, 24), input).Bytes.Length,
            (input, bytes) => ExtentStringsSpanViewReadOnly.CreateInPlace(bytes.AsSpan(3, 24), input).Bytes.Length,
        };
        foreach (bool grow in new[] { false, true })
        {
            foreach (var construct in allocating)
            {
                using var source = new ChangingStrings(grow);
                bool rejected = false;
                try { construct(source.Source); }
                catch (InvalidOperationException) when (!grow) { rejected = true; }
                catch (ArgumentException) when (grow) { rejected = true; }
                if (!rejected) throw new Exception("construction published a different write extent");
            }

            string first = grow ? "Z" : "ABCD";
            foreach (var construct in inPlace)
            {
                using var source = new ChangingStrings(grow);
                var bytes = new byte[30];
                bytes.AsSpan().Fill(0xA5);
                int length = construct(source.Source, bytes);
                if (source.Reads != 1 || length != 16 + first.Length
                    || new ExtentStringsView(bytes.AsMemory(3, length))[0] != first)
                    throw new Exception("in-place construction must consume the first span exactly once");
                if (bytes[2] != 0xA5 || bytes[3 + length] != 0xA5 || bytes[27] != 0xA5)
                    throw new Exception("construction escaped the encoded prefix");
            }
        }

        ReadOnlyMemory<string> stable = new[] { "Z" };
        var value = ExtentStringsView.Create(stable);
        if (value.Bytes.Length != 17 || value[0] != "Z") throw new Exception("stable dynamic construction");
        var storage = new byte[24];
        var reused = ExtentStringsSpanView.CreateInPlace(storage.AsSpan(3), stable);
        if (reused.Bytes.Length != 17 || reused[0] != "Z") throw new Exception("stable reused construction");

        // Fixed native layouts retain their copy path and exact destination slice.
        storage.AsSpan().Fill(0xA5);
        var fixedValue = ScalarView.CreateInPlace(storage.AsMemory(3, 4), 1.25f);
        if (fixedValue.Value != 1.25f || storage[2] != 0xA5 || storage[7] != 0xA5)
            throw new Exception("fixed native construction");
        Console.WriteLine("C#: dynamic factories check their completed extent; fixed native copies are preserved");
    }

    private sealed class ChangingStrings(bool grow) : MemoryManager<string>
    {
        private readonly string[] shortItems = { "Z" };
        private readonly string[] longItems = { "ABCD" };
        public int Reads { get; private set; }

        public ReadOnlyMemory<string> Source => CreateMemory(1);
        public override Span<string> GetSpan() => (++Reads == 1) == grow ? shortItems : longItems;
        public override MemoryHandle Pin(int elementIndex = 0) => throw new NotSupportedException();
        public override void Unpin() { }
        protected override void Dispose(bool disposing) { }
    }
}
