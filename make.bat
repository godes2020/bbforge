@echo off
rem Drag a .bbf file onto this bat, or run: make.bat models\my.bbf [animation]
rem Output goes to the out folder: .bbmodel (open in Blockbench), .png preview, _spin.gif, _ANIM.gif
setlocal
set "ROOT=%~dp0"
set "EXE=%ROOT%bin\bbforge.exe"
if "%~1"=="" (
  echo Usage: make.bat file.bbf [animation]
  pause
  exit /b 1
)
if not exist "%ROOT%out" mkdir "%ROOT%out"
set "NAME=%~n1"
"%EXE%" build "%~1" -o "%ROOT%out\%NAME%.bbmodel" --png "%ROOT%out\%NAME%.png" --view quad
if errorlevel 1 (
  echo.
  echo ERROR: copy the error text above and send it to the AI.
  pause
  exit /b 1
)
"%EXE%" render "%~1" -o "%ROOT%out\%NAME%_spin.gif" --turntable 36 --size 320
if not "%~2"=="" "%EXE%" render "%~1" -o "%ROOT%out\%NAME%_%~2.gif" --anim %~2 --size 320
echo.
echo Done: %ROOT%out\%NAME%.bbmodel
start "" "%ROOT%out\%NAME%.png"
pause