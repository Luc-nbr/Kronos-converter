@echo off
rem Installeert (en actualiseert) alles in .venv en start de converter.
cd /d "%~dp0"
if not exist .venv\Scripts\python.exe (
  py -3 -m venv .venv || python -m venv .venv
)
if not exist .venv\Scripts\python.exe (
  echo Python is niet gevonden. Installeer het via https://www.python.org/downloads/
  pause
  exit /b 1
)
.venv\Scripts\python.exe -m pip install -q --disable-pip-version-check --upgrade -r requirements.txt
if errorlevel 1 echo Bijwerken mislukt; ik probeer te starten met wat er al staat.
.venv\Scripts\python.exe app.py --open
pause
