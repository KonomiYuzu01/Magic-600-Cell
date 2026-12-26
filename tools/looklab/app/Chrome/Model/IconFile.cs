using System;

namespace Magic600.Chrome;

// The program's icon file: each size in it is drawn for itself.
public static class IconFile
{
    // Where the picture for `size` lies in the file: the smallest that is large enough, or the largest. Null for no icon file.
    public static Range? For(ReadOnlySpan<byte> file, int size)
    {
        if (file.Length < 6 || BitConverter.ToUInt32(file) != 0x10000) return null;
        (int Width, Range Bytes)? best = null;
        for (int at = 6, left = BitConverter.ToUInt16(file[4..]); left > 0 && at + 16 <= file.Length; left--, at += 16)
        {
            int width = file[at] == 0 ? 256 : file[at], length = BitConverter.ToInt32(file[(at + 8)..]), start = BitConverter.ToInt32(file[(at + 12)..]);
            if (start < 0 || length <= 0 || start > file.Length - length) return null;
            if (best is not { } b || (b.Width < size ? width > b.Width : width >= size && width < b.Width)) best = (width, start..(start + length));
        }
        return best?.Bytes;
    }
}
