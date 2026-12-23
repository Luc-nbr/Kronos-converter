#!/bin/sh
# Installeert (en actualiseert) alles in .venv en start de converter.
set -e
cd "$(dirname "$0")"
[ -x .venv/bin/python ] || python3 -m venv .venv
.venv/bin/python -m pip install -q --disable-pip-version-check --upgrade -r requirements.txt ||
  echo "Bijwerken mislukt; ik probeer te starten met wat er al staat."
exec .venv/bin/python app.py --open
