"""The gate's run conditions for ADR-D02's PresentMon route (R5 section 4, item 3). Standard library only.

R5 (docs/architecture/1.0/renderer/ADR-R01-R5-jumble-rows.md, section 4) asks every gate rerun to record: the power
source and mode, the discrete GPU, the driver version, the resolution, the refresh rate, vertical sync, frame
generation off, and the overclock state with a clock log. tools/perf/d02/presentmon_run.py collects them with this
module around each run; tools/perf/d02/presentmon_gate.py judges them. Read-only throughout: nothing here changes a
power, display, driver or clock setting (the pre-sitting checklist on docs/progress/1.0/adr-d02-gate-results.md:
the overclock is never changed, only recorded).

- Power: GetSystemPowerStatus (the AC line), the active power scheme (PowerGetActiveScheme) and the power mode overlay
  (PowerGetEffectiveOverlayScheme), as GUIDs with the names Windows documents for them.
- Display: EnumDisplaySettingsW's current mode of the primary display (width, height, refresh rate).
- GPUs: DXGI's adapters (CreateDXGIFactory1, EnumAdapters1, GetDesc1: name, vendor, dedicated memory, LUID). The
  discrete GPU is the hardware adapter with the most dedicated video memory; the run confirms it when the shell's own
  dedicated GPU memory (gate_d02.GpuMemory's samples, which name the adapter's LUID) sits on that adapter.
- Driver: nvidia-smi's `name` and `driver_version` (the NVIDIA driver's own tool, not an install).
- Clock log: nvidia-smi in its loop mode, one row every 5 s for the whole run, into a CSV; `summarize_clocks` reads it.
  STOCK_MEMORY_MHZ holds each gate machine's maximum memory clock with the overclock off: 8001 MHz on the owner's RTX
  4070 Laptop GPU (R5 section 2; the wiki's owner-sitting-2026-11-28 results) and 11501 MHz on the RTX 4080 SUPER
  (nvidia-smi on 24 December 2026; NVIDIA's 23 Gbps memory is 11500 MHz). A reading above it contradicts an "overclock
  off" declaration. A GPU that is not listed has no stock value, so its run is refused until one is recorded here.
- Vertical sync is read from the capture itself (PresentMon's SyncInterval of the core's swap chain), and frame
  generation is declared (the product has no frame generation path; a driver override is the owner's to rule out).
- GPU driver events: the System log's nvlddmkm 14 and 153 and Display 4101, and Windows Error Reporting's
  LiveKernelEvent reports in the Application log, since a given time (wevtutil, read-only). The sitting stops at the
  first one.

The collectors run only on Windows and never raise: a collector that cannot answer returns {"error": text}, and the
judge then refuses the run as gate evidence.
"""
from __future__ import annotations

import csv
import io
import os
import re
import shutil
import subprocess
import sys
from datetime import datetime, timezone
from pathlib import Path
from xml.etree import ElementTree

STOCK_MEMORY_MHZ = {'NVIDIA GeForce RTX 4070 Laptop GPU': 8001, 'NVIDIA GeForce RTX 4080 SUPER': 11501}
CLOCK_PERIOD_MS = 5000
# The share of a GPU's samples that must hold a memory clock reading; below it the log cannot rule out an overclock.
CLOCK_COVERAGE = 0.9
CREATE_NO_WINDOW = 0x08000000
# nvidia-smi --help-query-gpu names; the order is the clock log's column order.
CLOCK_QUERY = ('timestamp', 'name', 'driver_version', 'pstate', 'clocks.current.graphics', 'clocks.current.memory',
               'clocks.max.graphics', 'clocks.max.memory', 'utilization.gpu', 'power.draw', 'temperature.gpu')
DRIVER_QUERY = ('name', 'driver_version', 'pci.bus_id', 'memory.total')
# Windows' documented power scheme and power-mode overlay GUIDs (powercfg; "Customize the Windows performance power
# slider").
SCHEMES = {'381b4222-f694-41f0-9685-ff5bb260df2e': 'balanced',
           '8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c': 'high performance',
           'a1841308-3541-4fab-bc81-f71556f20b4a': 'power saver',
           'e9a42b02-d5df-448d-aa00-03f14749eb61': 'ultimate performance'}
