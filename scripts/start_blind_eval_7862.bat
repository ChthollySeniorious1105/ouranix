@echo off
setlocal
cd /d "%~dp0\.."
echo Starting Ouranix L3 20-Task Blind Evaluation Web Server on http://0.0.0.0:7862/ ...
python scripts\blind_eval_web.py --host 0.0.0.0 --port 7862 %*
pause
