// Independent removal probe for the PRE-view-stage core cdea9156d. No product frame API.
// From an x64 developer prompt in that build folder with its DXC DLLs:
// cl /EHsc /O2 /I<parent-include> path\to\warp_loss_test.cpp sa2_interop.lib dxgi.lib user32.lib
// Run warp_loss_test.exe in its own process. The probe can crash inside WARP.
#include "sa2_interop.h"
#include <windows.h>
#include <d3d12.h>
#include <dxgi1_6.h>
#include <wrl/client.h>
#include <cstdio>
using Microsoft::WRL::ComPtr;

static void check(HRESULT hr) { if (hr != 0) { std::fprintf(stderr, "error %08lx\n", hr); ExitProcess(2); } }
int main() {
    SetUnhandledExceptionFilter([](EXCEPTION_POINTERS* e) -> LONG {
        MEMORY_BASIC_INFORMATION mem{};
        wchar_t name[MAX_PATH]{};
        VirtualQuery(e->ExceptionRecord->ExceptionAddress, &mem, sizeof(mem));
        GetModuleFileNameW(static_cast<HMODULE>(mem.AllocationBase), name, MAX_PATH);
        const auto slash = wcsrchr(name, L'\\');
        std::fprintf(stderr, "exception %08lx in %ls\n", e->ExceptionRecord->ExceptionCode, slash ? slash + 1 : name);
        return EXCEPTION_CONTINUE_SEARCH;
    });
    ComPtr<IDXGIFactory6> factory;
    ComPtr<IDXGIAdapter1> warp;
    check(CreateDXGIFactory2(0, IID_PPV_ARGS(&factory)));
    check(factory->EnumWarpAdapter(IID_PPV_ARGS(&warp)));
    uint64_t luid = 0;
    check(sa2_adapter_luid(reinterpret_cast<uint64_t>(warp.Get()), &luid));
    if (!luid) return 3;
    sa2_config config{sizeof(config), SA2_QUEUE_SAME, SA2_BARRIERS_LEGACY,
        SA2_STATE_ALL_SHADER_RESOURCE, SA2_STATE_ALL_SHADER_RESOURCE, 60000};
    sa2_context* ctx = nullptr;
    check(sa2_create(luid, &config, &ctx));
    HWND hwnd = CreateWindowW(L"STATIC", L"", WS_POPUP, 0, 0, 320, 180, nullptr, nullptr, GetModuleHandleW(nullptr), nullptr);
    check(sa2_surface_attach(ctx, reinterpret_cast<uint64_t>(hwnd), 0, 0, 320, 180));
    sa2_scene_config scene{sizeof(scene), 1, 0, nullptr, SA2_SCENE_NO_VRAM, 1000};
    check(sa2_scene_load(ctx, &scene));
    const char ps[] = "float3 m600_fragment(float class_, float shade, float x, float y, float z, float t) { return float3(x,y,z); }\n";
    uint64_t handle = 0;
    uint32_t size = 0;
    char record[SA2_STAGE_RECORD_BYTES]{};
    check(sa2_stage_compile(ctx, SA2_STAGE_FRAGMENT, ps, sizeof(ps)-1, &handle, record, sizeof(record), &size));
    check(sa2_scene_stages(ctx, 0, handle, 4096, nullptr, 0, nullptr, 0));
    check(sa2_scene_produce(ctx, SA2_TARGET_SURFACE, 1));
    std::fprintf(stderr, "WARP loaded scene submitted\n");
    check(sa2_remove_device(ctx));
    std::fprintf(stderr, "RemoveDevice returned\n");
    check(sa2_recover(ctx, record, sizeof(record), &size));
    std::fprintf(stderr, "recovered\n");
    Sleep(1500);
    check(sa2_drain(ctx, 60000));
    check(sa2_scene_unload(ctx));
    check(sa2_surface_detach(ctx));
    check(sa2_detach(ctx));
    DestroyWindow(hwnd);
}