OVERLAYS = {'961cc777-2547-4f9d-8174-7d86181b8a7a': 'best power efficiency',
            '00000000-0000-0000-0000-000000000000': 'balanced',
            '3af9b8d9-7c97-431d-ad78-34a8bfea439f': 'better performance',
            'ded574b5-45a0-4f42-8737-46345c09c238': 'best performance'}
AC_LINE = {0: 'battery', 1: 'mains'}
DXGI_ERROR_NOT_FOUND = 0x887A0002
DXGI_ADAPTER_FLAG_SOFTWARE = 2
IID_IDXGIFACTORY1 = '770aae78-f26f-4dba-a829-253c83d1b387'
# The events that stop a sitting: (log, provider, event ids, text that must appear or None).
GPU_EVENTS = (('System', 'nvlddmkm', (14, 153), None),
              ('System', 'Display', (4101,), None),
              ('Application', 'Windows Error Reporting', (1001,), 'LiveKernelEvent'))


def utc_now():
    return datetime.now(timezone.utc).strftime('%Y-%m-%dT%H:%M:%S.%fZ')[:-4] + 'Z'


def _guid_text(guid):
    data4 = bytes(guid.Data4)
    return (f'{guid.Data1:08x}-{guid.Data2:04x}-{guid.Data3:04x}-{data4[:2].hex()}-{data4[2:].hex()}')


def _structures():
    """The ctypes structures this module reads (sizes checked by the tests, without any call)."""
    import ctypes
    from ctypes import wintypes

    class Guid(ctypes.Structure):
        _fields_ = [('Data1', ctypes.c_uint32), ('Data2', ctypes.c_uint16), ('Data3', ctypes.c_uint16),
                    ('Data4', ctypes.c_ubyte * 8)]

    class PowerStatus(ctypes.Structure):
        _fields_ = [('ACLineStatus', ctypes.c_ubyte), ('BatteryFlag', ctypes.c_ubyte),
                    ('BatteryLifePercent', ctypes.c_ubyte), ('SystemStatusFlag', ctypes.c_ubyte),
                    ('BatteryLifeTime', ctypes.c_uint32), ('BatteryFullLifeTime', ctypes.c_uint32)]

    class DevMode(ctypes.Structure):
        _fields_ = [('dmDeviceName', ctypes.c_wchar * 32), ('dmSpecVersion', ctypes.c_uint16),
                    ('dmDriverVersion', ctypes.c_uint16), ('dmSize', ctypes.c_uint16),
                    ('dmDriverExtra', ctypes.c_uint16), ('dmFields', ctypes.c_uint32),
                    ('dmPositionX', ctypes.c_int32), ('dmPositionY', ctypes.c_int32),
                    ('dmDisplayOrientation', ctypes.c_uint32), ('dmDisplayFixedOutput', ctypes.c_uint32),
                    ('dmColor', ctypes.c_int16), ('dmDuplex', ctypes.c_int16), ('dmYResolution', ctypes.c_int16),
                    ('dmTTOption', ctypes.c_int16), ('dmCollate', ctypes.c_int16),
                    ('dmFormName', ctypes.c_wchar * 32), ('dmLogPixels', ctypes.c_uint16),
                    ('dmBitsPerPel', ctypes.c_uint32), ('dmPelsWidth', ctypes.c_uint32),
                    ('dmPelsHeight', ctypes.c_uint32), ('dmDisplayFlags', ctypes.c_uint32),
                    ('dmDisplayFrequency', ctypes.c_uint32), ('dmICMMethod', ctypes.c_uint32),
                    ('dmICMIntent', ctypes.c_uint32), ('dmMediaType', ctypes.c_uint32),
                    ('dmDitherType', ctypes.c_uint32), ('dmReserved1', ctypes.c_uint32),
                    ('dmReserved2', ctypes.c_uint32), ('dmPanningWidth', ctypes.c_uint32),
                    ('dmPanningHeight', ctypes.c_uint32)]

    class Luid(ctypes.Structure):
        _fields_ = [('LowPart', wintypes.DWORD), ('HighPart', wintypes.LONG)]

    class AdapterDesc1(ctypes.Structure):
        _fields_ = [('Description', ctypes.c_wchar * 128), ('VendorId', ctypes.c_uint32),
                    ('DeviceId', ctypes.c_uint32), ('SubSysId', ctypes.c_uint32), ('Revision', ctypes.c_uint32),
                    ('DedicatedVideoMemory', ctypes.c_size_t), ('DedicatedSystemMemory', ctypes.c_size_t),
                    ('SharedSystemMemory', ctypes.c_size_t), ('AdapterLuid', Luid), ('Flags', ctypes.c_uint32)]

    return {'Guid': Guid, 'PowerStatus': PowerStatus, 'DevMode': DevMode, 'Luid': Luid, 'AdapterDesc1': AdapterDesc1}


