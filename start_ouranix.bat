@echo off
setlocal
if not defined OURANIX_PORT set "OURANIX_PORT=7860"
if not defined OURANIX_TCP_PORT set "OURANIX_TCP_PORT=7861"
if not defined OURANIX_PROFILE set "OURANIX_PROFILE=full"
if not exist "%~dp0ouranix.exe" (
    echo Missing executable: "%~dp0ouranix.exe" 1>&2
    exit /b 1
)
echo Ouranix Studio: http://127.0.0.1:%OURANIX_PORT%/
echo Manual: http://127.0.0.1:%OURANIX_PORT%/manual
echo MCP ^(%OURANIX_PROFILE%^): http://127.0.0.1:%OURANIX_PORT%/mcp
echo Pure-TCP: 127.0.0.1:%OURANIX_TCP_PORT%
if not "%OURANIX_NO_BROWSER%"=="1" start "" "http://127.0.0.1:%OURANIX_PORT%/"
"%~dp0ouranix.exe" serve --port %OURANIX_PORT% --tcp-port %OURANIX_TCP_PORT% --profile %OURANIX_PROFILE% %*
exit /b %errorlevel%
