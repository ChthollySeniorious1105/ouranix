@echo off
setlocal
if not defined OURANIX_PORT set "OURANIX_PORT=7860"
if not defined OURANIX_TCP_PORT set "OURANIX_TCP_PORT=7861"
if not defined OURANIX_PROFILE set "OURANIX_PROFILE=progressive"
if not exist "%~dp0ouranix.exe" (
    echo Missing executable: "%~dp0ouranix.exe" 1>&2
    if not defined OURANIX_NO_PAUSE pause
    exit /b 1
)
rem Rust owns the final URLs and browser launch after parsing overrides and binding.
"%~dp0ouranix.exe" serve --open-browser --port %OURANIX_PORT% --tcp-port %OURANIX_TCP_PORT% --profile %OURANIX_PROFILE% %*
set "EXIT_CODE=%errorlevel%"
if not "%EXIT_CODE%"=="0" if not defined OURANIX_NO_PAUSE pause
exit /b %EXIT_CODE%