def _windows_only():
    if os.name != 'nt':
        raise OSError('Windows only')


def _guarded(collect):
    try:
        _windows_only()
        return collect()
    except (OSError, AttributeError, ValueError) as error:
        return {'error': f'{type(error).__name__}: {error}'}


def power():
    """The AC line, the battery charge, the active power scheme and the power-mode overlay."""
    def collect():
        import ctypes
        kinds = _structures()
        status = kinds['PowerStatus']()
        if not ctypes.WinDLL('kernel32').GetSystemPowerStatus(ctypes.byref(status)):
            raise OSError('GetSystemPowerStatus did not answer')
        result = {'source': AC_LINE.get(status.ACLineStatus, 'unknown'),
                  'battery_percent': None if status.BatteryLifePercent == 255 else status.BatteryLifePercent}
        powrprof = ctypes.WinDLL('powrprof')
        scheme = ctypes.POINTER(kinds['Guid'])()
        if powrprof.PowerGetActiveScheme(None, ctypes.byref(scheme)) == 0 and scheme:
            text = _guid_text(scheme.contents)
            ctypes.WinDLL('kernel32').LocalFree(scheme)
            result['scheme'] = {'guid': text, 'name': SCHEMES.get(text)}
        overlay = kinds['Guid']()
        getter = getattr(powrprof, 'PowerGetEffectiveOverlayScheme', None)
        if getter is not None and getter(ctypes.byref(overlay)) == 0:
            text = _guid_text(overlay)
            result['mode'] = {'guid': text, 'name': OVERLAYS.get(text)}
        return result
    return _guarded(collect)


def display():
    """The primary display's current mode: width, height, refresh rate (Hz) and bits per pixel."""
    def collect():
        import ctypes
        mode = _structures()['DevMode']()
        mode.dmSize = ctypes.sizeof(mode)
        user32 = ctypes.WinDLL('user32')
        if not user32.EnumDisplaySettingsW(None, ctypes.c_uint32(0xFFFFFFFF), ctypes.byref(mode)):
            raise OSError('EnumDisplaySettingsW did not answer')
        return {'width': mode.dmPelsWidth, 'height': mode.dmPelsHeight, 'refresh_hz': mode.dmDisplayFrequency,
                'bits_per_pixel': mode.dmBitsPerPel}
    return _guarded(collect)


def luid_text(high, low):
    """A LUID as gate_d02.GpuMemory's samples name it (the PDH instance's `luid_0x<high>_0x<low>`)."""
    return f'0x{high & 0xFFFFFFFF:08X}_0x{low & 0xFFFFFFFF:08X}'


