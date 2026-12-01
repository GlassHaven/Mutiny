/* Windowless GUI launcher (`mutinyw.exe`) for Windows Start Menu and Desktop
 * shortcuts. Resolves `mutiny.exe` beside itself and launches it with
 * CREATE_NO_WINDOW so opening Mutiny from Explorer never flashes a console box,
 * while `mutiny.exe` itself stays a standard console binary for `ctl` and `mcp`.
 */
#ifndef UNICODE
#define UNICODE
#endif
#ifndef _UNICODE
#define _UNICODE
#endif
#include <windows.h>
#include <wchar.h>

int WINAPI wWinMain(HINSTANCE hInstance, HINSTANCE hPrevInstance, PWSTR lpCmdLine, int nCmdShow) {
    (void)hInstance;
    (void)hPrevInstance;
    (void)nCmdShow;

    wchar_t self_path[32768];
    DWORD len = GetModuleFileNameW(NULL, self_path, 32760);
    if (len == 0 || len >= 32760) {
        return 1;
    }
    wchar_t *slash = wcsrchr(self_path, L'\\');
    if (!slash) {
        slash = wcsrchr(self_path, L'/');
    }
    if (slash) {
        *(slash + 1) = L'\0';
    } else {
        self_path[0] = L'\0';
    }

    wchar_t target[32768];
    _snwprintf(target, 32767, L"%smutiny.exe", self_path);
    target[32767] = L'\0';

    wchar_t cmdline[32768];
    if (lpCmdLine && lpCmdLine[0] != L'\0') {
        _snwprintf(cmdline, 32767, L"\"%s\" %s", target, lpCmdLine);
    } else {
        _snwprintf(cmdline, 32767, L"\"%s\"", target);
    }
    cmdline[32767] = L'\0';

    STARTUPINFOW si;
    PROCESS_INFORMATION pi;
    ZeroMemory(&si, sizeof(si));
    ZeroMemory(&pi, sizeof(pi));
    si.cb = sizeof(si);

    if (!CreateProcessW(
            target,
            cmdline,
            NULL,
            NULL,
            FALSE,
            CREATE_NO_WINDOW,
            NULL,
            NULL,
            &si,
            &pi)) {
        return (int)GetLastError();
    }

    CloseHandle(pi.hThread);
    CloseHandle(pi.hProcess);
    return 0;
}
