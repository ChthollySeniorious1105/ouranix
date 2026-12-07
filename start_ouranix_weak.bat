@echo off
setlocal
set "OURANIX_PROFILE=weak"
call "%~dp0start_ouranix.bat" %*
exit /b %errorlevel%