def adapters():
    """DXGI's adapters: name, vendor and device ids, dedicated video memory, LUID and whether it is a software one."""
    def collect():
        import ctypes
        import uuid
        kinds = _structures()
        iid = kinds['Guid']()
        ctypes.memmove(ctypes.byref(iid), uuid.UUID(IID_IDXGIFACTORY1).bytes_le, 16)
        factory = ctypes.c_void_p()
        dxgi = ctypes.WinDLL('dxgi')
        dxgi.CreateDXGIFactory1.restype = ctypes.c_long
        status = dxgi.CreateDXGIFactory1(ctypes.byref(iid), ctypes.byref(factory))
        if status != 0:
            raise OSError(f'CreateDXGIFactory1 answered 0x{status & 0xFFFFFFFF:08X}')

        def method(obj, index, *argtypes):
            table = ctypes.cast(obj, ctypes.POINTER(ctypes.POINTER(ctypes.c_void_p))).contents
            return ctypes.WINFUNCTYPE(ctypes.c_long, ctypes.c_void_p, *argtypes)(table[index])

        found = []
        try:
            index = 0
            while index < 16:
                adapter = ctypes.c_void_p()
                # IDXGIFactory1::EnumAdapters1 is slot 12 (IUnknown 0-2, IDXGIObject 3-6, IDXGIFactory 7-11).
                status = method(factory, 12, ctypes.c_uint, ctypes.c_void_p)(factory, index, ctypes.byref(adapter))
                if status & 0xFFFFFFFF == DXGI_ERROR_NOT_FOUND:
                    break
                if status != 0:
                    raise OSError(f'EnumAdapters1 answered 0x{status & 0xFFFFFFFF:08X}')
                try:
                    desc = kinds['AdapterDesc1']()
                    # IDXGIAdapter1::GetDesc1 is slot 10 (IUnknown 0-2, IDXGIObject 3-6, IDXGIAdapter 7-9).
                    if method(adapter, 10, ctypes.c_void_p)(adapter, ctypes.byref(desc)) == 0:
                        found.append({'name': desc.Description, 'vendor_id': f'0x{desc.VendorId:04X}',
                                      'device_id': f'0x{desc.DeviceId:04X}',
                                      'dedicated_video_memory': int(desc.DedicatedVideoMemory),
                                      'luid': luid_text(desc.AdapterLuid.HighPart, desc.AdapterLuid.LowPart),
                                      'software': bool(desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE)})
                finally:
                    method(adapter, 2)(adapter)
                index += 1
        finally:
            method(factory, 2)(factory)
        return {'adapters': found}
    return _guarded(collect)


def discrete_adapter(listed):
    """The hardware adapter with the most dedicated video memory, or None."""
    hardware = [entry for entry in listed or () if isinstance(entry, dict) and not entry.get('software')
                and isinstance(entry.get('dedicated_video_memory'), int)]
    return max(hardware, key=lambda entry: entry['dedicated_video_memory']) if hardware else None


def nvidia_smi(which=shutil.which, environ=None):
    """nvidia-smi's path: on PATH, else the driver's copy in System32; None when absent."""
    found = which('nvidia-smi')
    if found:
        return Path(found)
    environ = os.environ if environ is None else environ
    system = Path(environ.get('SystemRoot', r'C:\Windows')) / 'System32' / 'nvidia-smi.exe'
    return system if system.is_file() else None


def driver(executable, run=subprocess.run):
    """The NVIDIA GPUs' names and driver versions, from one nvidia-smi query."""
    if executable is None:
        return {'error': 'nvidia-smi is missing'}
    try:
        completed = run([str(executable), '--query-gpu=' + ','.join(DRIVER_QUERY), '--format=csv,noheader,nounits'],
                        capture_output=True, text=True, timeout=30, check=False,
                        creationflags=CREATE_NO_WINDOW if os.name == 'nt' else 0)
    except (OSError, subprocess.SubprocessError) as error:
        return {'error': f'{type(error).__name__}: {error}'}
    if completed.returncode != 0:
        return {'error': f'nvidia-smi exited {completed.returncode}'}
    gpus = []
    for row in csv.reader(io.StringIO(completed.stdout)):
        if len(row) == len(DRIVER_QUERY):
            gpus.append(dict(zip(('name', 'driver_version', 'pci_bus_id', 'memory_total_mib'),
                                 (value.strip() for value in row))))
    return {'gpus': gpus} if gpus else {'error': 'nvidia-smi listed no GPU'}


def clock_command(executable, period_ms=CLOCK_PERIOD_MS):
    """nvidia-smi's loop mode, one CSV row every `period_ms`, on its standard output. Never its `-f`: it holds the rows
    of that file back, and stop() ends the process, so they are lost (27 December 2026, RTX 4080 SUPER, driver 610.88:
    `-f` left 0 bytes after 20 s, the standard output every row)."""
    return [str(executable), '--query-gpu=' + ','.join(CLOCK_QUERY), '--format=csv,nounits', '-lms', str(period_ms)]


