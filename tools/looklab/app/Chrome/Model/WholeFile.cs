using System;
using System.IO;
using System.Text;

namespace Magic600.Chrome;

/// <summary>A small file of the window's own that is written whole or not at all: beside its place first and onto the disk, and then in
/// its place. A write that fails throws as the system does. What was there stands then, and nothing beside it.</summary>
public static class WholeFile
{
    public static void Write(string path, string text)
    {
        string part = path + ".part";
        try
        {
            using (var file = new FileStream(part, FileMode.Create, FileAccess.Write, FileShare.None))
            {
                file.Write(Encoding.UTF8.GetBytes(text));
                file.Flush(true);
            }
            File.Move(part, path, overwrite: true);
        }
        catch
        {
            try { File.Delete(part); } catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
            throw;
        }
    }
}
