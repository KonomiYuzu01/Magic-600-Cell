using System.Collections.Generic;

namespace Magic600.Shell;

/// <summary>
/// K2's package P3, the session's services: the declarations of the exports in renderer/bridge/host/src/services.rs.
/// tests/test_renderer_shell.py checks the list against that file.
/// </summary>
public sealed unsafe partial class HostLibrary
{
    private static readonly IReadOnlyList<string> ServicesExports = new string[]
    {
        "m6h_services",
        "m6h_open_folder",
        "m6h_documents",
        "m6h_document",
        "m6h_edit_document_on",
        "m6h_invoke_on",
        "m6h_bind_document_on",
        "m6h_active_module",
        "m6h_views",
    };
}
