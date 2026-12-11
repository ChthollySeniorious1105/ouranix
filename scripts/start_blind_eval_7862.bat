@echo off
setlocal
echo Starting Ouranix L3 20-Task Blind Evaluation Web Server on http://0.0.0.0:7862/ ...
if exist "%~dp0blind_eval_web.py" (
  cd /d "%~dp0"
  python blind_eval_web.py --host 0.0.0.0 --port 7862 %*
) else if exist "%~dp0scripts\blind_eval_web.py" (
  cd /d "%~dp0"
  python scripts\blind_eval_web.py --host 0.0.0.0 --port 7862 %*
) else (
  cd /d "%~dp0\.."
  python scripts\blind_eval_web.py --host 0.0.0.0 --port 7862 %*
)
pause
