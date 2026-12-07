@echo off
setlocal
if not defined OURANIX_PORT set "OURANIX_PORT=7860"
if not defined OURANIX_TCP_PORT set "OURANIX_TCP_PORT=7861"
if not defined OURANIX_PROFILE set "OURANIX_PROFILE=full"
if not exist "%~dp0ouranix.exe" (
    echo Missing executable: "%~dp0ouranix.exe" 1>&2
    exit /b 1
)
rem Rust owns the final URLs and browser launch after parsing overrides and binding.
"%~dp0ouranix.exe" serve --open-browser --port %OURANIX_PORT% --tcp-port %OURANIX_TCP_PORT% --profile %OURANIX_PROFILE% %*
exit /b %errorlevel%
