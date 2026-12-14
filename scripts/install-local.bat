@echo off
setlocal EnableExtensions
title Niffler installer (local)

rem =====================================================================
rem  Niffler installer for Windows, LOCAL version. A plain script: read it first.
rem
rem  niffler.exe is NOT downloaded: it is taken from the folder this script is in.
rem  If gallery-dl.exe or ffmpeg.exe is in that folder too, it is used instead of being downloaded.
rem
rem  What it does, in order:
rem    1. Copies niffler.exe from this folder into  %LOCALAPPDATA%\Niffler
rem    2. Puts gallery-dl.exe and ffmpeg.exe into  %LOCALAPPDATA%\Niffler\bin  (copied from this
rem       folder, or downloaded if missing: gallery-dl from the gallery-dl project's build
rem       repository, checked against a fixed SHA-256 checksum; ffmpeg, which is only needed to
rem       turn Pixiv ugoira into a video or an animated image, as the latest build, without a checksum)
rem    3. Tells Firefox where niffler.exe is: one registry key under
rem       HKEY_CURRENT_USER plus a small .json file next to the exe.
rem  No admin rights needed. Nothing else on your PC is changed.
rem  uninstall.bat removes all of it. Run this script again to update niffler.exe.
rem  To update gallery-dl: delete  %LOCALAPPDATA%\Niffler\bin\gallery-dl.exe  and run this again.
rem =====================================================================

rem ---- the only things that may need editing ----
set "EXT_ID=niffler@niffler-yamakoira"
set "HOST_NAME=io.niffler.host"
set "GDL_VERSION=2026.11.23"
set "GDL_URL=https://github.com/gdl-org/builds/releases/download/2026.11.23/gallery-dl_windows.exe"
set "GDL_SHA256=af774766da8a5c4da34c6b094c74a38636995cadf8941d40e792d4f50d9d0ef5"
set "FFMPEG_URL=https://github.com/yt-dlp/FFmpeg-Builds/releases/latest/download/ffmpeg-master-latest-win64-gpl.zip"
set "NF_DIR=%LOCALAPPDATA%\Niffler"

cd /d "%~dp0"
set "HERE=%~dp0"

echo.
echo   Niffler installer (local)
echo   -------------------------
echo   Install folder : "%NF_DIR%"
echo   niffler.exe    : copied from "%HERE%"
echo   gallery-dl     : %GDL_VERSION%, checked against a fixed checksum
echo   ffmpeg         : latest build, for Pixiv ugoira only
echo   Firefox link   : registry key HKCU\Software\Mozilla\NativeMessagingHosts\%HOST_NAME%
echo.
echo   Press any key to install, or close this window to cancel.
pause >nul
echo.

if not exist "%HERE%niffler.exe" goto :noexe

rem a dev build would register fine but never work with the real add-on
set "BUILDLINE="
for /f "delims=" %%L in ('niffler.exe version') do set "BUILDLINE=%%L"
echo "%BUILDLINE%" | find "(release)" >nul || goto :notrelease

tasklist /FI "IMAGENAME eq niffler.exe" /NH 2>nul | find /I "niffler.exe" >nul && goto :running

mkdir "%NF_DIR%\bin" 2>nul
if not exist "%NF_DIR%\bin" goto :fail

rem ---- 1. niffler.exe (copied next to the old one, then swapped in) ----
echo [1/3] Copying niffler.exe ...
copy /y "%HERE%niffler.exe" "%NF_DIR%\niffler.exe.new" >nul
if errorlevel 1 goto :fail
move /y "%NF_DIR%\niffler.exe.new" "%NF_DIR%\niffler.exe" >nul
if errorlevel 1 goto :running

rem ---- 2. gallery-dl.exe: copied from this folder if present, else downloaded and verified ----
echo [2/3] Installing gallery-dl and ffmpeg ...
if not exist "%HERE%gallery-dl.exe" goto :gdl_notlocal
copy /y "%HERE%gallery-dl.exe" "%NF_DIR%\bin\gallery-dl.exe" >nul
if errorlevel 1 (echo       gallery-dl.exe : COPY FAILED, is it running or blocked by antivirus?) else (echo       gallery-dl.exe : copied from this folder)
:gdl_notlocal

if exist "%NF_DIR%\bin\gallery-dl.exe" goto :have_gdl
where curl.exe >nul 2>nul || goto :nocurl
echo       Downloading gallery-dl %GDL_VERSION%, about 23 MB ...
curl.exe -L -f --retry 2 --progress-bar -o "%NF_DIR%\bin\gallery-dl.exe.part" "%GDL_URL%"
if errorlevel 1 goto :dlfail
powershell -NoProfile -Command "if ((Get-FileHash -Algorithm SHA256 -LiteralPath (Join-Path $env:NF_DIR 'bin\gallery-dl.exe.part')).Hash.ToLower() -ne $env:GDL_SHA256) { exit 1 }"
if errorlevel 1 goto :badhash
move /y "%NF_DIR%\bin\gallery-dl.exe.part" "%NF_DIR%\bin\gallery-dl.exe" >nul
if errorlevel 1 goto :fail
:have_gdl

rem ---- gallery-dl must really be there now, and start ----
if not exist "%NF_DIR%\bin\gallery-dl.exe" goto :fail
"%NF_DIR%\bin\gallery-dl.exe" --version >nul 2>nul
if errorlevel 1 goto :gdlfail
echo       OK       gallery-dl.exe

