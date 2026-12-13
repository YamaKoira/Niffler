@echo off
rem =====================================================================
rem  Development build of Niffler.
rem
rem  Builds into dist-dev\ and registers it as a SEPARATE "dev" Niffler: its own
rem  Firefox host name, its own add-on ID, its own settings and history. An
rem  installed Niffler (install-local.bat) keeps working untouched next to it.
rem =====================================================================
setlocal
cd /d "%~dp0"

set "DEV_HOST=io.niffler.host.dev"
set "DEV_EXT_ID=niffler-dev@niffler-yamakoira"
rem the exe is compiled so that it answers to the dev add-on only
set "NIFFLER_EXT_ID=%DEV_EXT_ID%"

echo == Building Niffler dev ==
cargo build --release --target-dir target-dev
if errorlevel 1 goto :fail

if not exist dist-dev mkdir dist-dev
copy /y target-dev\release\niffler.exe dist-dev\niffler.exe >nul
if errorlevel 1 goto :locked

rem ---- gallery-dl and ffmpeg: borrow the installed copies if there are any, download what is still missing ----
mkdir dist-dev\bin 2>nul
for %%T in (gallery-dl.exe ffmpeg.exe) do if not exist "dist-dev\bin\%%T" if exist "%LOCALAPPDATA%\Niffler\bin\%%T" copy /y "%LOCALAPPDATA%\Niffler\bin\%%T" "dist-dev\bin\" >nul
echo == Fetching gallery-dl and ffmpeg, if missing ==
powershell -NoProfile -ExecutionPolicy Bypass -File tools\fetch.ps1 -Bin dist-dev\bin
if errorlevel 1 goto :fail

rem ---- the dev copy keeps its own settings.toml next to the exe ----
if not exist dist-dev\portable.txt echo Niffler dev copy: settings.toml is kept in this folder.> dist-dev\portable.txt
if not exist dist-dev\settings.toml if exist "%APPDATA%\Niffler\settings.toml" copy "%APPDATA%\Niffler\settings.toml" dist-dev\settings.toml >nul

echo == Creating the dev add-on ==
powershell -NoProfile -ExecutionPolicy Bypass -File tools\make-dev-extension.ps1 -Out dist-dev\extension -ExtId %DEV_EXT_ID% -HostName %DEV_HOST%
if errorlevel 1 goto :fail

echo == Registering the dev host with Firefox ==
powershell -NoProfile -Command "$exe = (Resolve-Path 'dist-dev\niffler.exe').Path; $m = [ordered]@{ name=$env:DEV_HOST; description='Niffler native host (dev)'; path=$exe; type='stdio'; allowed_extensions=@($env:DEV_EXT_ID, 'yarn-dev@yile-yamakoira') }; $out = Join-Path $PWD ('dist-dev\' + $env:DEV_HOST + '.json'); [IO.File]::WriteAllText($out, ($m | ConvertTo-Json), (New-Object Text.UTF8Encoding $false))"
if errorlevel 1 goto :fail
reg add "HKCU\Software\Mozilla\NativeMessagingHosts\%DEV_HOST%" /ve /t REG_SZ /d "%~dp0dist-dev\%DEV_HOST%.json" /f >nul
if errorlevel 1 goto :fail

echo.
echo Settings file of the dev copy:
dist-dev\niffler.exe settings
echo.
echo Done. An installed Niffler was not touched.
echo To test: in Firefox open about:debugging#/runtime/this-firefox, choose
echo "Load Temporary Add-on" and pick dist-dev\extension\manifest.json
echo The dev add-on is called "Niffler (dev)" and only talks to dist-dev\niffler.exe.
pause
exit /b 0

:locked
echo.
echo Could not replace dist-dev\niffler.exe - it is probably still running.
echo Wait for downloads to finish (or run: dist-dev\niffler.exe jobs), then try again.
pause
exit /b 1

:fail
echo.
echo Something went wrong - see the messages above.
pause
exit /b 1