class ClockLog:
    """The clock log of one run: nvidia-smi's loop runs without a window from start() to stop()."""

    def __init__(self, executable, output, popen=subprocess.Popen, period_ms=CLOCK_PERIOD_MS):
        self.command = clock_command(executable, period_ms) if executable is not None else None
        self.output, self._popen, self.process, self.error = Path(output), popen, None, None

    def start(self):
        if self.command is None:
            self.error = 'nvidia-smi is missing'
            return False
        try:
            with self.output.open('wb') as stream:  # the child keeps its own handle
                self.process = self._popen(self.command, stdin=subprocess.DEVNULL, stdout=stream,
                                           stderr=subprocess.DEVNULL,
                                           creationflags=CREATE_NO_WINDOW if os.name == 'nt' else 0)
        except OSError as error:
            self.error = f'{type(error).__name__}: {error}'
            return False
        return True

    def stop(self):
        if self.process is None:
            return
        if self.process.poll() is None:
            self.process.terminate()
            try:
                self.process.wait(15)
            except subprocess.TimeoutExpired:
                self.process.kill()


def _number(text):
    text = (text or '').strip()
    try:
        value = float(text)
    except ValueError:
        return None
    return value if value == value and value not in (float('inf'), float('-inf')) else None


def read_clocks(path):
    """The clock log's rows as dicts keyed by CLOCK_QUERY; header rows (repeated or not) are skipped."""
    rows = []
    try:
        with Path(path).open(encoding='utf-8-sig', newline='') as stream:
            for row in csv.reader(stream):
                if not row or row[0].strip().lower().startswith('timestamp'):
                    continue
                if len(row) != len(CLOCK_QUERY):
                    continue
                rows.append(dict(zip(CLOCK_QUERY, (value.strip() for value in row))))
    except (OSError, UnicodeError, csv.Error):
        return None
    return rows


def summarize_clocks(path, stock_memory_mhz=STOCK_MEMORY_MHZ):
    """The clock log's summary: samples, time span, peak and maximum clocks, and whether any memory clock reading (or
    the maximum-memory-clock column) is above the stock maximum of the GPU its row names. `stock_unknown` lists the
    GPUs without a stock value; the judge refuses such a run."""
    rows = read_clocks(path)
    if rows is None:
        return {'samples': 0, 'error': 'the clock log is missing or unreadable'}
    if not rows:
        return {'samples': 0, 'error': 'the clock log has no rows'}

    def peak(field):
        values = [value for value in (_number(row[field]) for row in rows) if value is not None]
        return max(values) if values else None

    memory, memory_max = peak('clocks.current.memory'), peak('clocks.max.memory')
    names = sorted({row['name'] for row in rows})
    own = {name: [row for row in rows if row['name'] == name] for name in names}
    missing = [name for name in names if any(
        sum((_number(row[field]) or 0) > 0 for row in own[name]) < CLOCK_COVERAGE * len(own[name])
        for field in ('clocks.current.memory', 'clocks.max.memory'))]
    above = any(value is not None and value > stock_memory_mhz[row['name']]
                for row in rows if row['name'] in stock_memory_mhz
                for value in (_number(row['clocks.current.memory']), _number(row['clocks.max.memory'])))
    return {'samples': len(rows), 'first': rows[0]['timestamp'], 'last': rows[-1]['timestamp'],
            'names': names, 'drivers': sorted({row['driver_version'] for row in rows}),
            'memory_clock_peak_mhz': memory, 'memory_clock_max_mhz': memory_max,
            'memory_unrecorded': missing,
            'graphics_clock_peak_mhz': peak('clocks.current.graphics'),
            'graphics_clock_max_mhz': peak('clocks.max.graphics'),
            'p0_samples': sum(1 for row in rows if row['pstate'] == 'P0'),
            'power_peak_w': peak('power.draw'), 'temperature_peak_c': peak('temperature.gpu'),
            'stock_memory_mhz': {name: stock_memory_mhz[name] for name in names if name in stock_memory_mhz},
            'stock_unknown': [name for name in names if name not in stock_memory_mhz], 'above_stock': above}


def event_query(provider, ids, since):
    """wevtutil's XPath for `provider`'s events with one of `ids` created at or after `since` (UTC, ISO 8601)."""
    if not re.fullmatch(r'\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d(\.\d+)?Z', since):
        raise ValueError('since must be a UTC time such as 2026-11-30T19:48:00Z')
    if not re.fullmatch(r'[A-Za-z0-9 ._-]+', provider) or not all(type(i) is int for i in ids):
        raise ValueError('bad provider or event id')
    chosen = ' or '.join(f'EventID={event}' for event in ids)
    return f"*[System[Provider[@Name='{provider}'] and ({chosen}) and TimeCreated[@SystemTime>='{since}']]]"


