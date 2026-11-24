@echo off
setlocal EnableExtensions
title Niffler uninstaller

rem Removes what install-local.bat added: the Firefox registry key and the Niffler folder.
set "HOST_NAME=io.niffler.host"
set "NF_DIR=%LOCALAPPDATA%\Niffler"

echo.
echo   This removes Niffler:
echo     - the Firefox link (registry key under HKCU\Software\Mozilla\NativeMessagingHosts)
echo     - the folder "%NF_DIR%" with niffler.exe, gallery-dl, your download history and the list of what was downloaded
echo   The files you downloaded are not touched.
echo.
choice /c YN /m "Continue"
if errorlevel 2 exit /b 0

tasklist /FI "IMAGENAME eq niffler.exe" /NH 2>nul | find /I "niffler.exe" >nul && goto :running

reg delete "HKCU\Software\Mozilla\NativeMessagingHosts\%HOST_NAME%" /f >nul 2>nul
rmdir /s /q "%NF_DIR%" 2>nul
if exist "%NF_DIR%" goto :left

if exist "%APPDATA%\Niffler" (
    echo.
    echo   Your settings file is kept in "%APPDATA%\Niffler".
    choice /c YN /m "Delete that too"
    if not errorlevel 2 rmdir /s /q "%APPDATA%\Niffler" 2>nul
)

echo.
echo   Done. Last step: remove the Niffler add-on in Firefox (about:addons).
echo.
pause
exit /b 0

:running
echo.
echo   niffler.exe is running right now. Wait for downloads to finish, then try again.
echo.
pause
exit /b 1

:left
echo.
echo   Some files could not be deleted, probably because a program is using them.
echo   Close Firefox and delete the folder "%NF_DIR%" by hand.
echo.
pause
exit /b 1
