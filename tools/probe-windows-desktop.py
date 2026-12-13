"""Run the Mail Evidence UI checks on a separate Windows desktop."""

import ctypes as c
import subprocess
import _winapi
from ctypes import wintypes as w


USER = c.WinDLL('user32', use_last_error=True)
CALLBACK = c.WINFUNCTYPE(w.BOOL, w.HWND, w.LPARAM)


def bind(name, result, *args):
    fn = getattr(USER, name)
    fn.restype = result
    fn.argtypes = list(args)
    return fn


create_desktop = bind('CreateDesktopW', w.HANDLE, w.LPCWSTR, w.LPCWSTR, c.c_void_p,
                      w.DWORD, w.DWORD, c.c_void_p)
close_desktop = bind('CloseDesktop', w.BOOL, w.HANDLE)
enum_windows = bind('EnumDesktopWindows', w.BOOL, w.HANDLE, CALLBACK, w.LPARAM)
enum_children = bind('EnumChildWindows', w.BOOL, w.HWND, CALLBACK, w.LPARAM)
get_pid = bind('GetWindowThreadProcessId', w.DWORD, w.HWND, c.POINTER(w.DWORD))
get_class = bind('GetClassNameW', c.c_int, w.HWND, w.LPWSTR, c.c_int)
get_title = bind('GetWindowTextW', c.c_int, w.HWND, w.LPWSTR, c.c_int)
visible = bind('IsWindowVisible', w.BOOL, w.HWND)
post = bind('PostMessageW', w.BOOL, w.HWND, w.UINT, w.WPARAM, w.LPARAM)
get_control_id = bind('GetDlgCtrlID', c.c_int, w.HWND)
kernel = c.WinDLL('kernel32', use_last_error=True)


class Startup(c.Structure):
    _fields_ = [('cb', w.DWORD), ('reserved', w.LPWSTR), ('desktop', w.LPWSTR),
                ('title', w.LPWSTR), ('x', w.DWORD), ('y', w.DWORD), ('x_size', w.DWORD),
                ('y_size', w.DWORD), ('x_chars', w.DWORD), ('y_chars', w.DWORD),
                ('fill', w.DWORD), ('flags', w.DWORD), ('show', w.WORD), ('reserved_size', w.WORD),
                ('reserved_bytes', c.c_void_p), ('stdin', w.HANDLE), ('stdout', w.HANDLE), ('stderr', w.HANDLE)]


class ProcessInfo(c.Structure):
    _fields_ = [('process', w.HANDLE), ('thread', w.HANDLE), ('pid', w.DWORD), ('tid', w.DWORD)]


create_process = kernel.CreateProcessW
create_process.argtypes = [w.LPCWSTR, w.LPWSTR, c.c_void_p, c.c_void_p, w.BOOL, w.DWORD,
                          c.c_void_p, w.LPCWSTR, c.POINTER(Startup), c.POINTER(ProcessInfo)]
create_process.restype = w.BOOL


class DesktopProcess:
    def __init__(self, args, directory, desktop_name):
        info = Startup(cb=c.sizeof(Startup), desktop=desktop_name)
        proc = ProcessInfo()
        command = c.create_unicode_buffer(subprocess.list2cmdline(args))
        if not create_process(args[0], command, None, None, False, 0, None, str(directory), c.byref(info), c.byref(proc)):
            raise c.WinError(c.get_last_error())
        _winapi.CloseHandle(proc.thread)
        self.pid = proc.pid
        self.handle = proc.process

    def poll(self):
        if _winapi.WaitForSingleObject(self.handle, 0) == _winapi.WAIT_TIMEOUT:
            return None
        return _winapi.GetExitCodeProcess(self.handle)

    def close(self):
        if _winapi.WaitForSingleObject(self.handle, 3000) == _winapi.WAIT_TIMEOUT:
            _winapi.TerminateProcess(self.handle, 1)
            _winapi.WaitForSingleObject(self.handle, 3000)
        _winapi.CloseHandle(self.handle)


def props(fn, hwnd):
    buffer = c.create_unicode_buffer(768)
    fn(hwnd, buffer, len(buffer))
    return buffer.value


def get_windows(desktop, pid):
    windows = []

    @CALLBACK
    def collect(hwnd, _):
        owner = w.DWORD()
        get_pid(hwnd, c.byref(owner))
        if owner.value != pid or not visible(hwnd):
            return True
        children = []

        @CALLBACK
        def child(child_hwnd, _):
            if visible(child_hwnd) and len(children) < 100:
                children.append({'handle': child_hwnd, 'control_id': get_control_id(child_hwnd)})
            return True

        enum_children(hwnd, child, 0)
        windows.append({'handle': hwnd, 'class': props(get_class, hwnd),
                        'title': props(get_title, hwnd), 'children': children})
        return True

    enum_windows(desktop, collect, 0)
    return windows
