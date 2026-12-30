@echo off
setlocal
where cl.exe >nul 2>nul && goto compile
for /f "usebackq tokens=*" %%i in (`"%ProgramFiles(x86)%\Microsoft Visual Studio\Installer\vswhere.exe" -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath`) do set "VSROOT=%%i"
if not defined VSROOT exit /b 1
call "%VSROOT%\VC\Auxiliary\Build\vcvars64.bat" >nul
if errorlevel 1 exit /b 1
:compile
cl.exe /nologo /c /std:c++17 /EHsc /utf-8 /MD /O2 /DUNICODE /D_UNICODE src\Selection.cpp /Fo"%OUT_DIR%\Selection.obj"
exit /b %errorlevel%
