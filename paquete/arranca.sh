#!/usr/bin/env bash
# Abre la app en una pantalla virtual y revisa que siga abierta después de 8 segundos.
set -uo pipefail
LIBGL_ALWAYS_SOFTWARE=1 timeout 8 xvfb-run -a -s "-screen 0 1180x800x24" "$@"
code=$?
if [ $code -ne 124 ]; then
  echo "La app se cerró sola (código $code)"
  exit 1
fi
echo "La app abre bien"