def parse_events(text, log, must_contain=None):
    """wevtutil's /f:text output as events: {log, provider, id, time}; with `must_contain`, only events whose text
    holds it. The text form names its fields in the display language (a German Windows writes `Ereignis-ID`), so
    gpu_events reads the XML form (parse_events_xml); this reader stays for English text only."""
    found = []
    for block in re.split(r'(?m)^Event\[\d+\]:\s*$', text or ''):
        if not block.strip():
            continue
        fields = dict(re.findall(r'(?m)^\s*(Source|Date|Event ID):\s*(.*?)\s*$', block))
        if 'Event ID' not in fields:
            continue
        if must_contain is not None and must_contain not in block:
            continue
        found.append({'log': log, 'provider': fields.get('Source', ''), 'id': int(fields['Event ID'])
                      if fields['Event ID'].isdigit() else fields['Event ID'], 'time': fields.get('Date', '')})
    return found


def parse_events_xml(text, log, must_contain=None):
    """wevtutil's /f:xml output (<Event> elements one after another, no root) as events: {log, provider, id, time};
    with `must_contain`, only events whose XML holds it. The same in every display language (the fix round's read,
    R-G5). Output that is not whole events raises ValueError."""
    found = []
    body = (text or '').strip()
    if not body:
        return found
    try:
        root = ElementTree.fromstring('<Events>' + body + '</Events>')
    except ElementTree.ParseError as error:
        raise ValueError(f'unreadable wevtutil XML: {error}') from None
    for event in root:
        if event.tag.rsplit('}', 1)[-1] != 'Event':
            raise ValueError(f'unreadable wevtutil XML: a {event.tag} element')
        system = next((child for child in event if child.tag.rsplit('}', 1)[-1] == 'System'), None)
        fields = {child.tag.rsplit('}', 1)[-1]: child for child in (system if system is not None else [])}
        if 'EventID' not in fields:
            raise ValueError('unreadable wevtutil XML: an event without an EventID')
        if must_contain is not None and must_contain not in ElementTree.tostring(event, encoding='unicode'):
            continue
        number = (fields['EventID'].text or '').strip()
        found.append({'log': log, 'provider': fields['Provider'].get('Name', '') if 'Provider' in fields else '',
                      'id': int(number) if number.isdigit() else number,
                      'time': fields['TimeCreated'].get('SystemTime', '') if 'TimeCreated' in fields else ''})
    return found


def gpu_events(since, run=subprocess.run):
    """The GPU driver events (GPU_EVENTS) created at or after `since`: (events, problems reading the logs). The XML
    form is read, whatever the display language; output that cannot be read is a problem, never a clean log."""
    events, problems = [], []
    for log, provider, ids, text in GPU_EVENTS:
        command = ['wevtutil', 'qe', log, '/q:' + event_query(provider, ids, since), '/f:xml', '/c:50']
        try:
            completed = run(command, capture_output=True, text=True, timeout=60, check=False,
                            creationflags=CREATE_NO_WINDOW if os.name == 'nt' else 0)
        except (OSError, subprocess.SubprocessError) as error:
            problems.append(f'{log}/{provider}: {type(error).__name__}: {error}')
            continue
        if completed.returncode != 0:
            problems.append(f'{log}/{provider}: wevtutil exited {completed.returncode}')
            continue
        try:
            events.extend(parse_events_xml(completed.stdout, log, text))
        except ValueError as error:
            problems.append(f'{log}/{provider}: {error}')
    return events, problems


def moment():
    """The conditions that can change during a run: the time and the power."""
    return {'utc': utc_now(), 'power': power()}


def snapshot(smi=None, which=shutil.which):
    """Everything recorded at a run's start: the moment, the display mode, DXGI's adapters and the NVIDIA driver."""
    smi = nvidia_smi(which) if smi is None else smi
    return {**moment(), 'display': display(), 'gpu': adapters(), 'driver': driver(smi),
            'platform': {'system': sys.platform}}