rem ---- ffmpeg.exe: only needed for Pixiv ugoira, so a failure here is a warning, not an error ----
if exist "%HERE%ffmpeg.exe" copy /y "%HERE%ffmpeg.exe" "%NF_DIR%\bin\ffmpeg.exe" >nul
if exist "%NF_DIR%\bin\ffmpeg.exe" goto :ffmpeg_ok
where curl.exe >nul 2>nul || goto :ffmpeg_skip
echo       Downloading ffmpeg, about 100 to 150 MB. This can take a few minutes ...
curl.exe -L -f --retry 2 --progress-bar -o "%NF_DIR%\bin\_ffmpeg.zip" "%FFMPEG_URL%"
if errorlevel 1 goto :ffmpeg_skip
echo       Unpacking ...
rmdir /s /q "%NF_DIR%\bin\_ffmpeg" 2>nul
powershell -NoProfile -Command "Expand-Archive -LiteralPath (Join-Path $env:NF_DIR 'bin\_ffmpeg.zip') -DestinationPath (Join-Path $env:NF_DIR 'bin\_ffmpeg') -Force"
for /r "%NF_DIR%\bin\_ffmpeg" %%F in (ffmpeg.exe) do if exist "%%F" copy /y "%%F" "%NF_DIR%\bin\ffmpeg.exe" >nul
rmdir /s /q "%NF_DIR%\bin\_ffmpeg" 2>nul
del "%NF_DIR%\bin\_ffmpeg.zip" 2>nul
if not exist "%NF_DIR%\bin\ffmpeg.exe" goto :ffmpeg_skip
:ffmpeg_ok
echo       OK       ffmpeg.exe
goto :ffmpeg_done
:ffmpeg_skip
echo       WARNING  ffmpeg.exe could not be installed. Everything works except turning
echo                Pixiv ugoira into a video or an animated image. Put ffmpeg.exe in the same folder as this
echo                script and run the installer again to add it.
del "%NF_DIR%\bin\_ffmpeg.zip" 2>nul
:ffmpeg_done

rem ---- 3. tell Firefox about it ----
echo [3/3] Registering with Firefox ...
powershell -NoProfile -Command "$m = [ordered]@{ name=$env:HOST_NAME; description='Niffler native host'; path=(Join-Path $env:NF_DIR 'niffler.exe'); type='stdio'; allowed_extensions=@($env:EXT_ID, 'yarn@yile-yamakoira') }; $out = Join-Path $env:NF_DIR ($env:HOST_NAME + '.json'); [IO.File]::WriteAllText($out, ($m | ConvertTo-Json), (New-Object Text.UTF8Encoding $false))"
if errorlevel 1 goto :fail
reg add "HKCU\Software\Mozilla\NativeMessagingHosts\%HOST_NAME%" /ve /t REG_SZ /d "%NF_DIR%\%HOST_NAME%.json" /f >nul
if errorlevel 1 goto :fail

rem ---- check that the installed exe starts (also creates your settings file) ----
"%NF_DIR%\niffler.exe" settings
if errorlevel 1 goto :exefail

echo.
echo   Niffler is installed.
echo   Last step: add the Niffler add-on to Firefox.
echo   A signed add-on file: drag it into a Firefox window.
echo   Unsigned, for trying it out: in Firefox open about:debugging#/runtime/this-firefox,
echo   choose Load Temporary Add-on and pick extension\manifest.json from the project.
echo.
pause
exit /b 0

:noexe
echo   niffler.exe was not found next to this script.
echo   Put niffler.exe in the same folder as install-local.bat and run it again.
goto :end

:notrelease
echo.
echo   This niffler.exe is not a release build, or it would not start. It says:
echo   Build says: %BUILDLINE%
echo   Use the niffler.exe made by make-release.bat. If it would not start at all,
echo   check your antivirus quarantine list.
goto :end

:running
echo   niffler.exe is running right now, probably a download in progress.
echo   Wait for it to finish (or close Firefox), then run this installer again.
goto :end

:nocurl
echo   curl.exe was not found. It comes with Windows 10 version 1803 and Windows 11.
echo   Put gallery-dl.exe in the same folder as this script instead.
goto :end

:dlfail
echo.
echo   The download failed. Check your internet connection and try again.
echo   Or put gallery-dl.exe in the same folder as this script.
del "%NF_DIR%\bin\gallery-dl.exe.part" 2>nul
goto :end

:badhash
echo.
echo   The downloaded gallery-dl.exe does not match the expected checksum, so it was NOT installed.
echo   Try again; if it keeps happening, put your own gallery-dl.exe in the same folder as this script.
del "%NF_DIR%\bin\gallery-dl.exe.part" 2>nul
goto :end

:gdlfail
echo.
echo   gallery-dl.exe was installed but would not start. Antivirus software sometimes
echo   blocks new programs: check its quarantine list, then run this installer again.
goto :end

:exefail
echo.
echo   niffler.exe was installed but would not start. Antivirus software sometimes
echo   blocks new programs: check its quarantine list, then run this installer again.
goto :end

:fail
echo.
echo   Something went wrong, see the messages above.

:end
echo.
pause
exit /b 1
