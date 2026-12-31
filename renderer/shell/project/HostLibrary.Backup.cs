using System;
using System.Collections.Generic;
using System.Text;

namespace Magic600.Shell;

/// <summary>
/// K2 package W7, the backup of a solve in a folder and the way back: the declarations of the exports in
/// renderer/bridge/host/src/backup.rs, whose text has every answer. tests/test_renderer_shell.py checks the list against that
/// file. The callers that take a request answer through <see cref="Answer"/>.
/// </summary>
public sealed unsafe partial class HostLibrary
{
    private static readonly IReadOnlyList<string> BackupExports = new string[]
    {
        "m6h_backup_start",
        "m6h_backup_look",
        "m6h_backup_restore",
    };

    /// <summary>
    /// Backs the open solve up into a folder: <paramref name="request"/> is {"folder", "replace"?}. <paramref name="job"/> gets the
    /// number of a job of <see cref="JobSession"/>, or 0 when the row refused, and <see cref="Answer"/> the receipt with the folder.
    /// Whether the folder takes a backup is said by the job, as nothing waits for a drive here.
    /// A job that ends with m6h:backup.holds_texts is a question for the solver, whose yes is "replace": true.
    /// </summary>
    public int BackupStart(IntPtr host, string request, out ulong job) => RequestJob(host, "m6h_backup_start", request, out job);

    /// <summary>
    /// Looks at the backup in a folder and changes nothing: <paramref name="request"/> is {"look", "folder"}. It waits for nothing,
    /// so the window asks again with the same number until the status is no longer pending.
    /// </summary>
    public int BackupLook(IntPtr host, string request) => Request(host, "m6h_backup_look", request);

    /// <summary>
    /// Begins to bring the solve of a backup back as one of its own: <paramref name="request"/> is {"folder", "session"?, "menu"?}.
    /// <paramref name="job"/> gets the number of a job of <see cref="JobOpening"/>, which <see cref="LifecycleTake"/> takes over once
    /// it waits. That is answered KN7:busy.lane_full until the solve has its place, and is asked again in a later frame. The open
    /// solve stays open.
    /// </summary>
    public int BackupRestore(IntPtr host, string request, out ulong job) => RequestJob(host, "m6h_backup_restore", request, out job);

    private int RequestJob(IntPtr host, string export, string request, out ulong job)
    {
        var r = Encoding.UTF8.GetBytes(request);
        job = 0;
        fixed (byte* rb = r)
        fixed (ulong* jb = &job)
        {
            return ((delegate* unmanaged[Cdecl]<IntPtr, byte*, nuint, ulong*, int>)_exports[export])(host, rb, (nuint)r.Length, jb);
        }
    }
}
